//! For those who keep the list: `examples/catalog.rs` runs it, no board does.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use inkberry_core::app::Setup;
use inkberry_core::image::Palette;
use inkberry_core::manifest::{Category, Head};
use inkberry_core::panel::known;
use inkberry_core::rights::Rights;
use inkberry_core::settings::Settings;

use super::author::{rights, say, with};
use super::catalog::{self, File, LARGEST_PICTURE, Line, Taken, name_of};
use super::{Fault, Follow, From, List, Offer, Repo, Wanted, draw, git};
use crate::check::{self as pictures, Weight};
use crate::fetch::Fetch;
use crate::job::confine::CONFINES;
use crate::plugins::{self, Plugin, files, is_hidden, visible, written};
use crate::release::own_version;
use crate::web::auth::{hex, random};

const PICTURE: (u32, u32) = (800, 480);
/// For one question about an entry.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// Whether a commit belongs to a branch or tag of a repository, which only git itself can say: a host
/// also gives the commits of every fork.
pub trait Git {
    fn holds(&self, repo: &Repo, commit: &str) -> Result<bool, String>;
}

/// Asks the program `git`. It gives the address of a repository.
pub struct Clone(pub fn(&Repo) -> String);

impl Git for Clone {
    fn holds(&self, repo: &Repo, commit: &str) -> Result<bool, String> {
        let folder = std::env::temp_dir().join(format!("inkberry-{}", hex(&random::<8>())));
        let git = |args: &[&str]| {
            let mut git = Command::new("git");
            let git = git.args(args).env("GIT_TERMINAL_PROMPT", "0");
            let done = git.stdin(Stdio::null()).stderr(Stdio::null()).output();
            done.map_err(|error| format!("git: {error}"))
        };
        let place = folder.display().to_string();
        let from = (self.0)(repo);
        // Without the files.
        let clone = ["clone", "--quiet", "--bare", "--filter=blob:none", "--"];
        let cloned = git(&[&clone[..], &[&from, &place]].concat());
        let named = git(&["-C", &place, "for-each-ref", "--contains", commit]);
        let _ = fs::remove_dir_all(&folder); // it is in the folder for temporary files
        match cloned?.status.success() {
            true => Ok(!named?.stdout.is_empty()),
            false => Err("git cannot copy the repository".to_owned()),
        }
    }
}

fn open(catalog: &Path) -> Result<File, String> {
    let path = catalog.join("plugins.json");
    let explain = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let json = fs::read(&path).map_err(|error| explain(&error))?;
    serde_json::from_slice(&json).map_err(|error| explain(&error))
}

fn text(file: &File) -> String {
    let json = serde_json::to_string_pretty(file);
    json.expect("an entry becomes JSON") + "\n"
}

/// Writes the entry of a plugin and its picture, and leaves the files that it took in `taken`. Gives
/// the lines to print. `program` draws, here and below.
pub fn add(
    program: &Path,
    link: &str,
    catalog: &Path,
    taken: &Path,
    fetch: &dyn Fetch,
) -> Result<Vec<String>, String> {
    let mut file = open(catalog)?;
    let list = List {
        withdrawn: taken_back(&file),
        ..List::default()
    };
    let link = Wanted::Link(link.to_owned());
    let done = with(link, list, fetch, |staged| match &staged.offers[..] {
        [offer] => add_one(program, offer, &mut file, catalog, taken, fetch),
        offers => {
            let places = offers.iter();
            let places = places.map(|offer| visible(&offer.source.from.to_string()));
            let places = places.collect::<Vec<_>>().join("\n- ");
            Err(format!("give the link of one of these:\n- {places}"))
        }
    });
    done.map_err(|fault| say(&fault))?
}

fn taken_back(file: &File) -> Vec<super::Withdrawn> {
    file.withdrawn
        .iter()
        .filter_map(catalog::withdrawn)
        .collect()
}

