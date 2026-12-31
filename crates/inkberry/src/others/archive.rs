//! Takes plugins out of a ZIP or `.tar.gz`. No path of an archive is ever written: the addresses on
//! the card are put together from the names that a plugin's files can have.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};

use flate2::read::{DeflateDecoder, MultiGzDecoder};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use rawzip::{CompressionMethod, MAX_CENTRAL_DIRECTORY_RECORD_SIZE, ZipArchive};
use tar::EntryType;

use crate::plugins::{
    LARGEST_MANIFEST, LARGEST_TEXT, LARGEST_WHOLE, LINK, MOST_FILES, Scripts, is_wanted, largest,
    photo_of, pictures_of, scripts_of, too_large,
};

/// The most bytes of an archive, and of everything in it that is unpacked.
pub const LARGEST_PACKED: u64 = 20 << 20;
pub const LARGEST_UNPACKED: u64 = 100 << 20;
const MOST_ENTRIES: usize = 20_000;
/// The most plugins in one archive, and their bytes together.
pub const MOST_AT_ONCE: usize = 20;
const LARGEST_AT_ONCE: u64 = 4 << 20;
/// How many folders `plugin.toml` may lie in, counted from the folder of the link.
const DEEPEST: usize = 3;
/// Longer paths are passed over: a card has no such names, and 20,000 paths need little memory.
const LONGEST_PATH: usize = 250;
/// The most bytes of a `.tar.gz` between two files. `tar` keeps the long names there in the memory.
const LARGEST_HEAD: u64 = 64 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// In the archive, without the top folder that all entries share.
    pub path: String,
    /// Below `into`; or the mistake in its files, for the author.
    pub folder: Result<PathBuf, String>,
    /// Of its newest file.
    pub date: Option<Date>,
}

#[derive(Debug)]
pub enum Problem {
    /// Or a damaged or encrypted one.
    NotAnArchive,
    TooLarge,
    TooMany,
    Card(io::Error),
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Problem {
        match error.kind() {
            _ if error.raw_os_error().is_some() => Problem::Card(error),
            ErrorKind::FileTooLarge => Problem::TooLarge, // by `Counted`
            _ => Problem::NotAnArchive,
        }
    }
}

impl From<rawzip::Error> for Problem {
    fn from(error: rawzip::Error) -> Problem {
        match error.into_kind() {
            rawzip::ErrorKind::IO(error) => error.into(),
            _ => Problem::NotAnArchive,
        }
    }
}

/// Copies what plugins consist of into `into/0`, `into/1` and so on, in the order of their paths.
/// `below` limits it to a folder.
pub fn read(archive: &Path, below: &str, into: &Path) -> Result<Vec<Found>, Problem> {
    let seen = look(archive)?;
    let manifests = seen.manifests.iter();
    let plugins = manifests.filter_map(|(folder, scripts)| {
        let path = match &*seen.top {
            "" => folder,
            top => folder.strip_prefix(top)?.trim_start_matches('/'),
        };
        let rest = match below {
            "" => path,
            below => path.strip_prefix(below)?,
        };
        let is_below = below.is_empty() || rest.is_empty() || rest.starts_with('/');
        let depth = rest.split('/').filter(|part| !part.is_empty()).count();
        (is_below && depth <= DEEPEST).then_some((folder, path, scripts))
    });
    let mut plugins: BTreeMap<_, _> = plugins
        .enumerate()
        .map(|(number, (folder, path, scripts))| {
            let plugin = Taken {
                path,
                scripts,
                folder: into.join(number.to_string()),
                files: BTreeSet::new(),
                size: 0,
                date: None,
                mistake: None,
            };
            (&**folder, plugin)
        })
        .collect();
    if plugins.len() > MOST_AT_ONCE {
        return Err(Problem::TooMany);
    }

    each(archive, &mut |entry| {
        if entry.kind == Kind::Folder {
            return Ok(());
        }
        // The folder of its plugin is the one that it lies in, or the one above that.
        let mut cuts = entry.path.rmatch_indices('/').map(|(cut, _)| cut);
        let found = [cuts.next(), cuts.next()].into_iter().find_map(|cut| {
            let (folder, file) = match cut {
                Some(cut) => (&entry.path[..cut], &entry.path[cut + 1..]),
                None => ("", &*entry.path),
            };
            let scripts = plugins.get(folder)?.scripts;
            let is_named = seen.photos.contains(&entry.path)
                || scripts.ask && seen.pictures.contains(&entry.path);
            let is_wanted =
                file.starts_with("samples/") && is_named || is_wanted(file, &scripts.files);
            is_wanted.then(|| (folder.to_owned(), file.to_owned()))
        });
        if let Some((folder, file)) = found
            && let Some(plugin) = plugins.get_mut(&*folder)
            && plugin.mistake.is_none()
        {
            plugin.take(&file, entry)?;
        }
        match plugins.values().map(|plugin| plugin.size).sum::<u64>() {
            together if together > LARGEST_AT_ONCE => Err(Problem::TooMany),
            _ => Ok(()),
        }
    })?;
    Ok(plugins.into_values().map(Taken::found).collect())
}

