//! Looks once a day for the list and for new versions of the installed plugins.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use inkberry_core::manifest::Head;
use inkberry_core::version::Version;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    Around, Fault, Follow, From, List, Look, Newer, News, Place, Source, Why, catalog, disk, git,
};
use crate::store::replace;

/// In seconds, like the next two.
const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// For everything that one look asks.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// `looked.json` beside the settings: when somebody was asked, and what came of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Looked {
    /// By the clock of the board, like all times here. None: only single plugins were looked for.
    at: Option<Timestamp>,
    /// Nobody has answered.
    is_silent: bool,
    is_list_silent: bool,
    /// The repository that was asked for the list.
    list: Option<String>,
    /// By the ids of the plugins.
    plugins: BTreeMap<String, Record>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    at: Timestamp,
    /// Of the installed version that this is about.
    sha256: String,
    /// What the place has now, if its manifest could be read. It stays when nobody answers.
    commit: Option<String>,
    version: Option<Version>,
    is_gone: bool,
    is_silent: bool,
}

/// What is known from before. Asks nobody. `folder` has the settings, here and below.
pub fn known(around: &Around, folder: &Path) -> News {
    news(&read(folder), around, folder)
}

/// Held while somebody is asked: whoever comes then waits for these answers.
static ASKING: Mutex<()> = Mutex::new(());

/// Asks, unless it is too early for that, and gives all that is known then. `repo` has the list.
pub fn look(what: Look, around: &Around, folder: &Path, repo: Option<&str>) -> News {
    let _asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut looked = read(folder);
    let Some(now) = around.now.wall else {
        // Without a clock no site can be trusted.
        let mut news = news(&looked, around, folder);
        match what {
            Look::Daily => {}
            Look::Now => news.is_silent = repo.is_some(),
            Look::One(id) => drop(news.silent.insert(id)),
        }
        return news;
    };
    let is_early = {
        let (at, pause) = match &what {
            Look::Daily if looked.list.as_deref() != repo => (None, DAY), // an update has moved it
            Look::Daily if looked.is_silent => (looked.at, HOUR),
            Look::Daily => (looked.at, DAY),
            Look::Now => (looked.at, MINUTE),
            Look::One(id) => (looked.plugins.get(id).map(|record| record.at), MINUTE),
        };
        // Whoever has waited for the lock is a little earlier than that. One from the future would
        // keep us from asking for as long as that.
        let is_recent = |at| (-5 * MINUTE..pause).contains(&now.duration_since(at).as_secs());
        at.is_some_and(is_recent)
    };
    let is_meant = |id: &String| match &what {
        Look::One(one) => one == id,
        _ => true,
    };
    let installed = around.installed.iter();
    let sources: Vec<_> = installed
        .filter_map(|(id, source)| Some((id, source.as_ref()?)))
        .filter(|(id, _)| is_meant(id))
        .collect();
    let of_list = repo.filter(|_| match &what {
        Look::One(_) => sources.iter().any(|(_, source)| source.listed),
        _ => true,
    });
    let places: Vec<_> = sources
        .iter()
        .filter_map(|(id, source)| match &source.from {
            From::Link { place, commit } if !source.listed && goes_on(&place.follow) => {
                Some((*id, *source, place, commit))
            }
            _ => None,
        })
        .collect();
    if is_early || of_list.is_none() && places.is_empty() {
        return news(&looked, around, folder);
    }

    let end = Instant::now() + TIME_LIMIT;
    let mut has_answered = false;
    if let Some(repo) = of_list {
        let is_there = catalog::update(folder, repo, around.program, around.fetch, end);
        looked.is_list_silent = !is_there;
        has_answered |= is_there;
        for (id, source) in sources.iter().filter(|(_, source)| source.listed) {
            let record = Record::new(now, &source.sha256);
            looked.plugins.insert((*id).clone(), record);
        }
    }
    let mut silent = Vec::new();
    for (id, source, place, commit) in places {
        let before = looked.plugins.remove(id);
        let before = before.filter(|record| record.sha256 == source.sha256);
        let mut record = before.unwrap_or_else(|| Record::new(now, &source.sha256));
        record.at = now;
        let host = place.repo.host;
        let answer = match silent.contains(&host) {
            true => None,
            false => ask(id, place, commit, &mut record, around, end),
        };
        record.is_silent = answer.is_none();
        match answer {
            Some(is_gone) => {
                record.is_gone = is_gone;
                has_answered = true;
            }
            None => silent.push(host),
        }
        looked.plugins.insert(id.clone(), record);
    }
    if !matches!(what, Look::One(_)) {
        looked.at = Some(now);
        looked.list = repo.map(str::to_owned);
        looked.is_silent = !has_answered;
    }
    looked
        .plugins
        .retain(|id, _| around.installed.contains_key(id));
    let json = serde_json::to_vec(&looked).expect("times and versions become JSON");
    // If it cannot be kept, we ask again the next time.
    let _ = replace(&folder.join("looked.json"), &json, None);
    news(&looked, around, folder)
}

