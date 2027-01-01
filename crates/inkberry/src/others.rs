//! Plugins by other people: from a link, a file or the list to a folder in `plugins/`.
//!
//! Each step has a file: `link` reads what was pasted, `git` finds the commit and its files, `archive`
//! takes the plugins out, and `disk` puts them in their place. `catalog` is the list, `look` asks once
//! a day, `author` checks a link on a terminal, and `publish` is for the repository that has the list.

pub mod archive;
pub mod author;
pub mod catalog;
pub mod disk;
pub mod git;
pub mod link;
pub mod look;
pub mod publish;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use inkberry_core::app::{Now, Setup};
use inkberry_core::job::JobError;
use inkberry_core::manifest::{Category, FORMAT, Head};
use inkberry_core::rights::{Key, Rights};
use inkberry_core::version::Version;
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use self::archive::Problem;
pub use self::author::check_link;
use self::disk::Aside;
use crate::fetch::{Fetch, escape_all};
use crate::job::script::runs;
use crate::job::{self, confine::CONFINES};
use crate::plugins::{self, Plugin};
use crate::run::{of_sample, png};

/// What somebody wants to have.
pub enum Wanted {
    Link(String),
    /// By the id of an entry in the list.
    Listed(String),
    /// What the place of this installed plugin has now.
    Newer(String),
    /// Already at `aside.archive()`.
    File {
        name: String,
        aside: Aside,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Host {
    #[serde(rename = "github.com")]
    GitHub,
    #[serde(rename = "gitlab.com")]
    GitLab,
    #[serde(rename = "codeberg.org")]
    Codeberg,
}

impl Host {
    pub const ALL: [Host; 3] = [Host::GitHub, Host::GitLab, Host::Codeberg];

    pub fn name(self) -> &'static str {
        match self {
            Host::GitHub => "github.com",
            Host::GitLab => "gitlab.com",
            Host::Codeberg => "codeberg.org",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    pub host: Host,
    /// Like `mila-example/inkberry-rates`.
    pub path: String,
}

/// Which commit of a repository counts later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Follow {
    /// The newest of the default branch.
    Head,
    Branch(String),
    /// No other than this.
    Tag(String),
    /// That of the latest release.
    Latest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    #[serde(flatten)]
    pub repo: Repo,
    pub follow: Follow,
    /// Empty: the plugin is not in a folder.
    pub folder: String,
}

impl Place {
    /// Whether both have the same plugin, whichever version. The hosts do not tell capitals apart in
    /// the names of owners and repositories.
    pub fn is_same(&self, other: &Place) -> bool {
        self.repo.host == other.repo.host
            && self.repo.path.eq_ignore_ascii_case(&other.repo.path)
            && self.folder == other.folder
    }

    /// The page of it. None: only one of its files has a page, or the name of the branch has a `/`,
    /// which nobody can tell from a folder.
    pub fn link(&self) -> Option<String> {
        let escape = |path: &str| {
            path.split('/')
                .map(escape_all)
                .collect::<Vec<_>>()
                .join("/")
        };
        let host = self.repo.host;
        let below = |start: &str, name: &str| match self.folder.is_empty() {
            true => format!("{start}/{}", escape(name)),
            false => format!("{start}/{}/{}", escape(name), escape(&self.folder)),
        };
        let page = match (&self.follow, host) {
            (Follow::Head, _) => String::new(),
            (Follow::Latest, _) => "/releases/latest".to_owned(),
            (Follow::Branch(name), Host::GitHub) => below("/tree", name),
            (Follow::Branch(name), Host::GitLab) => below("/-/tree", name),
            (Follow::Branch(name), Host::Codeberg) => below("/src/branch", name),
            (Follow::Tag(name), Host::Codeberg) if !self.folder.is_empty() => {
                below("/src/tag", name)
            }
            (Follow::Tag(name), Host::GitLab) => below("/-/releases", name),
            (Follow::Tag(name), _) => below("/releases/tag", name),
        };
        let link = format!("https://{}/{}{page}", host.name(), self.repo.path);
        (catalog::place(&link).as_ref() == Some(self)).then_some(link)
    }
}

/// Like `github.com/mila-example/plugins/rates`.
impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.repo.host.name(), self.repo.path)?;
        match self.folder.is_empty() {
            true => Ok(()),
            false => write!(f, "/{}", self.folder),
        }
    }
}

