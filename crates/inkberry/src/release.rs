//! Whether a newer version of Inkberry is out. Only opening the page About asks.

use std::str::FromStr;
use std::sync::{Mutex, PoisonError};

use inkberry_core::manifest::Format;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::fetch::{Fetch, FetchRequest, Site};
use crate::store::Store;

/// Like "https://github.com/v-murygin/inkberry", set when the program is built. None: nobody is
/// asked.
pub const PROJECT: Option<&str> = option_env!("INKBERRY_PROJECT");

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

/// `newest.json` in the folder of the settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// By the clock of the board.
    pub at: Timestamp,
    /// None: there has been no answer yet.
    pub newest: Option<Version>,
}

const HOUR: i64 = 3600;
const HOST: &str = "api.github.com";
/// In bytes.
const LARGEST: usize = 64 * 1024;

/// Held while GitHub is asked: whoever comes then waits for that answer.
static ASKING: Mutex<()> = Mutex::new(());

/// As `v1.2.3` or `1.2.3`, and nothing else: a trial version has more behind it.
impl FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Version, ()> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let parts = text.split('.').map(|part| {
            let is_number = part.bytes().all(|byte| byte.is_ascii_digit());
            is_number.then(|| part.parse().ok()).flatten()
        });
        match parts.collect::<Option<Vec<_>>>().as_deref() {
            Some(&[major, minor, patch]) => Ok(Version {
                major,
                minor,
                patch,
            }),
            _ => Err(()),
        }
    }
}

/// The latest version of `project`, as far as it is known. Asks GitHub at most once in 24 hours,
/// also if there was no answer, and never without a clock.
pub fn newest(
    project: &str,
    store: &Store,
    now: Option<Timestamp>,
    fetch: &dyn Fetch,
) -> Option<Version> {
    let _asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
    // One from the future would keep us from asking for as long as that.
    let asked = store
        .asked()
        .filter(|asked| now.is_none_or(|now| asked.at <= now));
    let known = asked.as_ref().and_then(|asked| asked.newest);
    let Some(now) = now else {
        return known;
    };
    if asked.is_some_and(|asked| now.duration_since(asked.at).as_secs() < 24 * HOUR) {
        return known;
    }
    let Some(request) = request(project) else {
        return known;
    };
    // First, so that a restart in between does not make us ask twice.
    let mut asked = Asked {
        at: now,
        newest: known,
    };
    if store.save_asked(&asked).is_err() {
        return known;
    }
    let answer = fetch.fetch(&request).ok();
    let Some(version) = answer.and_then(|answer| version(&answer)) else {
        return known;
    };
    asked.newest = Some(version);
    let _ = store.save_asked(&asked); // the page has it all the same
    Some(version)
}

/// None if this is no project on GitHub.
fn request(project: &str) -> Option<FetchRequest> {
    let project = project.strip_prefix("https://github.com/")?;
    let (owner, name) = project.split_once('/')?;
    Some(FetchRequest {
        url: format!("https://{HOST}/repos/{owner}/{name}/releases/latest"),
        sites: vec![Site {
            https: true,
            host: HOST.to_owned(),
            port: 443,
        }],
        format: Format::Json,
        largest: LARGEST,
    })
}

fn version(answer: &[u8]) -> Option<Version> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    let release: Release = serde_json::from_slice(answer).ok()?;
    release.tag_name.parse().ok()
}