impl Record {
    fn new(at: Timestamp, sha256: &str) -> Record {
        Record {
            at,
            sha256: sha256.to_owned(),
            commit: None,
            version: None,
            is_gone: false,
            is_silent: false,
        }
    }
}

/// A tag stays where it is.
fn goes_on(follow: &Follow) -> bool {
    !matches!(follow, Follow::Tag(_))
}

/// Asks the place of a plugin, and says whether it is gone. None: its host does not answer.
fn ask(
    id: &str,
    place: &Place,
    own: &str,
    record: &mut Record,
    around: &Around,
    end: Instant,
) -> Option<bool> {
    let commit = match git::commit(place, around.fetch, end) {
        Ok(commit) => commit,
        Err(fault) => return is_gone(&fault),
    };
    if record.commit.as_ref() == Some(&commit) {
        return Some(false);
    }
    record.version = None;
    record.commit = None;
    if commit == own {
        record.commit = Some(commit);
        return Some(false);
    }
    let manifest = match git::file(place, &commit, "plugin.toml", around.fetch, end) {
        Ok(manifest) => manifest,
        Err(fault) => return is_gone(&fault),
    };
    // With a mistake in it the author will repair it.
    let head = Head::read(&String::from_utf8_lossy(&manifest)).ok();
    if let Some(head) = head.filter(|head| head.id == id) {
        record.version = head.version;
        record.commit = Some(commit);
    }
    Some(false)
}

fn is_gone(fault: &Fault) -> Option<bool> {
    matches!(fault, Fault::NoPage { .. }).then_some(true)
}

fn read(folder: &Path) -> Looked {
    let json = fs::read(folder.join("looked.json")).ok();
    let looked = json.and_then(|json| serde_json::from_slice(&json).ok());
    looked.unwrap_or_default()
}

fn news(looked: &Looked, around: &Around, folder: &Path) -> News {
    let mut news = News {
        list: catalog::kept(folder, around.program, around.lang),
        is_silent: looked.is_list_silent,
        ..News::default()
    };
    for (id, source) in around.installed {
        if let Some(why) = against(&news.list, id, source.as_ref(), around) {
            news.withdrawn.insert(id.clone(), why);
        }
        let Some(source) = source else {
            continue; // nobody knows where it is from
        };
        let own = || {
            let manifest = fs::read_to_string(around.plugins.join(id).join("plugin.toml"));
            Head::read(&manifest.ok()?).ok()?.version
        };
        if source.listed {
            if looked.is_list_silent {
                news.silent.insert(id.clone());
            }
            let entry = news.list.entry_of(id, source);
            let version = entry.filter(|entry| entry.sha256 != source.sha256);
            if let Some(version) = version.map(|entry| entry.version) {
                compare(id, Some(version), own(), &mut news);
            }
            continue;
        }
        let From::Link { commit, .. } = &source.from else {
            continue;
        };
        let record = looked.plugins.get(id);
        let Some(record) = record.filter(|record| record.sha256 == source.sha256) else {
            continue;
        };
        if record.is_gone {
            news.gone.insert(id.clone());
        }
        if record.is_silent {
            news.silent.insert(id.clone());
        }
        if !record.is_gone && record.commit.as_ref().is_some_and(|its| its != commit) {
            compare(id, record.version, own(), &mut news);
        }
    }
    news
}

fn compare(id: &str, theirs: Option<Version>, own: Option<Version>, news: &mut News) {
    let version = match (theirs, own) {
        (Some(theirs), Some(own)) if theirs == own => return,
        (Some(theirs), Some(own)) if theirs < own => {
            news.older.insert(id.to_owned(), theirs);
            return;
        }
        (Some(theirs), Some(_)) => Some(theirs),
        _ => None, // then every change counts
    };
    news.newer.insert(id.to_owned(), Newer { version });
}

/// Also for one that was copied by hand, as far as its files tell.
fn against(list: &List, id: &str, source: Option<&Source>, around: &Around) -> Option<Why> {
    let hash = match source {
        Some(source) => source.sha256.clone(),
        None if list.withdrawn.iter().any(|its| its.sha256.is_some()) => {
            disk::hash(&around.plugins.join(id)).unwrap_or_default()
        }
        None => return None,
    };
    list.against(source, &hash)
}
