//! The list of plugins that the makers of Inkberry have looked through: the branch `catalog` in the
//! repository of the plugins, and the folder `catalog/` beside the settings of a board.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use inkberry_core::manifest::{Category, check_name};
use inkberry_core::rights::{Key, Rights};
use inkberry_core::version::Version;
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::link::{self, Kind, Part, Pasted, is_commit};
use super::{Entry, Follow, List, Place, Why, Withdrawn, git};
use crate::fetch::Fetch;
use crate::languages::base;
use crate::store::replace;
use crate::web::auth::hex;

/// The newest format of the list that this program reads.
pub const FORMAT: u64 = 1;
/// In bytes, like the next one.
const LARGEST: u64 = 512 << 10;
pub const LARGEST_PICTURE: u64 = 100 << 10;
/// For one picture.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// `plugins.json` as `publish` writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub format: u64,
    /// See `List::first`.
    #[serde(default)]
    pub first: Vec<String>,
    pub plugins: Vec<Line>,
    #[serde(default)]
    pub withdrawn: Vec<Taken>,
}

/// An entry of the file. Everything but the link comes from the files of the plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub link: String,
    pub commit: String,
    pub sha256: String,
    pub version: Version,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inkberry: Option<Version>,
    pub author: String,
    pub licence: String,
    pub category: String,
    /// By language, like the next one.
    pub name: BTreeMap<String, String>,
    pub about: BTreeMap<String, String>,
    /// A card of the list says it, and whether it needs a key.
    pub may: Rights,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    pub picture: String,
}

/// What nobody should have any more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Taken {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub why: String,
}

/// The file before its parts are read, one after the other: all together they take many times as much
/// memory as their text.
#[derive(Deserialize)]
struct Unread<'a> {
    format: u64,
    #[serde(borrow)]
    first: Option<&'a RawValue>,
    #[serde(borrow)]
    plugins: Option<&'a RawValue>,
    #[serde(borrow)]
    withdrawn: Option<&'a RawValue>,
}

/// Leaves out what this program cannot use, and every language but `lang` and English.
pub fn read(json: &[u8], program: Version, lang: &str) -> Result<List, String> {
    if json.len() as u64 > LARGEST {
        return Err(format!("the list is larger than {} KB", LARGEST >> 10));
    }
    let file: Unread = serde_json::from_slice(json).map_err(|error| error.to_string())?;
    let is_newer = file.format > FORMAT;
    let lines = parts(file.plugins.filter(|_| !is_newer));
    let lines = lines.filter_map(|line| serde_json::from_str::<Line>(line.get()).ok());
    let lines = lines.filter(|line| line.inkberry.is_none_or(|needs| needs <= program));
    let entries = lines.filter_map(entry).map(|mut entry| {
        in_language(&mut entry.name, lang);
        in_language(&mut entry.about, lang);
        entry
    });
    let first = parts(file.first).filter_map(|id| serde_json::from_str(id.get()).ok());
    let taken = parts(file.withdrawn);
    let taken = taken.filter_map(|its| serde_json::from_str::<Taken>(its.get()).ok());
    Ok(List {
        entries: entries.collect(),
        first: first.collect(),
        withdrawn: taken.filter_map(|its| withdrawn(&its)).collect(),
        is_newer,
    })
}

/// None if it is no list.
fn parts(list: Option<&RawValue>) -> impl Iterator<Item = &RawValue> {
    let list = list.and_then(|list| serde_json::from_str::<Vec<_>>(list.get()).ok());
    list.into_iter().flatten()
}

/// Drops the texts that no page shows.
fn in_language(texts: &mut BTreeMap<String, String>, lang: &str) {
    let is_shown = |its: &String| [lang, base(lang), "en"].contains(&its.as_str());
    if texts.keys().any(is_shown) {
        texts.retain(|its, _| is_shown(its));
    }
}

pub(super) fn entry(line: Line) -> Option<Entry> {
    let is_good = check_name(&line.id).is_ok()
        && is_commit(&line.commit)
        && is_hash(&line.sha256, 64)
        && line.name.contains_key("en")
        && letters(&line.picture).is_some_and(|(id, _)| id == line.id);
    is_good.then_some(())?;
    Some(Entry {
        category: Category::of(&line.category).unwrap_or(Category::Other),
        place: place(&line.link)?,
        id: line.id,
        commit: line.commit,
        sha256: line.sha256,
        version: line.version,
        author: line.author,
        name: line.name,
        about: line.about,
        may: line.may,
        key: line.key,
        picture: line.picture,
    })
}

/// None: nothing can be told by it.
pub(super) fn withdrawn(taken: &Taken) -> Option<Withdrawn> {
    let sha256 = taken.sha256.clone().filter(|hash| is_hash(hash, 64));
    let place = taken.link.as_deref().and_then(place);
    (place.is_some() || sha256.is_some()).then_some(Withdrawn {
        place,
        sha256,
        why: match taken.why.as_str() {
            "harmful" => Why::Harmful,
            "broken" => Why::Broken,
            "rights" => Why::Rights,
            _ => Why::Other,
        },
    })
}

