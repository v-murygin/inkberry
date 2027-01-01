//! Whether a newer version of Inkberry is out. Only opening the page About asks.

use std::sync::{Mutex, PoisonError};

use inkberry_core::manifest::Format;
pub use inkberry_core::version::Version;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::fetch::{Fetch, FetchRequest, Site};
use crate::store::Store;

/// Like "https://github.com/v-murygin/inkberry", set when the program is built. None: nobody is
/// asked.
pub const PROJECT: Option<&str> = option_env!("INKBERRY_PROJECT");
/// The repository with the plugins by others and their list, set in the same way.
pub const PLUGINS: Option<&str> = option_env!("INKBERRY_PLUGINS");

/// That of this program.
pub fn own_version() -> Version {
    let version = env!("CARGO_PKG_VERSION").parse();
    version.expect("Cargo.toml has three numbers")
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
        at_home: Vec::new(),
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
    let tag = release.tag_name.strip_prefix('v');
    tag.unwrap_or(&release.tag_name).parse().ok()
}
