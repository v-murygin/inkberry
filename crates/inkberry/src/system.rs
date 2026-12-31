//! What the program may ask of the system that it runs on. It has no rights there: it leaves an
//! empty file, and `packaging/system.sh` does as root what the name of the file says.

use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

/// Both as in `packaging/system.sh`.
const WISHES: &str = "/run/inkberry";
const WORD: &str = "/run/inkberry-system";
/// After this a wish that root has not taken is taken back: whoever waits for it has given up.
pub const PATIENCE: Duration = Duration::from_secs(15);
/// How long the word of root counts. By then a board that goes off is off, also if nobody has said
/// that it has failed.
const SAID: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Off,
    Restart,
}

impl Wish {
    const ALL: [Wish; 2] = [Wish::Off, Wish::Restart];

    /// That of its file, of the word of root and in forms.
    pub fn name(self) -> &'static str {
        match self {
            Wish::Off => "off",
            Wish::Restart => "restart",
        }
    }

    pub fn named(name: &str) -> Option<Wish> {
        Wish::ALL.into_iter().find(|wish| wish.name() == name)
    }
}

/// What has become of the last wish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Root has not taken it yet.
    Waiting(Wish),
    Doing(Wish),
    /// The board has only just started. With this pause a stolen sign-in cannot switch it off again
    /// and again before somebody can remove that phone.
    Early,
    Failed(Wish),
}

#[derive(Clone, Debug)]
pub struct System {
    wishes: PathBuf,
    word: PathBuf,
    last: Option<Asked>,
}

#[derive(Clone, Copy, Debug)]
struct Asked {
    wish: Wish,
    /// On the clock of `Now::steady`: the wall clock can jump by days.
    at: Duration,
    /// Whether nobody has taken it.
    is_unheard: bool,
}

impl System {
    /// `folder`: `$RUNTIME_DIRECTORY`. Only the service of the installer has the right one, and with
    /// it somebody who looks there.
    pub fn of_service(folder: Option<&OsStr>) -> Option<System> {
        let is_there = folder.is_some_and(|folder| folder == WISHES);
        is_there.then(|| System::new(WISHES.into(), WORD.into()))
    }

    /// `wishes`: the folder for them. A wish that lies there is an old one and goes.
    pub fn new(wishes: PathBuf, word: PathBuf) -> System {
        for wish in Wish::ALL {
            let _ = fs::remove_file(wishes.join(wish.name())); // usually there is none
        }
        System {
            wishes,
            word,
            last: None,
        }
    }

    /// Does nothing while another wish is under way.
    pub fn ask(&mut self, wish: Wish, now: Duration) {
        let progress = self.progress(now);
        if matches!(progress, Some(Progress::Waiting(_) | Progress::Doing(_))) {
            return;
        }
        let written = fs::write(self.wishes.join(wish.name()), "");
        self.last = Some(Asked {
            wish,
            at: now,
            is_unheard: written.is_err(),
        });
    }

    /// Takes the last wish back if its time is over.
    pub fn take_back(&mut self, now: Duration) {
        if let Some(asked) = &mut self.last
            && now.saturating_sub(asked.at) >= PATIENCE
            && fs::remove_file(self.wishes.join(asked.wish.name())).is_ok()
        {
            asked.is_unheard = true;
        }
    }

    pub fn progress(&self, now: Duration) -> Option<Progress> {
        let Asked {
            wish,
            at,
            is_unheard,
        } = self.last?;
        if !is_unheard && self.wishes.join(wish.name()).exists() {
            return Some(Progress::Waiting(wish));
        }
        // Root writes its word before it takes the wish.
        let word = fs::read_to_string(&self.word).unwrap_or_default();
        let progress = match word.trim() {
            word if !is_unheard && word == wish.name() => Progress::Doing(wish),
            "early" if !is_unheard => Progress::Early,
            _ => Progress::Failed(wish),
        };
        (now.saturating_sub(at) < SAID).then_some(progress)
    }
}