fn add_one(
    program: &Path,
    offer: &Offer,
    file: &mut File,
    catalog: &Path,
    taken: &Path,
    fetch: &dyn Fetch,
) -> Result<Vec<String>, String> {
    let plugin = offer.plugin.as_ref().map_err(say)?;
    let id = &plugin.manifest.id;
    let From::Link { place, commit } = &offer.source.from else {
        unreachable!("it comes from a link");
    };
    let link = place.link().ok_or(
        "the list needs the link of the folder, of a branch without a `/` in its name, or of a release",
    )?;
    let number = file.plugins.iter().position(|line| line.id == *id);
    let old = number.map(|number| file.plugins[number].clone());
    if let Some(old) = &old {
        let is_same = catalog::place(&old.link).is_some_and(|its| its.is_same(place));
        if !is_same {
            return Err(format!(
                "`{id}` is in the list already, from {}. If it has moved, change that link first",
                old.link
            ));
        }
        if plugin.manifest.version.is_none_or(|new| new <= old.version) {
            return Err(format!("the list has version {} already", old.version));
        }
    }
    let lacks = lacks(program, plugin, &offer.folder);
    if !lacks.is_empty() {
        return Err(format!("it is not ready:\n- {}", lacks.join("\n- ")));
    }
    let picture = picture(program, offer)?;
    let name = name_of(id, &picture);
    let line = line(plugin, link, commit, &offer.source.sha256, name).ok_or("it is not ready")?;

    let failed = |error: io::Error| error.to_string();
    let taken = taken.join(id);
    unless_missing(fs::remove_dir_all(&taken)).map_err(failed)?;
    let now = taken.join("now");
    copy(&offer.folder, &now).map_err(failed)?;
    let may = rights(&Rights::of(&plugin.manifest));
    let mut lines = vec![visible(&format!("{id} {} from {place}", line.version))];
    let mut compare = None;
    match &old {
        None => lines.extend(may),
        Some(old) => {
            let before = taken.join("before");
            let had = pinned(old, Vec::new(), fetch, |offer, plugin| {
                copy(&offer.folder, &before)?;
                Ok::<_, io::Error>(rights(&Rights::of(&plugin.manifest)))
            });
            match had {
                Ok(had) => {
                    let had = had.map_err(failed)?;
                    let is_new = |line: &String| if had.contains(line) { "" } else { "new: " };
                    lines.extend(may.iter().map(|line| format!("{}{line}", is_new(line))));
                    compare = Some(format!("diff -ru {} {}", before.display(), now.display()));
                }
                Err(fault) => {
                    lines.extend(may);
                    let version = old.version;
                    lines.push(format!(
                        "version {version} is not to be had: {}",
                        say(&fault)
                    ));
                }
            }
        }
    }
    lines.extend(hidden(&now).map_err(failed)?);

    let pictures = catalog.join("pictures");
    let to = pictures.join(&line.picture);
    fs::create_dir_all(&pictures).map_err(failed)?;
    fs::write(&to, picture).map_err(failed)?;
    if let Some(old) = old.filter(|old| old.picture != line.picture) {
        unless_missing(fs::remove_file(pictures.join(old.picture))).map_err(failed)?;
    }
    match number {
        Some(number) => file.plugins[number] = line,
        None => file.plugins.push(line),
    }
    file.plugins.sort_by(|a, b| a.id.cmp(&b.id));
    fs::write(catalog.join("plugins.json"), text(file)).map_err(failed)?;

    lines.push(format!("its files: {}", now.display()));
    lines.extend(compare);
    lines.push(format!("its picture: {}", to.display()));
    lines.push("Read these files line by line, never the web page: it can show others.".to_owned());
    Ok(lines)
}

