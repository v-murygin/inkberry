//! Plugins out of archives, also out of those that somebody has made to do harm.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder};
use inkberry::job::limit;
use inkberry::others::archive::{Found, Problem, read};
use inkberry::plugins;
use rawzip::time::UtcDateTime;
use rawzip::{CompressionMethod, ZipArchiveWriter};
use tar::{EntryType, Header};

/// A path and its content.
type File = (String, Vec<u8>);
type Files = BTreeMap<String, Vec<u8>>;

const SAMPLE: &str = r#"{ "now": "2026-12-28T09:00:00Z", "time_zone": "Europe/Berlin", "data": {},
    "photo": "wide.png" }"#;
const DAY: jiff::civil::Date = jiff::civil::date(2026, 12, 28);

fn manifest(id: &str, more: &str) -> String {
    format!("id = \"{id}\"\napi = 1\nname = \"{id}\"\nupdate = \"1h\"\n{more}")
}

/// One of every kind of file that a plugin can have.
fn plugin(id: &str) -> Vec<File> {
    let photo = include_bytes!("../../../plugins/photos/samples/wide.png");
    let texts = [
        ("plugin.toml", &*manifest(id, "script = \"main.js\"")),
        ("template.html", "<p>{{ title }}</p>"),
        ("main.js", "export default () => ({})"),
        ("summary.txt", "{{ title }}"),
        ("themes/board.html", "<b>{{ title }}</b>"),
        ("locales/en.json", "{}"),
        ("locales/pt-BR.json", "{}"),
        ("samples/day.json", SAMPLE),
        ("LICENSE", "MIT"),
    ]
    .map(|(path, text)| (path.to_owned(), text.into()));
    let mut files: Vec<File> = texts.into();
    files.push(("samples/wide.png".to_owned(), photo.to_vec()));
    files
}

fn below(folder: &str, files: Vec<File>) -> Vec<File> {
    let files = files.into_iter();
    files
        .map(|(path, content)| (format!("{folder}/{path}"), content))
        .collect()
}

fn text(path: &str, content: &str) -> File {
    (path.to_owned(), content.into())
}

fn put(zip: &mut ZipArchiveWriter<Vec<u8>>, path: &[u8], mode: u32, content: impl Read) {
    let file = zip.new_file(rawzip::path::EntryPath::verbatim(path));
    let (mut entry, config) = file
        .compression_method(CompressionMethod::DEFLATE)
        .last_modified(UtcDateTime::from_components(2026, 12, 28, 9, 0, 0, 0).unwrap())
        .unix_permissions(mode)
        .start()
        .unwrap();
    let encoder = DeflateEncoder::new(&mut entry, Compression::default());
    let mut writer = config.wrap(encoder);
    io::copy(&mut { content }, &mut writer).unwrap();
    let (encoder, descriptor) = writer.finish().unwrap();
    encoder.finish().unwrap();
    entry.finish(descriptor).unwrap();
}

const PLAIN: u32 = 0o100_644;

fn zip(files: &[File]) -> Vec<u8> {
    let mut zip = ZipArchiveWriter::new(Vec::new());
    for (path, content) in files {
        put(&mut zip, path.as_bytes(), PLAIN, &**content);
    }
    zip.finish().unwrap()
}

/// `size` is that of the content.
fn head(path: &[u8], kind: EntryType, size: u64) -> Header {
    let mut head = Header::new_gnu();
    head.as_old_mut().name[..path.len()].copy_from_slice(path); // `set_path` refuses `..`
    head.set_entry_type(kind);
    head.set_mode(0o644);
    head.set_size(size);
    head.set_mtime(1_798_448_400); // 28 December 2026, 9:00
    head.set_cksum();
    head
}

type Tar = tar::Builder<GzEncoder<Vec<u8>>>;

fn empty_tar() -> Tar {
    tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()))
}

fn done(tar: Tar) -> Vec<u8> {
    tar.into_inner().unwrap().finish().unwrap()
}

fn tar(files: &[File]) -> Vec<u8> {
    let mut tar = empty_tar();
    for (path, content) in files {
        let head = head(path.as_bytes(), EntryType::Regular, content.len() as u64);
        tar.append(&head, &**content).unwrap();
    }
    done(tar)
}

fn both(files: &[File]) -> [Vec<u8>; 2] {
    [zip(files), tar(files)]
}