/// What the first reading finds.
#[derive(Default)]
struct Seen {
    /// The top folder that all entries share, if there is one.
    top: String,
    /// The folders that have a `plugin.toml`, with the scripts that it names.
    manifests: BTreeMap<String, Scripts>,
    /// The paths of the photos that samples name.
    photos: BTreeSet<String>,
    /// The same of the pictures in their data.
    pictures: BTreeSet<String>,
}

fn look(archive: &Path) -> Result<Seen, Problem> {
    let mut seen = Seen::default();
    let mut tops = BTreeSet::new();
    each(archive, &mut |entry| {
        let path = &*entry.path;
        let top = match path.split_once('/') {
            Some((top, _)) => top,
            None if entry.kind == Kind::Folder => path,
            None => "",
        };
        if tops.len() < 2 {
            tops.insert(top.to_owned());
        }
        if entry.kind == Kind::Folder {
            return Ok(());
        }
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let is_sample = Path::new(folder).ends_with("samples") && name.ends_with(".json");
        if name != "plugin.toml" && !is_sample {
            return Ok(());
        }
        let content = match entry.kind {
            Kind::File if is_sample => (entry.read)(LARGEST_TEXT)?,
            Kind::File => (entry.read)(LARGEST_MANIFEST)?,
            _ => None,
        };
        let content = content.and_then(|content| String::from_utf8(content).ok());
        if !is_sample {
            let scripts = content.map(|content| scripts_of(&content));
            seen.manifests
                .insert(folder.to_owned(), scripts.unwrap_or_default());
        } else if let Some(content) = content {
            let path = |name| format!("{folder}/{name}");
            seen.photos.extend(photo_of(&content).map(path));
            seen.pictures
                .extend(pictures_of(&content).into_iter().map(path));
        }
        Ok(())
    })?;
    if tops.len() == 1 {
        seen.top = tops.pop_first().unwrap_or_default();
    }
    Ok(seen)
}

/// A plugin while its files are taken.
struct Taken<'a> {
    path: &'a str,
    scripts: &'a Scripts,
    folder: PathBuf,
    /// In small letters: some cards do not tell capitals apart.
    files: BTreeSet<String>,
    size: u64,
    date: Option<Date>,
    mistake: Option<String>,
}

impl Taken<'_> {
    fn take(&mut self, file: &str, entry: &mut Entry) -> Result<(), Problem> {
        let most = largest(file);
        let content = match entry.kind {
            Kind::File => (entry.read)(most)?,
            _ => None,
        };
        let is_new = self.files.insert(file.to_ascii_lowercase());
        self.size += content.as_ref().map_or(0, Vec::len) as u64;
        self.date = self.date.max(entry.date);
        self.mistake = match content {
            _ if entry.kind != Kind::File => {
                Some(format!("{file}: {LINK} or something else that is no file"))
            }
            _ if !is_new => Some(format!(
                "{file}: is there twice, or two names differ only in capitals"
            )),
            None => Some(format!("{file}: {}", too_large(most))),
            _ if self.files.len() > MOST_FILES => Some(format!("more than {MOST_FILES} files")),
            _ if self.size > LARGEST_WHOLE => {
                Some(format!("together {}", too_large(LARGEST_WHOLE)))
            }
            Some(content) => {
                let path = self.folder.join(file);
                fs::create_dir_all(path.parent().expect("it is in a folder"))?;
                fs::write(path, content)?;
                None
            }
        };
        Ok(())
    }

    fn found(self) -> Found {
        Found {
            path: self.path.to_owned(),
            folder: self.mistake.map_or(Ok(self.folder), Err),
            date: self.date,
        }
    }
}

struct Entry<'a> {
    /// Without `./` in front and `/` at the end.
    path: String,
    kind: Kind,
    date: Option<Date>,
    /// Its content; None if it has more bytes than this.
    read: &'a mut dyn FnMut(u64) -> Result<Option<Vec<u8>>, Problem>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Folder,
    /// A link, a device or anything else.
    Special,
}

type Visit<'a> = &'a mut dyn FnMut(&mut Entry) -> Result<(), Problem>;

/// Reads the archive as a stream, from the first entry to the last. What the first bytes say
/// counts, and not the name of the file.
fn each(archive: &Path, visit: Visit) -> Result<(), Problem> {
    let mut file = File::open(archive)?;
    if file.metadata()?.len() > LARGEST_PACKED {
        return Err(Problem::TooLarge);
    }
    let mut start = [0; 2];
    file.read_exact(&mut start)?;
    file.rewind()?;
    match &start {
        b"PK" => each_in_zip(file, visit),
        b"\x1f\x8b" => each_in_tar(file, visit),
        _ => Err(Problem::NotAnArchive),
    }
}

