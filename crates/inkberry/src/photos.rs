//! The uploaded pictures of a screen.

pub mod intake;

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;

use inkberry_core::job::JobError;
use jiff::Timestamp;

use crate::job::{TIME_LIMIT, cause_of_death, read, spawn};
pub use intake::{LONGEST_SIDE, MOST_PIXELS};

/// Room for `MOST_PIXELS` in a PNG that did not get smaller. The short process holds the file beside
/// its pixels: with 8 MB some would not fit into its memory.
pub const MOST_BYTES: u64 = 6 << 20;
/// On one screen. With one a day they last seven weeks.
pub const MOST_PHOTOS: usize = 50;
/// In Unix seconds: smaller numbers come from a board that did not know the time.
const FIRST_TIME: u32 = 1_000_000_000;

/// Why an upload was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooManyBytes,
    TooManyPixels,
    NotAPicture,
    /// Or of a kind that Takumi does not read, like a moving PNG.
    Damaged,
    /// The screen has `MOST_PHOTOS`.
    TooMany,
    CardFull,
    /// The screen is no longer there.
    Gone,
    Failed(JobError),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Refusal::TooManyBytes => write!(f, "the file is larger than {} MB", MOST_BYTES >> 20),
            Refusal::TooManyPixels => {
                let millions = MOST_PIXELS / 1_000_000;
                write!(
                    f,
                    "the picture is larger than {millions} megapixels or {LONGEST_SIDE} pixels on a side"
                )
            }
            Refusal::NotAPicture => write!(f, "the file is neither a JPEG nor a PNG"),
            Refusal::Damaged => write!(f, "the picture is damaged or of a rare kind"),
            Refusal::TooMany => write!(f, "the screen has {MOST_PHOTOS} photos already"),
            Refusal::CardFull => write!(f, "the memory card is full"),
            Refusal::Gone => write!(f, "the screen is no longer there"),
            Refusal::Failed(error) => error.fmt(f),
        }
    }
}

/// An upload that lies on the card, in a file without a name.
pub struct Held(File);

/// The folder of a screen's photos. Their names are the times of adding in Unix seconds, or one more
/// than the largest before, so they stand in the order of adding.
pub struct Photos {
    folder: PathBuf,
}

impl Photos {
    /// `data` is the folder of the settings, `screen` the id of a screen, which people may write by
    /// hand.
    pub fn new(data: &Path, screen: &str) -> Result<Photos, String> {
        let mut parts = Path::new(screen).components();
        match (parts.next(), parts.next()) {
            (Some(Component::Normal(name)), None) if name == screen => Ok(Photos {
                folder: data.join("photos").join(name),
            }),
            _ => Err(format!("a screen called `{screen}` can have no photos")),
        }
    }

    /// In their order.
    pub fn names(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut names = Vec::new();
        for entry in entries {
            let name = entry?.file_name().to_string_lossy().into_owned();
            names.extend(number(&name).map(|number| (number, name)));
        }
        names.sort();
        Ok(names.into_iter().map(|(_, name)| name).collect())
    }

    /// Opens one of `names`.
    pub fn open(&self, name: &str) -> io::Result<File> {
        match number(name) {
            Some(_) => File::open(self.folder.join(name)),
            None => Err(ErrorKind::NotFound.into()),
        }
    }

    /// Checks an upload, turns it upright and keeps its pixels, and nothing else that is in the
    /// file. Gives the name of the photo. `program` does the work in a short process. `now`: none if
    /// the clock is not set.
    pub fn take(
        &self,
        program: &Path,
        Held(upload): Held,
        now: Option<Timestamp>,
    ) -> Result<String, Refusal> {
        let _guard = one_at_a_time(); // two would need twice the memory
        self.check_number()?;
        let new = self.folder.join("new");
        let taken = create(&new)
            .map_err(failed)
            .and_then(|output| run(program, &["take-photo"], upload, output))
            .and_then(|()| self.keep(&new, now).map_err(failed));
        if taken.is_err() {
            let _ = fs::remove_file(&new); // an error means that there was none
        }
        taken
    }

    /// The upload in a file without a name, which not even a loss of power leaves behind: it may
    /// say where it was taken. The board's folder for temporary files would be in its memory.
    pub fn hold(&self, upload: impl Read) -> Result<Held, Refusal> {
        self.check_number()?;
        let mut folders = DirBuilder::new();
        folders.recursive(true).mode(0o700);
        folders.create(&self.folder).map_err(failed)?;
        let mut file = {
            let _guard = one_at_a_time(); // only for this moment: a phone may send slowly
            let path = self.folder.join("upload");
            let file = create(&path).map_err(failed)?;
            fs::remove_file(path).map_err(failed)?;
            file
        };
        let length = io::copy(&mut upload.take(MOST_BYTES + 1), &mut file).map_err(failed)?;
        if length > MOST_BYTES {
            return Err(Refusal::TooManyBytes);
        }
        file.rewind().map_err(failed)?;
        Ok(Held(file))
    }