/// Reads an archive in a new folder, and looks whether anything lies outside of `into`.
fn read_below(test: &str, packed: &[u8], below: &str) -> Result<Vec<Found>, Problem> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("others-archive-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    let into = folder.join("some/folder/into");
    fs::create_dir_all(&into).unwrap();
    let archive = folder.join("archive");
    fs::write(&archive, packed).unwrap();
    let found = read(&archive, below, &into);
    let outside = files(&folder).into_keys();
    for path in outside.filter(|path| path != "archive") {
        assert!(path.starts_with("some/folder/into/"), "{path}");
    }
    found
}

fn read_all(test: &str, packed: &[u8]) -> Result<Vec<Found>, Problem> {
    read_below(test, packed, "")
}

/// Everything below a folder.
fn files(folder: &Path) -> Files {
    fn add(folder: &Path, start: &str, files: &mut Files) {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let path = format!("{start}{}", entry.file_name().to_str().unwrap());
            match entry.file_type().unwrap().is_dir() {
                true => add(&entry.path(), &format!("{path}/"), files),
                false => drop(files.insert(path, fs::read(entry.path()).unwrap())),
            }
        }
    }
    let mut files = Files::new();
    add(folder, "", &mut files);
    files
}

fn paths(found: &[Found]) -> Vec<&str> {
    found.iter().map(|its| &*its.path).collect()
}

/// The folder of the only plugin.
fn only(found: &Result<Vec<Found>, Problem>) -> &PathBuf {
    let Ok(
        [
            Found {
                folder: Ok(folder), ..
            },
        ],
    ) = found.as_deref()
    else {
        panic!("{found:?}")
    };
    folder
}

/// Why the only plugin is refused.
fn mistake(found: Result<Vec<Found>, Problem>) -> String {
    match found.as_deref() {
        Ok(
            [
                Found {
                    folder: Err(mistake),
                    ..
                },
            ],
        ) => mistake.clone(),
        _ => panic!("{found:?}"),
    }
}

#[test]
fn a_plugin_comes_out_as_it_went_in() {
    let rates = plugin("rates");
    let mut packed = rates.clone();
    packed.extend([
        text("README.md", "Read me"),
        text(".git/HEAD", "ref"),
        text(".source.json", "{}"),
        text("notes/plugin.txt", ""),
        text("samples/other.png", "no sample names it"),
        text("samples/.hidden.json", "{}"),
        text("locales/deep/en.json", "{}"),
        text("themes/my look.html", ""),
        text("other.js", ""),
    ]);
    // The script and the photo come before what names them.
    packed.sort();
    for packed in both(&packed) {
        let found = read_all("whole", &packed);
        let folder = only(&found);
        assert_eq!(files(folder), rates.iter().cloned().collect());
        let found = found.as_ref().unwrap();
        assert_eq!((&*found[0].path, found[0].date), ("", Some(DAY)));
        let plugin = plugins::read(folder).unwrap();
        assert_eq!(
            (plugin.manifest.id.as_str(), plugin.pictures.len()),
            ("rates", 1)
        );
    }
}

#[test]
fn every_script_comes_along_in_any_language() {
    let more = "inkberry = \"0.2.0\"\nscript = \"main.py\"\nsites = [\"example.com\"]\n\
                [[sources]]\nname = \"web\"\nload = \"load.py\"\nevery = \"1h\"";
    let scripts = ["main.py", "load.py"].map(|path| text(path, "def run(): pass"));
    let mut all = vec![
        text("plugin.toml", &manifest("tides", more)),
        text("template.html", "<p>Tides</p>"),
        text("other.py", "nobody names it"),
    ];
    all.extend(scripts.clone());
    for packed in both(&all) {
        let found = read_all("scripts", &packed);
        let came = files(only(&found));
        for (path, content) in &scripts {
            assert_eq!(came.get(path), Some(content), "{path}");
        }
        assert!(!came.contains_key("other.py"));
    }
}

