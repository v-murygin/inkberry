//! The uploaded pictures of a screen.

pub mod intake;

use std::fmt;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;

use inkberry_core::job::JobError;

use crate::job::{TIME_LIMIT, cause_of_death, read, spawn};
pub use intake::{LONGEST_SIDE, MOST_PIXELS};

/// Room for `MOST_PIXELS` in a PNG that did not get smaller. The short process holds the file beside
/// its pixels: with 8 MB some would not fit into its memory.
pub const MOST_BYTES: u64 = 6 << 20;

/// Why an upload was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooManyBytes,
    TooManyPixels,
    NotAPicture,
    /// Or of a kind that Takumi does not read, like a moving PNG.
    Damaged,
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
            Refusal::Failed(error) => error.fmt(f),
        }
    }
}

/// The folder of a screen's photos. Their names are numbers, in the order of the uploads.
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
    /// file. Gives the name of the photo. `program` does the work in a short process.
    pub fn take(&self, program: &Path, upload: impl Read) -> Result<String, Refusal> {
        let upload = self.hold(upload)?;
        let _guard = one_at_a_time(); // two would need twice the memory
        let new = self.folder.join("new");
        let taken = create(&new)
            .map_err(failed)
            .and_then(|output| run(program, upload, output))
            .and_then(|()| self.keep(&new).map_err(failed));
        if taken.is_err() {
            let _ = fs::remove_file(&new); // an error means that there was none
        }
        taken
    }

    /// The upload in a file without a name, which not even a loss of power leaves behind: it may
    /// say where it was taken. The board's folder for temporary files would be in its memory.
    fn hold(&self, upload: impl Read) -> Result<File, Refusal> {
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
        Ok(file)
    }

    /// Gives the file its name once it is safe on the disk.
    fn keep(&self, new: &Path) -> io::Result<String> {
        File::open(new)?.sync_all()?;
        let last = self.names()?.last().and_then(|name| number(name));
        let next = last.unwrap_or(0).checked_add(1);
        let next = next.ok_or_else(|| io::Error::other("the photos have run out of numbers"))?;
        let name = format!("{next:06}.png");
        fs::rename(new, self.folder.join(&name))?;
        // The folders may be new too.
        for folder in self.folder.ancestors().take(3) {
            File::open(folder)?.sync_all()?;
        }
        Ok(name)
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
fn create(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true).mode(0o600);
    options.open(path)
}

fn failed(error: io::Error) -> Refusal {
    Refusal::Failed(JobError::Failed(error.to_string()))
}

/// Has `program` make the photo `output` from `upload`.
fn run(program: &Path, upload: File, output: File) -> Result<(), Refusal> {
    let mut command = Command::new(program);
    command
        .arg("take-photo")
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