/// `.source.json` in the folder of a plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub format: u32,
    pub sha256: String,
    /// Of the files.
    pub date: Option<Date>,
    /// Its files are those of an entry in the list.
    pub listed: bool,
    pub from: From,
}

impl Source {
    /// Whether whoever trusts files from here can trust those from `other` as well, and what comes
    /// from there later. A file can come from anybody.
    pub fn is_as_trusted(&self, other: &Source) -> bool {
        let is_same_place = match (&self.from, &other.from) {
            (From::Link { place, .. }, From::Link { place: new, .. }) => place.is_same(new),
            (_, From::File { .. }) => self.sha256 == other.sha256,
            _ => false,
        };
        is_same_place || self.listed && other.listed
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum From {
    Link {
        #[serde(flatten)]
        place: Place,
        commit: String,
    },
    File {
        name: String,
    },
}

impl fmt::Display for From {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            From::Link { place, .. } => place.fmt(f),
            From::File { name } => name.fmt(f),
        }
    }
}

/// Plugins that were read. Their folder is deleted when this is dropped.
pub struct Staged {
    pub offers: Vec<Offer>,
    _aside: Aside,
}

impl Staged {
    /// The folders of the offers lie in `aside`.
    pub fn new(aside: Aside, offers: Vec<Offer>) -> Staged {
        Staged {
            offers,
            _aside: aside,
        }
    }
}

pub struct Offer {
    pub plugin: Result<Arc<Plugin>, Fault>,
    pub folder: PathBuf,
    pub source: Source,
    /// Drawn once, by whoever asks first. None: it has no sample, or this computer may not draw it.
    pub picture: OnceLock<Result<Option<Bytes>, Fault>>,
}

/// Why it does not go on: one for each line of the table "Errors" in the design. No text quotes the
/// link that was pasted; those of `Mistake`, `NotDrawn` and `Failed` are in English, for the author
/// or the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    NoAddress,
    NoFile,
    NoPage {
        host: String,
    },
    /// The link ends before the name of a repository.
    Incomplete {
        host: String,
    },
    OtherHost,
    OneState,
    NoPlugin {
        host: String,
    },
    NoPluginInFile {
        name: String,
    },
    NotAnArchive {
        name: String,
    },
    NotWhole,
    TooLarge {
        name: String,
        /// In bytes.
        most: u64,
    },
    TooMany {
        most: usize,
    },
    Mistake {
        text: String,
        /// The page on which the author can be reached.
        author: Option<String>,
    },
    NotDrawn(String),
    NotShut,
    Newer {
        name: String,
        needs: Option<Version>,
    },
    BuiltIn {
        id: String,
    },
    Elsewhere {
        id: String,
        name: String,
        whence: String,
    },
    Full,
    NeedsScripts,
    Withdrawn(Why),
    Differs,
    NoNetwork,
    Pause {
        host: String,
        until: Option<Timestamp>,
    },
    NoAnswer {
        host: String,
    },
    TooSlow,
    Busy,
    CardFull,
    Expired,
    Changed,
    NotTicked,
    Failed(String),
}

/// Why the makers of Inkberry advise against a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Harmful,
    Broken,
    Rights,
    /// A word that this program does not know.
    Other,
}

/// What the list and the places of the installed plugins say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub list: List,
    /// The answers are on their way.
    pub is_asking: bool,
    /// The list did not come the last time.
    pub is_silent: bool,
    /// By the ids of the installed plugins, like the next four.
    pub newer: BTreeMap<String, Newer>,
    /// Their place has a lower version than they have.
    pub older: BTreeMap<String, Version>,
    /// Their place is no longer there.
    pub gone: BTreeSet<String>,
    /// The host of their place did not answer the last time.
    pub silent: BTreeSet<String>,
    pub withdrawn: BTreeMap<String, Why>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Newer {
    /// None: the plugin has no versions, but its files have changed.
    pub version: Option<Version>,
}

/// `plugins.json`, as far as this program can use it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub entries: Vec<Entry>,
    /// The ids of those that stand first on the page "Plugins", in this order.
    pub first: Vec<String>,
    pub withdrawn: Vec<Withdrawn>,
    /// It needs a newer Inkberry.
    pub is_newer: bool,
}

impl List {
    /// The entry that an installed plugin follows.
    pub fn entry_of(&self, id: &str, source: &Source) -> Option<&Entry> {
        let mut entries = self.entries.iter();
        entries.find(|entry| source.listed && entry.id == id)
    }