#[test]
fn no_path_of_an_archive_is_written() {
    let evil = [
        "../plugin.toml",
        "../../template.html",
        "/etc/template.html",
        "C:\\template.html",
        "a\\..\\template.html",
        "locales/../../x.json",
        "locales/..",
        "locales/..json",
        "samples/../../../x.json",
        "locales//en.json",
    ];
    let mut packed = plugin("rates");
    packed.extend(evil.map(|path| text(path, "evil")));
    let mut with_zero = packed.clone();
    // In a tar a name ends there, so it is another one.
    with_zero.push(text("template.html\0.txt", "evil"));
    for packed in [tar(&packed), zip(&with_zero)] {
        let folder = only(&read_all("evil", &packed)).clone();
        assert_eq!(files(&folder), plugin("rates").into_iter().collect());
    }
    // A photo and a script are named by the author too.
    for (file, content) in [
        ("plugin.toml", manifest("rates", "script = \"..\"")),
        (
            "samples/day.json",
            SAMPLE.replace("wide.png", "../../../x.png"),
        ),
        ("samples/day.json", SAMPLE.replace("wide.png", "/etc/hosts")),
    ] {
        let mut packed = plugin("rates");
        packed.retain(|(path, _)| path != file);
        packed.push(text(file, &content));
        packed.push(text("samples/../../../x.png", "evil"));
        for packed in both(&packed) {
            let folder = only(&read_all("evil-names", &packed)).clone();
            assert!(plugins::read(&folder).is_err());
        }
    }
}

#[test]
fn the_plugin_is_found_at_any_depth_up_to_three() {
    for (folder, path) in [
        ("rates-0123456", Some("")),
        ("Мои плагины", Some("")),
        ("repo/one", Some("one")),
        ("repo/one/two/three", Some("one/two/three")),
        ("repo/one/two/three/four", None),
    ] {
        let mut packed = below(folder, plugin("rates"));
        if folder.contains('/') {
            packed.push(text("repo/README.md", ""));
        }
        for packed in both(&packed) {
            let found = read_all("depth", &packed).unwrap();
            assert_eq!(paths(&found), Vec::from_iter(path), "{folder}");
        }
    }
    // Without a top folder that all share, nothing is taken off.
    let mut packed = below("one/two/three", plugin("rates"));
    packed.push(text("README.md", ""));
    for packed in both(&packed) {
        let found = read_all("depth", &packed).unwrap();
        assert_eq!(paths(&found), ["one/two/three"]);
    }
    // As `tar` packs the folder in which it stands.
    let found = read_all("depth", &tar(&below(".", plugin("rates")))).unwrap();
    assert_eq!(paths(&found), [""]);
}

#[test]
fn only_the_folder_of_the_link_counts() {
    let mut packed = below("repo/examples/rates", plugin("rates"));
    packed.extend(below("repo/examples/rates-old", plugin("rates")));
    packed.extend(below("repo/plants", plugin("plants")));
    packed.extend(below("repo/a/b/c/d/e", plugin("deep")));
    for packed in both(&packed) {
        for (folder, expected) in [
            ("examples/rates", &["examples/rates"][..]),
            ("examples", &["examples/rates", "examples/rates-old"]),
            // Who names a folder means it, however deep it is.
            ("a/b/c/d/e", &["a/b/c/d/e"]),
            ("exam", &[]),
            ("nothing", &[]),
        ] {
            let found = read_below("below", &packed, folder).unwrap();
            assert_eq!(paths(&found), expected, "{folder}");
        }
    }
}

#[test]
fn several_plugins_come_apart() {
    let several = |count: usize| -> Vec<File> {
        let ids = (0..count).map(|number| format!("p{number:02}"));
        ids.flat_map(|id| below(&format!("repo/{id}"), plugin(&id)[..3].to_vec()))
            .collect()
    };
    for packed in both(&several(20)) {
        let found = read_all("several", &packed).unwrap();
        assert_eq!(found.len(), 20);
        for (number, its) in found.iter().enumerate() {
            assert_eq!(its.path, format!("p{number:02}"));
            let plugin = plugins::read(its.folder.as_ref().unwrap()).unwrap();
            assert_eq!(plugin.manifest.id, its.path);
        }
    }
    for packed in both(&several(21)) {
        let found = read_all("several", &packed);
        assert!(matches!(found, Err(Problem::TooMany)), "{found:?}");
        let found = read_below("several", &packed, "p20").unwrap();
        assert_eq!(paths(&found), ["p20"]);
    }
    // Five of nearly 1 MB each.
    let mut large = several(5);
    for id in 0..5 {
        for part in ["a", "b", "c", "d"] {
            let path = format!("repo/p{id:02}/samples/{part}.json");
            large.push((path, vec![b' '; 240 << 10]));
        }
    }
    for packed in both(&large) {
        let found = read_all("several", &packed);
        assert!(matches!(found, Err(Problem::TooMany)), "{found:?}");
    }
}