pub(super) fn is_hash(text: &str, length: usize) -> bool {
    let is_digit = |byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    text.len() == length && text.bytes().all(is_digit)
}

/// The id and the letters of the hash in the name of a picture, like "rates-1a2b3c4d.png".
fn letters(picture: &str) -> Option<(&str, &str)> {
    let (id, letters) = picture.strip_suffix(".png")?.rsplit_once('-')?;
    is_hash(letters, 8).then_some((id, letters))
}

/// The name for a picture. It changes with the picture.
pub(super) fn name_of(id: &str, picture: &[u8]) -> String {
    let hash = hex(digest(&SHA256, picture).as_ref());
    format!("{id}-{}.png", &hash[..8])
}

/// What the link of an entry leads to. Nobody is asked, so the name of a branch ends at the first `/`;
/// `publish` takes no others.
pub(super) fn place(link: &str) -> Option<Place> {
    let Pasted { repo, part } = link::read(link).ok()?;
    let mut folder = String::new();
    let follow = match part {
        Part::Whole => Follow::Head,
        Part::Latest => Follow::Latest,
        Part::Tag(tag) => Follow::Tag(tag),
        Part::Tree { rest, kind } => {
            let (name, rest) = rest.split_once('/').unwrap_or((&rest, ""));
            folder = rest.to_owned();
            match kind {
                Some(Kind::Tag) => Follow::Tag(name.to_owned()),
                _ => Follow::Branch(name.to_owned()),
            }
        }
    };
    Some(Place {
        repo,
        follow,
        folder,
    })
}

fn path(folder: &Path) -> PathBuf {
    folder.join("catalog/plugins.json")
}

/// The list on the card. `folder` has the settings, here and below.
pub fn kept(folder: &Path, program: Version, lang: &str) -> List {
    let list = fs::read(path(folder)).ok();
    let list = list.and_then(|json| read(&json, program, lang).ok());
    list.unwrap_or_default()
}

/// Asks `repo` for the list. False: it did not come, and the kept one stays.
pub fn update(
    folder: &Path,
    repo: &str,
    program: Version,
    fetch: &dyn Fetch,
    end: Instant,
) -> bool {
    let Some(json) = get(repo, "plugins.json", LARGEST, fetch, end) else {
        return false;
    };
    let Ok(list) = read(&json, program, "en") else {
        return false;
    };
    let path = path(folder);
    if fs::read(&path).is_ok_and(|old| old == json) {
        return true;
    }
    if save(&path, &json).is_err() {
        return false; // a full card is said elsewhere
    }
    for picture in fs::read_dir(pictures(folder))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = picture.file_name();
        if list.entries.iter().all(|entry| *entry.picture != *name) {
            let _ = fs::remove_file(picture.path()); // it only takes space
        }
    }
    true
}

fn pictures(folder: &Path) -> PathBuf {
    folder.join("catalog/pictures")
}

fn save(path: &Path, content: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("it is in `catalog`"))?;
    replace(path, content, None)
}

/// A file from the branch `catalog` of `repo`, which is on GitHub.
fn get(repo: &str, file: &str, largest: u64, fetch: &dyn Fetch, end: Instant) -> Option<Vec<u8>> {
    let name = repo.strip_prefix("https://github.com/")?;
    let host = "raw.githubusercontent.com";
    let url = format!("https://{host}/{name}/catalog/{file}");
    let mut content = Vec::new();
    let sites = [git::site(host)];
    let asked = git::plain(&url, &sites, largest, end);
    fetch.download(&asked, &mut content).ok()?;
    Some(content)
}

/// Two pictures are fetched at a time. The same one always has the same lane, so nobody fetches it
/// twice.
static LANES: [Mutex<()>; 2] = [Mutex::new(()), Mutex::new(())];

/// The picture of an entry: from the card, or once from `repo`. `name` stands in the list.
pub fn picture(name: &str, folder: &Path, repo: &str, fetch: &dyn Fetch) -> Option<Bytes> {
    let (id, letters) = letters(name)?;
    let path = pictures(folder).join(name);
    let is_it = |picture: &Vec<u8>| name_of(id, picture) == name;
    let lane = usize::from(letters.as_bytes()[7] % 2);
    let _alone = LANES[lane].lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(picture) = fs::read(&path).ok().filter(is_it) {
        return Some(picture.into());
    }
    let end = Instant::now() + TIME_LIMIT;
    let picture = get(
        repo,
        &format!("pictures/{name}"),
        LARGEST_PICTURE,
        fetch,
        end,
    )?;
    if !is_it(&picture) {
        return None;
    }
    let _ = save(&path, &picture); // the page has it all the same
    Some(picture.into())
}