    /// Whether the makers of Inkberry advise against a plugin. `source`: None if it was copied by
    /// hand.
    pub fn against(&self, source: Option<&Source>, sha256: &str) -> Option<Why> {
        let is_there = |place: &Place| match source.map(|source| &source.from) {
            Some(From::Link { place: its, .. }) => place.is_same(its),
            _ => false,
        };
        let mut withdrawn = self.withdrawn.iter();
        let found = withdrawn.find(|its| {
            its.sha256.as_deref() == Some(sha256) || its.place.as_ref().is_some_and(is_there)
        });
        found.map(|its| its.why)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub category: Category,
    pub place: Place,
    pub commit: String,
    pub sha256: String,
    pub version: Version,
    pub author: String,
    /// In the language of the panel and in English, like the next one, by language.
    pub name: BTreeMap<String, String>,
    pub about: BTreeMap<String, String>,
    pub may: Rights,
    pub key: Option<Key>,
    /// The name of its file.
    pub picture: String,
}

/// It hits a plugin if one of the two is the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Withdrawn {
    pub place: Option<Place>,
    pub sha256: Option<String>,
    pub why: Why,
}

/// Which version of a plugin a page has shown as the installed one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Nothing,
    /// Copied by hand.
    ByHand,
    Hash(String),
}

impl Seen {
    /// What is there now. `sources` are those of `State`.
    pub fn now(sources: &BTreeMap<String, Option<Source>>, id: &str) -> Seen {
        match sources.get(id) {
            None => Seen::Nothing,
            Some(None) => Seen::ByHand,
            Some(Some(source)) => Seen::Hash(source.sha256.clone()),
        }
    }

    /// The word that a form carries.
    pub fn word(&self) -> &str {
        match self {
            Seen::Nothing => "none",
            Seen::ByHand => "by-hand",
            Seen::Hash(hash) => hash,
        }
    }

    pub fn of(word: &str) -> Seen {
        match word {
            "none" => Seen::Nothing,
            "by-hand" => Seen::ByHand,
            hash => Seen::Hash(hash.to_owned()),
        }
    }
}

/// What to look for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// The list and all installed plugins, unless that was done today.
    Daily,
    Now,
    /// One installed plugin, by its id.
    One(String),
}

/// What a check or a look needs to know.
pub struct Around<'a> {
    /// The folder with the copied plugins.
    pub plugins: &'a Path,
    /// `State::sources`.
    pub installed: &'a BTreeMap<String, Option<Source>>,
    pub news: &'a News,
    pub program: Version,
    /// Of the panel. A fault names a plugin in it.
    pub lang: &'a str,
    pub now: Now,
    pub fetch: &'a dyn Fetch,
    /// Has the first sample drawn, as `draw` does.
    pub draw: &'a dyn Fn(&Offer) -> Result<Option<Bytes>, Fault>,
}

/// The longest that a check may take, in minutes.
pub const MINUTES: u64 = 5;

/// What an archive is searched for.
struct Search<'a> {
    /// For a link the place that was meant. The folder of each plugin takes the place of its own.
    from: From,
    /// Only the plugin in exactly this folder, and not those below it.
    is_exact: bool,
    /// The files must be those of this entry.
    entry: Option<&'a Entry>,
}