#[test]
fn a_mistake_in_one_plugin_leaves_the_others() {
    let mut packed = below("repo/good", plugin("good"));
    packed.extend(below("repo/bad", plugin("bad")));
    packed.push((
        "repo/bad/themes/colour.html".to_owned(),
        vec![b' '; 257 << 10],
    ));
    for packed in both(&packed) {
        let found = read_all("one-bad", &packed).unwrap();
        assert_eq!(paths(&found), ["bad", "good"]);
        let text = found[0].folder.as_ref().unwrap_err();
        assert_eq!(text, "themes/colour.html: larger than 256 KB");
        assert_eq!(files(found[1].folder.as_ref().unwrap()).len(), 10);
    }
}

#[test]
fn a_plugin_has_limits() {
    let many = (0..92).map(|number| (format!("samples/{number}.json"), b"{}".to_vec()));
    let heavy = ["a", "b", "c", "d"].map(|name| {
        let path = format!("samples/{name}.json");
        (path, vec![b' '; 256 << 10])
    });
    for (more, expected) in [
        (
            vec![("summary.txt".to_owned(), vec![b' '; 4097])],
            "summary.txt: larger than 4 KB",
        ),
        (
            vec![("locales/en.json".to_owned(), vec![b' '; (64 << 10) + 1])],
            "locales/en.json: larger than 64 KB",
        ),
        (many.collect(), "more than 100 files"),
        (heavy.into(), "together larger than 1 MB"),
    ] {
        let mut packed = plugin("rates");
        packed.retain(|(path, _)| *path != more[0].0);
        packed.extend(more);
        for packed in both(&packed) {
            assert_eq!(mistake(read_all("limits", &packed)), expected);
        }
    }
}

/// No card could keep a file with such a name.
#[test]
fn very_long_paths_are_passed_over() {
    let mut packed = plugin("rates");
    packed.push((format!("samples/{}.json", "x".repeat(300)), b"{}".to_vec()));
    only(&read_all("long", &zip(&packed)));
}

#[test]
fn links_and_devices_are_a_mistake() {
    let archives = |path: &str| {
        let mut zip = ZipArchiveWriter::new(Vec::new());
        for (path, content) in plugin("rates") {
            put(&mut zip, path.as_bytes(), PLAIN, &*content);
        }
        put(&mut zip, path.as_bytes(), 0o120_777, &b"/etc/passwd"[..]);
        let mut archives = vec![zip.finish().unwrap()];
        for kind in [
            EntryType::Symlink,
            EntryType::Link,
            EntryType::Char,
            EntryType::Block,
            EntryType::Fifo,
        ] {
            let mut tar = empty_tar();
            for (path, content) in plugin("rates") {
                let head = head(path.as_bytes(), EntryType::Regular, content.len() as u64);
                tar.append(&head, &*content).unwrap();
            }
            let mut head = head(path.as_bytes(), kind, 0);
            head.set_link_name("/etc/passwd").unwrap();
            head.set_cksum();
            tar.append(&head, io::empty()).unwrap();
            archives.push(done(tar));
        }
        archives
    };
    for packed in archives("locales/de.json") {
        let text = mistake(read_all("links", &packed));
        assert_eq!(
            text,
            "locales/de.json: a link or something else that is no file"
        );
    }
    for packed in archives("CLAUDE.md") {
        only(&read_all("links", &packed));
    }
}

/// Held by the test that limits the memory of all.
static HEAVY: Mutex<()> = Mutex::new(());

/// Reads an archive with little memory, in a short time.
fn read_lean(test: &str, packed: &[u8]) -> Result<Vec<Found>, Problem> {
    let start = Instant::now();
    limit::set(32 << 20);
    let found = read_all(test, packed);
    limit::set(usize::MAX);
    assert!(start.elapsed() < Duration::from_secs(20), "{test}");
    found
}