/// What keeps a plugin out of the list.
fn lacks(program: &Path, plugin: &Plugin, folder: &Path) -> Vec<String> {
    if plugin.script.is_some() && !CONFINES {
        return vec!["nothing shuts its script in on this computer: use tools/catalog".to_owned()];
    }
    let verdict = pictures::check(program, plugin, true).with_lacks(plugin, folder);
    let problems = verdict.problems.into_iter().map(|its| match its.picture {
        Some(picture) => format!("{picture}: {}", its.text),
        None => its.text,
    });
    let lacks = verdict.lacks.into_iter().flatten();
    let lacks = lacks.filter(|lack| lack.weight != Weight::Hint);
    let all = problems.chain(lacks.map(|lack| lack.text));
    all.map(|text| visible(&text)).collect()
}

/// The first sample in English on a panel with colours.
fn picture(program: &Path, offer: &Offer) -> Result<Vec<u8>, String> {
    let mut panels = known().into_iter();
    let panel =
        panels.find(|its| its.palette == Palette::Spectra6 && (its.width, its.height) == PICTURE);
    let panel = panel.expect("there is such a panel");
    let settings = Settings::default();
    let setup = Setup {
        panel: panel.panel(settings.rotation),
        plugins: BTreeMap::new(),
        settings,
    };
    let picture = draw(offer, &setup, panel.colors(), program).map_err(|fault| say(&fault))?;
    let picture = picture.ok_or("its first sample shows nothing")?;
    match picture.len() as u64 <= LARGEST_PICTURE {
        true => Ok(picture.to_vec()),
        false => Err(format!(
            "the picture of its first sample has {} KB, and {} are the most",
            picture.len() >> 10,
            LARGEST_PICTURE >> 10
        )),
    }
}

/// None: it lacks something.
fn line(
    plugin: &Plugin,
    link: String,
    commit: &str,
    sha256: &str,
    picture: String,
) -> Option<Line> {
    let manifest = &plugin.manifest;
    let in_all = |text: &String| {
        let langs = plugin.texts.iter().map(|(lang, _)| &**lang).chain(["en"]);
        let own = langs.filter_map(|lang| {
            let texts = plugin.texts.iter().filter(|(its, _)| its == lang);
            let texts: Vec<_> = texts.cloned().collect();
            Some((lang.to_owned(), written(&texts, text, lang)?))
        });
        own.collect::<BTreeMap<_, _>>()
    };
    let rights = Rights::of(manifest);
    let whom = rights.sites.into_iter().chain(rights.home);
    Some(Line {
        id: manifest.id.clone(),
        link,
        commit: commit.to_owned(),
        sha256: sha256.to_owned(),
        version: manifest.version?,
        inkberry: manifest.inkberry,
        author: manifest.author.clone()?,
        licence: manifest.licence.clone()?,
        category: manifest.category?.word().to_owned(),
        name: in_all(&manifest.name),
        about: in_all(manifest.about.as_ref()?),
        sites: whom.map(|asks| asks.whom).collect(),
        script: plugin.script.is_some(),
        picture,
    })
}

/// Does something with exactly the files of an entry.
fn pinned<T>(
    line: &Line,
    withdrawn: Vec<super::Withdrawn>,
    fetch: &dyn Fetch,
    go: impl FnOnce(&Offer, &Plugin) -> T,
) -> Result<T, Fault> {
    let list = List {
        entries: catalog::entry(line.clone()).into_iter().collect(),
        withdrawn,
        ..List::default()
    };
    let done = with(Wanted::Listed(line.id.clone()), list, fetch, |staged| {
        let offer = staged.offers.first().ok_or(Fault::Differs)?;
        let plugin = offer.plugin.as_ref().map_err(Fault::clone)?;
        Ok(go(offer, plugin))
    });
    done?
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    for path in files(from).map_err(io::Error::other)?.into_keys() {
        let to = to.join(&path);
        fs::create_dir_all(to.parent().expect("it is in `to`"))?;
        fs::copy(from.join(path), to)?;
    }
    Ok(())
}