impl<'a> Search<'a> {
    fn of(entry: &'a Entry) -> Search<'a> {
        Search {
            from: From::Link {
                place: entry.place.clone(),
                commit: entry.commit.clone(),
            },
            is_exact: true,
            entry: Some(entry),
        }
    }
}

/// Gets what is wanted, reads it and looks whether it can be installed. Nothing is installed. A
/// single plugin that cannot be installed is a fault; of several, each has its own.
pub fn check(wanted: Wanted, around: &Around) -> Result<Staged, Fault> {
    let end = Instant::now() + Duration::from_secs(60 * MINUTES);
    let by_link = |(place, commit), is_exact| Search {
        from: From::Link { place, commit },
        is_exact,
        entry: None,
    };
    let list = &around.news.list;
    let (search, aside) = match wanted {
        Wanted::File { name, aside } => {
            let search = Search {
                from: From::File { name },
                is_exact: false,
                entry: None,
            };
            (search, Some(aside))
        }
        Wanted::Link(link) => {
            let found = git::find(&link::read(&link)?, around.fetch, end)?;
            (by_link(found, false), None)
        }
        Wanted::Listed(id) => {
            let entry = list.entries.iter().find(|entry| entry.id == id);
            (Search::of(entry.ok_or(Fault::Expired)?), None)
        }
        Wanted::Newer(id) => {
            let source = around.installed.get(&id).and_then(Option::as_ref);
            let source = source.ok_or(Fault::Expired)?;
            let search = match (list.entry_of(&id, source), &source.from) {
                (Some(entry), _) => Search::of(entry),
                (None, From::Link { place, .. }) => {
                    let commit = git::commit(place, around.fetch, end)?;
                    by_link((place.clone(), commit), true)
                }
                (None, From::File { .. }) => return Err(Fault::Expired),
            };
            (search, None)
        }
    };
    let aside = match aside {
        Some(aside) => aside,
        None => get(&search.from, around, end)?,
    };
    let offers = read(&search, &aside, around)?;
    if let [offer] = &offers[..] {
        offer.plugin.as_ref().map_err(Fault::clone)?;
        (around.draw)(offer)?;
    }
    Ok(Staged::new(aside, offers))
}

/// Brings the archive of a commit to the card.
fn get(from: &From, around: &Around, end: Instant) -> Result<Aside, Fault> {
    let From::Link { place, commit } = from else {
        unreachable!("a file is there already");
    };
    let failed = |error: io::Error| disk::fault(&error);
    let aside = Aside::new(around.plugins).map_err(failed)?;
    let mut file = File::create(aside.archive()).map_err(failed)?;
    git::archive(place, commit, around.fetch, end, &mut file)?;
    Ok(aside)
}

fn read(search: &Search, aside: &Aside, around: &Around) -> Result<Vec<Offer>, Fault> {
    let below = match &search.from {
        From::Link { place, .. } => &place.folder,
        From::File { .. } => "",
    };
    let found = archive::read(&aside.archive(), below, aside.folder());
    let found = found.map_err(|problem| unread(&problem, &search.from))?;
    fs::remove_file(aside.archive()).map_err(|error| disk::fault(&error))?;
    let mut offers = Vec::new();
    for (number, found) in found.into_iter().enumerate() {
        if search.is_exact && found.path != below {
            continue;
        }
        let mut source = Source {
            format: FORMAT,
            sha256: String::new(),
            date: found.date,
            listed: false,
            from: match &search.from {
                From::Link { place, commit } => From::Link {
                    place: Place {
                        folder: found.path,
                        ..place.clone()
                    },
                    commit: commit.clone(),
                },
                file => file.clone(),
            },
        };
        let folder = aside.folder().join(number.to_string());
        let taken = found.folder.map(drop);
        let plugin = judge(taken, &folder, &mut source, search.entry, around);
        if plugin.is_ok() {
            disk::finish(&folder, &source).map_err(|error| disk::fault(&error))?;
        }
        offers.push(Offer {
            plugin: plugin.map(Arc::new),
            folder,
            source,
            picture: OnceLock::new(),
        });
    }
    match (&search.from, offers.is_empty()) {
        (_, false) => Ok(offers),
        (From::File { name }, _) => Err(Fault::NoPluginInFile { name: name.clone() }),
        (From::Link { place, .. }, _) => {
            let host = place.repo.host.name().to_owned();
            Err(Fault::NoPlugin { host })
        }
    }
}

/// Why nothing could be taken out of an archive.
fn unread(problem: &Problem, from: &From) -> Fault {
    let name = match from {
        From::Link { place, .. } => {
            let mut parts = place.repo.path.rsplit('/');
            parts.next().unwrap_or_default().to_owned()
        }
        From::File { name } => name.clone(),
    };
    match problem {
        Problem::NotAnArchive => match from {
            From::Link { .. } => Fault::NotWhole,
            From::File { .. } => Fault::NotAnArchive { name },
        },
        Problem::TooLarge => Fault::TooLarge {
            name,
            most: archive::LARGEST_UNPACKED,
        },
        Problem::TooMany => Fault::TooMany {
            most: archive::MOST_AT_ONCE,
        },
        Problem::Card(error) => disk::fault(error),
    }
}

/// Whether a plugin that lies in `folder` can be installed. The first reason not to is the most useful
/// one. `taken`: the mistake in its files, if the archive had one.
fn judge(
    taken: Result<(), String>,
    folder: &Path,
    source: &mut Source,
    entry: Option<&Entry>,
    around: &Around,
) -> Result<Plugin, Fault> {
    // With a mistake in the files it may not be there, and one of its own is named below.
    let manifest = fs::read_to_string(folder.join("plugin.toml")).unwrap_or_default();
    if let Ok(head) = Head::read(&manifest) {
        if head.is_newer_than(around.program) {
            return Err(Fault::Newer {
                name: plugins::name_in(folder, &head, around.lang),
                needs: head.inkberry.filter(|needs| *needs > around.program),
            });
        }
        if plugins::is_built_in(&head.id) {
            return Err(Fault::BuiltIn { id: head.id });
        }
    }
    let plugin = taken.and_then(|()| {
        let hidden = format!("{}/", folder.display());
        plugins::read_by_others(folder).map_err(|text| {
            let text = text.replace(&hidden, "");
            text.replace(&format!("{}: ", folder.display()), "")
        })
    });
    let plugin = plugin.map_err(|text| Fault::Mistake {
        text,
        author: reach(source, None),
    })?;
    if !runs(&plugin.manifest) {
        return Err(Fault::NeedsScripts);
    }
    source.sha256 = disk::hash(folder).map_err(|error| disk::fault(&error))?;
    let list = &around.news.list;
    let mut entries = list.entries.iter();
    // Anybody can copy the files of the list, and bring others from the same place later.
    source.listed = entries.any(|entry| {
        let is_there = match &source.from {
            From::Link { place, .. } => place.is_same(&entry.place),
            From::File { .. } => true,
        };
        is_there && entry.sha256 == source.sha256
    });
    if let Some(why) = list.against(Some(source), &source.sha256) {
        return Err(Fault::Withdrawn(why));
    }
    let id = &plugin.manifest.id;
    let there = around.installed.get(id).and_then(Option::as_ref);
    if let Some(there) = there
        && let (From::Link { place: old, .. }, From::Link { place: new, .. }) =
            (&there.from, &source.from)
        && !old.is_same(new)
        // The list may have found another place for it.
        && !(there.listed && (source.listed || entry.is_some()))
    {
        let installed = plugins::read(&around.plugins.join(id));
        let name = installed.map_or_else(|_| id.clone(), |its| its.name(around.lang));
        return Err(Fault::Elsewhere {
            id: id.clone(),
            name,
            whence: old.to_string(),
        });
    }
    match disk::has_room(around.plugins, id, folder) {
        Ok(true) => {}
        Ok(false) => return Err(Fault::Full),
        Err(error) => return Err(disk::fault(&error)),
    }
    match entry {
        Some(entry) if entry.id != *id || entry.sha256 != source.sha256 => Err(Fault::Differs),
        _ => Ok(plugin),
    }
}

/// The page on which the author of a plugin can be reached.
fn reach(source: &Source, plugin: Option<&Plugin>) -> Option<String> {
    match &source.from {
        From::Link { place, .. } => {
            let Repo { host, path } = &place.repo;
            Some(format!("https://{}/{path}", host.name()))
        }
        From::File { .. } => plugin?.manifest.homepage.clone(),
    }
}

/// The first sample of an offer as a PNG, in the panel's size and language. Whoever asks first has it
/// drawn. `colors` are those of the panel for photos.
pub fn draw(
    offer: &Offer,
    setup: &Setup,
    colors: &[[u8; 3]],
    program: &Path,
) -> Result<Option<Bytes>, Fault> {
    let plugin = offer.plugin.as_ref().map_err(Fault::clone)?;
    let picture = offer.picture.get_or_init(|| {
        if plugin.samples.is_empty() || plugin.manifest.has_code() && !CONFINES {
            return Ok(None);
        }
        let mistake = |text| Fault::Mistake {
            text,
            author: reach(&offer.source, Some(plugin)),
        };
        let (request, photo) = of_sample(setup, plugin, colors, false).map_err(mistake)?;
        let _alone = job::alone();
        match job::run(program, &request, photo) {
            Ok((reply, pixels)) => {
                let picture = png(&reply, pixels, &request);
                Ok((!picture.is_empty()).then(|| picture.into()))
            }
            Err(JobError::NotConfined) => Err(Fault::NotShut),
            Err(error @ (JobError::Crashed | JobError::NotStarted(_))) => {
                Err(Fault::NotDrawn(error.to_string()))
            }
            Err(error) => Err(mistake(error.to_string())),
        }
    });
    picture.clone()
}