    /// Width and height of one of `names`, from the head of its file.
    pub fn size(&self, name: &str) -> io::Result<(u32, u32)> {
        let mut head = Vec::new();
        self.open(name)?.take(24).read_to_end(&mut head)?;
        intake::size(&head).map_err(|refusal| io::Error::other(refusal.to_string()))
    }

    /// One that is gone already is no error.
    pub fn remove(&self, name: &str) -> io::Result<()> {
        let number = number(name).ok_or(ErrorKind::InvalidInput)?;
        self.largest(number);
        gone(fs::remove_file(self.folder.join(name)), &self.folder)
    }

    /// With the folder, when its screen is removed.
    pub fn remove_all(&self) -> io::Result<()> {
        let _guard = one_at_a_time(); // or a photo that is being taken could stay behind
        self.last()?;
        let parent = self.folder.parent().expect("it lies in `photos`");
        gone(fs::remove_dir_all(&self.folder), parent)
    }

    fn check_number(&self) -> Result<(), Refusal> {
        match self.names().map_err(failed)?.len() < MOST_PHOTOS {
            true => Ok(()),
            false => Err(Refusal::TooMany),
        }
    }

    /// The largest number in the folder, now or since the program has started.
    fn last(&self) -> io::Result<u32> {
        let last = self.names()?.last().and_then(|name| number(name));
        Ok(self.largest(last.unwrap_or_default()))
    }

    /// The largest number that this folder has had, with this one. A browser may still have the
    /// picture of a photo that was removed, so no other one may get its name.
    fn largest(&self, number: u32) -> u32 {
        static LARGEST: Mutex<BTreeMap<PathBuf, u32>> = Mutex::new(BTreeMap::new());
        let mut all = LARGEST.lock().unwrap_or_else(PoisonError::into_inner);
        let largest = all.entry(self.folder.clone()).or_default();
        *largest = number.max(*largest);
        *largest
    }

    /// Gives the file its name once it is safe on the disk.
    fn keep(&self, new: &Path, now: Option<Timestamp>) -> io::Result<String> {
        File::open(new)?.sync_all()?;
        let next = self.last()?.checked_add(1);
        let next = next.ok_or_else(|| io::Error::other("the photos have run out of numbers"))?;
        let now = now.and_then(|now| u32::try_from(now.as_second()).ok());
        let next = next.max(now.unwrap_or_default());
        let name = format!("{next:06}.png");
        fs::rename(new, self.folder.join(&name))?;
        self.largest(next);
        // The folders may be new too.
        for folder in self.folder.ancestors().take(3) {
            File::open(folder)?.sync_all()?;
        }
        Ok(name)
    }
}

/// When a photo was added. None: the board had no time then.
pub fn added(name: &str) -> Option<Timestamp> {
    let time = number(name).filter(|&number| number >= FIRST_TIME)?;
    Timestamp::from_second(time.into()).ok()
}

/// Removed for good, also after a loss of power. `folder` is where it lay.
fn gone(removed: io::Result<()>, folder: &Path) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(()) => File::open(folder)?.sync_all(),
    }
}

fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn number(name: &str) -> Option<u32> {
    let digits = name.strip_suffix(".png")?;
    let all_digits = digits.bytes().all(|digit| digit.is_ascii_digit());
    digits.parse().ok().filter(|_| all_digits)
}

/// Readable and writable for the owner only. One that is left over goes first, with its rights.
pub(crate) fn create(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true).mode(0o600);
    options.open(path)
}

pub(crate) fn failed(error: io::Error) -> Refusal {
    if error.kind() == ErrorKind::StorageFull {
        return Refusal::CardFull;
    }
    Refusal::Failed(JobError::Failed(error.to_string()))
}

/// Has `program` make the photo `output` from `upload` with one of its hidden commands.
pub(crate) fn run(program: &Path, how: &[&str], upload: File, output: File) -> Result<(), Refusal> {
    let mut command = Command::new(program);
    command
        .args(how)
        .env_clear()
        .stdin(upload)
        .stdout(output)
        .stderr(Stdio::piped());
    let mut job = spawn(&mut command).map_err(failed)?;
    let stderr = job.stderr.take().expect("stderr is piped");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || sender.send(read(stderr))); // it ends with the job
    let stderr = receiver.recv_timeout(TIME_LIMIT);
    let _ = job.kill(); // an error means that it has ended already
    let status = job.wait().map_err(failed)?;
    let stderr = stderr.map_err(|_| Refusal::Failed(JobError::TimedOut))?;
    if status.success() {
        return Ok(());
    }
    let refusal = intake::refusal(status.code(), &stderr);
    Err(refusal.unwrap_or_else(|| Refusal::Failed(cause_of_death(&stderr))))
}