/// Many entries of a directory that all lead to the same bytes.
fn overlapping(count: u32) -> Vec<u8> {
    let mut zip = ZipArchiveWriter::new(Vec::new());
    let content = manifest("rates", &"#".repeat(30 << 10));
    put(&mut zip, b"0000/plugin.toml", PLAIN, content.as_bytes());
    let zip = zip.finish().unwrap();
    let number = |place: usize| u32::from_le_bytes(zip[place..place + 4].try_into().unwrap());
    let end = zip.len() - 22;
    let (size, start) = (number(end + 12), number(end + 16) as usize);
    let mut packed = zip[..start].to_vec();
    for number in 0..count {
        let mut record = zip[start..end].to_vec();
        record[46..50].copy_from_slice(format!("{number:04}").as_bytes());
        packed.extend(record);
    }
    let mut last = zip[end..].to_vec();
    let few = (count as u16).to_le_bytes();
    last[8..10].copy_from_slice(&few);
    last[10..12].copy_from_slice(&few);
    last[12..16].copy_from_slice(&(size * count).to_le_bytes());
    packed.extend(last);
    packed
}

#[test]
fn bombs_end_early() {
    const MB: u64 = 1 << 20;
    let _alone = HEAVY.lock().unwrap_or_else(PoisonError::into_inner);
    let zeros = |size| io::repeat(0).take(size);

    // In a file that a plugin has.
    let mut zip = ZipArchiveWriter::new(Vec::new());
    put(
        &mut zip,
        b"plugin.toml",
        PLAIN,
        manifest("rates", "").as_bytes(),
    );
    put(&mut zip, b"template.html", PLAIN, zeros(200 * MB));
    let packed = zip.finish().unwrap();
    assert!(packed.len() < 1 << 20);
    let reason = mistake(read_lean("bomb-zip", &packed));
    assert_eq!(reason, "template.html: larger than 256 KB");

    // In any other file, or in the long name of one, which `tar` would read as a whole.
    for (path, kind) in [
        ("movie.bin", EntryType::Regular),
        ("name", EntryType::GNULongName),
        ("name", EntryType::XHeader),
    ] {
        let mut tar = empty_tar();
        tar.append(&head(path.as_bytes(), kind, 90 * MB), zeros(90 * MB))
            .unwrap();
        for (path, content) in plugin("rates") {
            let head = head(path.as_bytes(), EntryType::Regular, content.len() as u64);
            tar.append(&head, &*content).unwrap();
        }
        let more = head(b"more.bin", EntryType::Regular, 90 * MB);
        tar.append(&more, zeros(90 * MB)).unwrap();
        let found = read_lean("bomb-tar", &done(tar));
        match kind {
            EntryType::Regular => assert!(matches!(found, Err(Problem::TooLarge)), "{found:?}"),
            _ => assert!(matches!(found, Err(Problem::NotAnArchive)), "{found:?}"),
        }
    }

    // Names in the files, which would all be kept until the end.
    let name = "n".repeat(240_000);
    let script = manifest("rates", &format!("script = \"{name}\""));
    let sample = SAMPLE.replace("wide.png", &name);
    for (folder, content) in [("", script), ("/samples", sample)] {
        let file = if folder.is_empty() {
            "plugin.toml"
        } else {
            "a.json"
        };
        let files = (0..390).map(|n| text(&format!("a/b/c/d/{n}{folder}/{file}"), &content));
        let all = both(&files.collect::<Vec<_>>());
        for packed in all {
            let found = read_lean("bomb-names", &packed);
            assert_eq!(found.unwrap(), []); // they lie too deep
        }
    }

    // A file with holes says that it has more than there is.
    let mut sparse = head(b"holes", EntryType::GNUSparse, 0);
    let gnu = sparse.as_gnu_mut().unwrap();
    gnu.realsize = *b"77777777777\0";
    gnu.sparse[0].offset = *b"77777777777\0";
    gnu.sparse[0].numbytes = *b"00000000000\0";
    sparse.set_cksum();
    let mut tar = empty_tar();
    tar.append(&sparse, io::empty()).unwrap();
    let found = read_lean("bomb-sparse", &done(tar));
    assert!(matches!(found, Err(Problem::NotAnArchive)), "{found:?}");

    let found = read_lean("bomb-overlap", &overlapping(4000));
    assert!(matches!(found, Err(Problem::TooLarge)), "{found:?}");
    let found = read_lean("bomb-overlap", &overlapping(2)).unwrap();
    assert_eq!(found.len(), 2);

    let entries = |count: usize| -> Vec<File> {
        let more = (0..count - 10).map(|number| text(&number.to_string(), ""));
        plugin("rates").into_iter().chain(more).collect()
    };
    for packed in both(&entries(20_000)) {
        only(&read_lean("entries", &packed));
    }
    for packed in both(&entries(20_001)) {
        let found = read_lean("entries", &packed);
        assert!(matches!(found, Err(Problem::TooLarge)), "{found:?}");
    }
}