fn unless_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// The letters in the files that nobody sees, or that turn the order of others around.
fn hidden(folder: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for path in files(folder).map_err(io::Error::other)?.into_keys() {
        let Ok(text) = String::from_utf8(fs::read(folder.join(&path))?) else {
            continue; // a picture
        };
        for (number, line) in text.split('\n').enumerate() {
            for letter in line
                .trim_end_matches('\r')
                .chars()
                .filter(|&letter| is_hidden(letter))
            {
                let (number, code) = (number + 1, u32::from(letter));
                found.push(format!("{path}, line {number}: nobody sees U+{code:04X}"));
            }
        }
    }
    Ok(found)
}

/// What is wrong with the list. With the list `before`, only changed entries are fetched.
pub fn check(
    program: &Path,
    catalog: &Path,
    before: Option<&Path>,
    fetch: &dyn Fetch,
    git: &dyn Git,
) -> Vec<String> {
    let mut wrong = form(catalog);
    let Ok(file) = open(catalog) else {
        return wrong; // `form` says why
    };
    // If the list before cannot be read, every entry counts as changed.
    let before = before.and_then(|path| fs::read(path).ok());
    let before = before.and_then(|json| serde_json::from_slice::<File>(&json).ok());
    let before = before.map(|file| file.plugins).unwrap_or_default();
    for line in &file.plugins {
        let old = before.iter().find(|old| old.id == line.id);
        if old == Some(line) {
            continue;
        }
        let mut say_of = |text: &str| wrong.push(format!("{}: {text}", line.id));
        if let Some(old) = old.filter(|old| old.sha256 != line.sha256)
            && line.version <= old.version
        {
            say_of(&format!("the version is not higher than {}", old.version));
        }
        let Some(entry) = catalog::entry(line.clone()) else {
            continue; // `form` says so
        };
        let done = pinned(line, taken_back(&file), fetch, |offer, plugin| {
            let mut found = differences(line, plugin);
            found.extend(lacks(program, plugin, &offer.folder));
            found
        });
        match done {
            Ok(found) => found.iter().for_each(|text| say_of(text)),
            Err(fault) => say_of(&say(&fault)),
        }
        match git.holds(&entry.place.repo, &entry.commit) {
            Ok(true) => {}
            Ok(false) => say_of("no branch and no tag of this repository has the commit"),
            Err(error) => say_of(&error),
        }
    }
    wrong
}

/// The keys of an entry that are not as in the plugin.
fn differences(line: &Line, plugin: &Plugin) -> Vec<String> {
    let own = self::line(
        plugin,
        line.link.clone(),
        &line.commit,
        &line.sha256,
        line.picture.clone(),
    );
    let Some(own) = own else {
        return Vec::new(); // what it lacks is said
    };
    let [theirs, own] = [line, &own].map(|line| {
        let line = serde_json::to_value(line).expect("an entry becomes JSON");
        line.as_object().cloned().unwrap_or_default()
    });
    let keys = own
        .keys()
        .chain(theirs.keys().filter(|key| !own.contains_key(*key)));
    let different = keys.filter(|key| own.get(*key) != theirs.get(*key));
    different
        .map(|key| format!("`{key}` is not as in the plugin"))
        .collect()
}