fn each_in_zip(file: File, visit: Visit) -> Result<(), Problem> {
    let mut buffer = vec![0; MAX_CENTRAL_DIRECTORY_RECORD_SIZE];
    let zip = ZipArchive::from_file(file, &mut buffer)?;
    let left = Cell::new(LARGEST_UNPACKED);
    let mut entries = zip.entries(&mut buffer);
    let mut count = 0;
    while let Some(entry) = entries.next_entry()? {
        count += 1;
        if count > MOST_ENTRIES {
            return Err(Problem::TooLarge);
        }
        let Some(path) = tidy(entry.file_path().as_bytes()) else {
            continue;
        };
        let time = match entry.last_modified() {
            rawzip::time::ZipDateTimeKind::Utc(time) => (time.year(), time.month(), time.day()),
            rawzip::time::ZipDateTimeKind::Local(time) => (time.year(), time.month(), time.day()),
        };
        let (year, month, day) = time;
        let date = Date::new(year as i16, month as i8, day as i8).ok();
        let place = entry.wayfinder();
        let method = entry.compression_method();
        let is_encrypted = entry.flags().is_encrypted();
        let mut read = |most| {
            let its = zip.get_entry(place)?;
            let content: Box<dyn Read> = match method {
                _ if is_encrypted => return Err(Problem::NotAnArchive),
                CompressionMethod::STORE => Box::new(its.reader()),
                CompressionMethod::DEFLATE => Box::new(DeflateDecoder::new(its.reader())),
                _ => return Err(Problem::NotAnArchive),
            };
            let content = its.verifying_reader(content);
            read_up_to(most, Counted::new(content, &left, ErrorKind::FileTooLarge))
        };
        visit(&mut Entry {
            path,
            kind: match entry.mode().value() & 0o170_000 {
                0 | 0o100_000 => Kind::File,
                0o040_000 => Kind::Folder,
                _ => Kind::Special,
            },
            date: date.filter(|date| date.year() > 1980), // the first day of 1980 means no date
            read: &mut read,
        })?;
    }
    Ok(())
}

fn each_in_tar(file: File, visit: Visit) -> Result<(), Problem> {
    let (left, ahead) = (Cell::new(LARGEST_UNPACKED), Cell::new(LARGEST_HEAD));
    let content = MultiGzDecoder::new(BufReader::new(file));
    let content = Counted::new(content, &left, ErrorKind::FileTooLarge);
    let mut tar = tar::Archive::new(Counted::new(content, &ahead, ErrorKind::InvalidData));
    for (number, entry) in tar.entries()?.enumerate() {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if number >= MOST_ENTRIES {
            return Err(Problem::TooLarge);
        }
        if kind.is_gnu_sparse() {
            return Err(Problem::NotAnArchive); // its size says nothing about what is to be read
        }
        ahead.set(entry.size().saturating_add(LARGEST_HEAD));
        let path = tidy(&entry.path_bytes());
        let Some(path) = path.filter(|_| !kind.is_pax_global_extensions()) else {
            continue;
        };
        let time = entry.header().mtime().unwrap_or_default();
        let time = i64::try_from(time).ok().filter(|time| *time > 0);
        let time = time.and_then(|time| Timestamp::from_second(time).ok());
        let mut read = |most| read_up_to(most, &mut entry);
        visit(&mut Entry {
            path,
            kind: match kind {
                EntryType::Regular => Kind::File,
                EntryType::Directory => Kind::Folder,
                _ => Kind::Special,
            },
            date: time.map(|time| TimeZone::UTC.to_datetime(time).date()),
            read: &mut read,
        })?;
    }
    ahead.set(u64::MAX);
    io::copy(&mut tar.into_inner(), &mut io::sink())?; // the checksum stands at the end
    Ok(())
}

/// None if it leads out of its folder, cannot be a path everywhere, is too long, or is only there
/// because macOS has packed it.
fn tidy(path: &[u8]) -> Option<String> {
    let path = String::from_utf8_lossy(path);
    let path = path.strip_prefix("./").unwrap_or(&path);
    let path = path.strip_suffix('/').unwrap_or(path);
    let is_odd = |part: &str| {
        matches!(part, "" | "." | ".." | "__MACOSX" | ".DS_Store")
            || part.starts_with("._")
            || part.contains(|letter: char| letter == '\\' || letter.is_control())
    };
    let is_fine = path.len() <= LONGEST_PATH && !path.split('/').any(is_odd);
    is_fine.then(|| path.to_owned())
}

fn read_up_to(most: u64, content: impl Read) -> Result<Option<Vec<u8>>, Problem> {
    let mut bytes = Vec::new();
    content.take(most + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= most).then_some(bytes))
}

/// Fails with `beyond` when more than `left` bytes are asked for. Sizes in an archive can lie, so
/// what is really read counts.
struct Counted<'a, R> {
    reader: R,
    left: &'a Cell<u64>,
    beyond: ErrorKind,
}

impl<'a, R> Counted<'a, R> {
    fn new(reader: R, left: &'a Cell<u64>, beyond: ErrorKind) -> Counted<'a, R> {
        Counted {
            reader,
            left,
            beyond,
        }
    }
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.left.get();
        if left == 0 {
            return Err(self.beyond.into());
        }
        let most = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = self.reader.read(&mut buffer[..most])?;
        self.left.set(left - read as u64);
        Ok(read)
    }
}