#[test]
fn sizes_that_lie_are_noticed() {
    let packed = zip(&[text("plugin.toml", &manifest("rates", ""))]);
    let end = packed.len() - 22;
    let start = u32::from_le_bytes(packed[end + 16..end + 20].try_into().unwrap()) as usize;
    for size in [0, 10, u32::MAX - 1] {
        let mut lies = packed.clone();
        lies[start + 24..start + 28].copy_from_slice(&size.to_le_bytes());
        let found = read_all("lies", &lies);
        assert!(
            matches!(found, Err(Problem::NotAnArchive)),
            "{size}: {found:?}"
        );
    }
}

#[test]
fn an_archive_of_more_than_20_mb_is_not_opened() {
    let _alone = HEAVY.lock().unwrap_or_else(PoisonError::into_inner);
    let mut packed = tar(&plugin("rates"));
    packed.resize((20 << 20) + 1, 0);
    let found = read_all("packed", &packed);
    assert!(matches!(found, Err(Problem::TooLarge)), "{found:?}");
}

#[test]
fn names_that_differ_only_in_case_are_refused() {
    let mut packed = plugin("rates");
    packed.push(text("locales/EN.json", "{}"));
    for packed in both(&packed) {
        let text = mistake(read_all("case", &packed));
        assert!(text.contains("locales/EN.json: is there twice"), "{text}");
    }
}

#[test]
fn a_wanted_file_twice_is_refused() {
    let mut packed = plugin("rates");
    packed.push(text("plugin.toml", &manifest("other", "")));
    for packed in both(&packed) {
        let text = mistake(read_all("twice", &packed));
        assert!(text.contains("plugin.toml: is there twice"), "{text}");
    }
    let mut packed = plugin("rates");
    packed.extend([text("README.md", "1"), text("README.md", "2")]);
    for packed in both(&packed) {
        only(&read_all("twice", &packed));
    }
}

#[test]
fn a_damaged_file_is_noticed() {
    let refuse = |packed: &[u8], what: &str| {
        let found = read_all("damaged", packed);
        assert!(
            matches!(found, Err(Problem::NotAnArchive)),
            "{what}: {found:?}"
        );
    };
    for packed in both(&plugin("rates")) {
        let mut changed = packed.clone();
        let middle = packed.len() / 2; // in the photo, which is most of it
        changed[middle] ^= 0x10;
        refuse(&changed, "changed");
        for end in [3, packed.len() / 2, packed.len() - 1] {
            refuse(&packed[..end], "cut");
        }
    }
    refuse(b"<!DOCTYPE html><title>Sign in</title>", "a web page");
    refuse(b"", "nothing");
    // Only that a wanted file is encrypted matters.
    let encrypted = |path: &str| {
        let mut zip = ZipArchiveWriter::new(Vec::new());
        for (path, content) in plugin("rates") {
            put(&mut zip, path.as_bytes(), PLAIN, &*content);
        }
        let file = zip.new_file(path).encrypted(true);
        let (mut entry, config) = file.start().unwrap();
        let mut writer = config.wrap(&mut entry);
        writer.write_all(b"secret").unwrap();
        let (_, descriptor) = writer.finish().unwrap();
        entry.finish(descriptor).unwrap();
        zip.finish().unwrap()
    };
    refuse(&encrypted("locales/de.json"), "encrypted");
    only(&read_all("damaged", &encrypted("notes.txt")));
}

/// `tests/data/archives/README.md` says how they were made.
#[test]
fn what_other_programs_pack_can_be_read() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/archives");
    let mut count = 0;
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ending| ending == "md") {
            continue;
        }
        let found = read_all("others", &fs::read(&path).unwrap());
        let folder = only(&found);
        let plugin = plugins::read(folder).unwrap();
        assert_eq!(plugin.manifest.id, "rates", "{}", path.display());
        assert_eq!(files(folder).len(), 6, "{}", path.display());
        let date = found.as_ref().unwrap()[0].date;
        assert_eq!(
            date.map(|date| date.year()),
            Some(2026),
            "{}",
            path.display()
        );
        count += 1;
    }
    assert_eq!(count, 5);
}