/// What is wrong with the files of the list, without asking anybody.
pub fn form(catalog: &Path) -> Vec<String> {
    let file = match open(catalog) {
        Ok(file) => file,
        Err(error) => return vec![error],
    };
    let json = fs::read_to_string(catalog.join("plugins.json")).unwrap_or_default();
    let list = match catalog::read(json.as_bytes(), own_version(), "en") {
        Ok(list) => list,
        Err(error) => return vec![error],
    };
    let mut wrong = Vec::new();
    if file.format != catalog::FORMAT {
        wrong.push(format!("`format` is not {}", catalog::FORMAT));
    }
    if json != text(&file) {
        wrong.push(
            "plugins.json has a key, an order or spaces that the tool does not write".to_owned(),
        );
    }
    for pair in file.plugins.windows(2) {
        if pair[0].id >= pair[1].id {
            wrong.push(format!(
                "{}: it is there twice, or not in its place",
                pair[1].id
            ));
        }
    }
    for line in &file.plugins {
        let mut say_of = |text: &str| wrong.push(format!("{}: {text}", line.id));
        if plugins::is_built_in(&line.id) {
            say_of("this is the name of a built-in plugin");
        }
        if Category::of(&line.category).is_none() {
            say_of("there is no such category");
        }
        let Some(entry) = list.entries.iter().find(|entry| entry.id == line.id) else {
            say_of("no board can read it");
            continue;
        };
        let is_taken = list.withdrawn.iter().any(|its| {
            let is_there = its
                .place
                .as_ref()
                .is_some_and(|its| its.is_same(&entry.place));
            is_there || its.sha256.as_ref() == Some(&entry.sha256)
        });
        if is_taken {
            say_of("it is in `withdrawn` as well");
        }
        match fs::read(catalog.join("pictures").join(&entry.picture)) {
            Ok(picture) if name_of(&line.id, &picture) != line.picture => {
                say_of("the name of the picture has the letters of another one");
            }
            Ok(picture) if !is_picture(&picture) => {
                say_of("the picture is no PNG of 800x480, or it is larger than 100 KB");
            }
            Ok(_) => {}
            Err(error) => say_of(&format!("the picture: {error}")),
        }
    }
    for picture in fs::read_dir(catalog.join("pictures"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = picture.file_name().to_string_lossy().into_owned();
        if name != ".gitkeep" && file.plugins.iter().all(|line| line.picture != name) {
            wrong.push(format!("pictures/{name}: no entry has it"));
        }
    }
    let unread = file.withdrawn.iter().filter(|its| !is_whole(its));
    wrong.extend(unread.map(|its| {
        let its = serde_json::to_string(its).expect("an entry becomes JSON");
        format!(
            "`withdrawn`: a link or a hash cannot be read, or the reason is no word of ours: {its}"
        )
    }));
    wrong
}

fn is_whole(taken: &Taken) -> bool {
    let Some(read) = catalog::withdrawn(taken) else {
        return false;
    };
    read.place.is_some() == taken.link.is_some()
        && read.sha256.is_some() == taken.sha256.is_some()
        && read.why != super::Why::Other
}

fn is_picture(picture: &[u8]) -> bool {
    let size = [PICTURE.0, PICTURE.1].map(u32::to_be_bytes).concat();
    picture.len() as u64 <= LARGEST_PICTURE
        && picture.starts_with(b"\x89PNG\r\n\x1a\n")
        && picture.get(16..24) == Some(&size[..])
}

/// The entries whose place has a higher version, each with its command.
pub fn newer(catalog: &Path, fetch: &dyn Fetch) -> Result<Vec<String>, String> {
    let file = open(catalog)?;
    let mut lines = Vec::new();
    for line in &file.plugins {
        let Some(place) = catalog::place(&line.link) else {
            continue; // `check` says so
        };
        if matches!(place.follow, Follow::Tag(_)) {
            continue; // it stays where it is
        }
        let end = Instant::now() + TIME_LIMIT;
        let manifest =
            git::commit(&place, fetch, end).and_then(|commit| match commit == line.commit {
                true => Ok(None),
                false => git::file(&place, &commit, "plugin.toml", fetch, end).map(Some),
            });
        match manifest {
            Ok(None) => {}
            Ok(Some(manifest)) => {
                let head = Head::read(&String::from_utf8_lossy(&manifest)).ok();
                let version = head.and_then(|head| head.version);
                if let Some(version) = version.filter(|version| *version > line.version) {
                    let (id, old, link) = (&line.id, line.version, &line.link);
                    lines.push(format!(
                        "{id} {version}, was {old}: tools/catalog add {link}"
                    ));
                }
            }
            Err(fault) => lines.push(format!("{}: {}", line.id, say(&fault))),
        }
    }
    Ok(lines)
}
