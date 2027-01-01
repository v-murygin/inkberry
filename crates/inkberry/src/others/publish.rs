//! `inkberry catalog`: for the repository of the plugins, which has a folder for each of them and makes
//! the list from these folders. No board runs it.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use inkberry_core::image::Palette;
use inkberry_core::manifest::Manifest;
use inkberry_core::rights::{Key, Rights};
use serde::de::DeserializeOwned;

use super::author::{rights, say, with};
use super::catalog::{self, File, LARGEST_PICTURE, Line, Taken, name_of};
use super::link::is_commit;
use super::{Fault, From, List, Offer, Wanted, disk, git};
use crate::check::{self as pictures, Weight};
use crate::cli::draw;
use crate::fetch::Fetch;
use crate::job::confine::CONFINES;
use crate::plugins::{
    self, LINK, Plugin, files, is_hidden, read_sample, sample_request, subfolders, visible, written,
};
use crate::release::own_version;
use crate::themes;

const PICTURE: (u32, u32) = (800, 480);
const PICTURE_FILE: &str = "picture.png";
/// For the files of a plugin that are not part of it.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// A plugin that the list could have, as far as its files tell without drawing it.
struct Found {
    plugin: Plugin,
    sha256: String,
    picture: Vec<u8>,
}

/// What `check` has to say: what the plugins may do, and what is wrong with them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub lines: Vec<String>,
    pub wrong: Vec<String>,
}

/// Looks at every folder below `plugins`; with the list `before` only closer at what it does not have.
/// `first`: the file with the ids of those that stand first. `program` draws, here and below.
pub fn check(
    program: &Path,
    plugins: &Path,
    before: Option<&Path>,
    first: Option<&Path>,
) -> Result<Report, String> {
    let mut report = Report::default();
    let old = before
        .map(read_json::<File>)
        .transpose()
        .unwrap_or_else(|error| {
            let line = format!("{error}\nSo everything is checked as if it were new.");
            report.lines.push(line);
            None
        });
    let old = old.map(|file| file.plugins);
    let found = all(plugins)?;
    if let Some(first) = first {
        let wrong = first_ones(first, found.iter().map(|(id, ..)| &**id)).err();
        report.wrong.extend(wrong);
    }
    for (id, folder, found) in &found {
        let line = old.iter().flatten().find(|line| line.id == *id);
        let found = match found {
            Ok(found) => found,
            Err(wrong) => {
                let wrong = wrong.iter().map(|text| format!("{id}: {text}"));
                report.wrong.extend(wrong);
                continue;
            }
        };
        let manifest = &found.plugin.manifest;
        if let Some(line) = line.filter(|line| line.sha256 == found.sha256) {
            if line.picture != name_of(id, &found.picture) {
                let name = with_version(manifest);
                let text = format!("{name}: only its picture.png is another one. Look at it");
                report.lines.push(text);
            }
            continue;
        }
        let mut wrong = lacks(program, &found.plugin, folder, true);
        if let Some(line) = line
            && manifest.version.is_none_or(|new| new <= line.version)
        {
            wrong.push(format!(
                "its files have changed, but its version is not higher than {}",
                line.version
            ));
        }
        report
            .wrong
            .extend(wrong.iter().map(|text| format!("{id}: {text}")));
        let known = match (line, &old) {
            (Some(line), _) => format!(", was {}", line.version),
            (None, Some(_)) => ", not in the list yet".to_owned(),
            (None, None) => String::new(),
        };
        report
            .lines
            .push(format!("{}{known}:", with_version(manifest)));
        let may = may(manifest, line.map(|line| (&line.may, line.key)));
        report
            .lines
            .extend(may.iter().map(|line| format!("  {line}")));
    }
    let gone = old.into_iter().flatten().filter(|line| {
        let mut ids = found.iter().map(|(id, ..)| id);
        ids.all(|id| *id != line.id)
    });
    let gone = gone.map(|line| format!("{} {} is gone", line.id, line.version));
    report.lines.extend(gone);
    Ok(report)
}

/// Makes the list in `out`, where the one from before may be, and gives the lines to print. If
/// something is wrong nothing is written. `link`: the page of `plugins` at `commit`. `first`: as for
/// `check`.
pub fn make(
    plugins: &Path,
    out: &Path,
    link: &str,
    commit: &str,
    withdrawn: Option<&Path>,
    first: Option<&Path>,
) -> Result<Vec<String>, String> {
    if !is_commit(commit) {
        return Err(format!(
            "`{}` is no whole name of a commit",
            visible(commit)
        ));
    }
    let withdrawn = withdrawn.map_or_else(|| Ok(Vec::new()), taken_back)?;
    let mut lines = Vec::new();
    let list = out.join("plugins.json");
    let old = match list.exists() {
        true => read_json::<File>(&list).unwrap_or_else(|error| {
            lines.push(format!("{error}\nSo every entry is made anew."));
            File::default()
        }),
        false => File::default(),
    };
    let (mut wrong, mut entries, mut pictures) = (Vec::new(), Vec::new(), BTreeMap::new());
    let all = all(plugins)?;
    let ids = all.iter().map(|(id, ..)| &**id);
    let first = first.map_or_else(|| Ok(Vec::new()), |first| first_ones(first, ids));
    let first = first.unwrap_or_else(|error| {
        wrong.push(error);
        Vec::new()
    });
    for (id, _, found) in all {
        let found = match found {
            Ok(found) => found,
            Err(texts) => {
                wrong.extend(texts.iter().map(|text| format!("{id}: {text}")));
                continue;
            }
        };
        let link = format!("{}/{id}", link.trim_end_matches('/'));
        let before = old.plugins.iter().find(|line| line.id == id);
        // Its files are at the old commit too, and boards that have it need not know the new one.
        let same = before.filter(|old| old.sha256 == found.sha256 && old.link == link);
        let commit = same.map_or(commit, |old| &old.commit);
        let picture = name_of(&id, &found.picture);
        let Some(line) = line(&found.plugin, link, commit, &found.sha256, picture) else {
            wrong.push(format!(
                "{id}: it is not ready, `inkberry catalog check` says why"
            ));
            continue;
        };
        let Some(entry) = catalog::entry(line.clone()) else {
            wrong.push(format!(
                "{id}: no board could read `{}`",
                visible(&line.link)
            ));
            continue;
        };
        let is_hit = withdrawn.iter().filter_map(catalog::withdrawn).any(|its| {
            let is_there = its.place.is_some_and(|its| its.is_same(&entry.place));
            is_there || its.sha256.as_ref() == Some(&entry.sha256)
        });
        if is_hit {
            wrong.push(format!("{id}: it is withdrawn as well. Delete its folder"));
        }
        match before {
            None => lines.push(format!("new: {id} {}", line.version)),
            Some(old) if same.is_none() => {
                lines.push(format!(
                    "changed: {id} {}, was {}",
                    line.version, old.version
                ));
            }
            Some(_) => {}
        }
        pictures.insert(line.picture.clone(), found.picture);
        entries.push(line);
    }
    let gone = old
        .plugins
        .iter()
        .filter(|old| entries.iter().all(|line| line.id != old.id));
    lines.extend(gone.map(|old| format!("gone: {}", old.id)));
    let file = File {
        format: catalog::FORMAT,
        first,
        plugins: entries,
        withdrawn,
    };
    let json = text(&file);
    if let Err(error) = catalog::read(json.as_bytes(), own_version(), "en") {
        wrong.push(error);
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }

    let failed = |error: io::Error| format!("{}: {error}", out.display());
    let folder = out.join("pictures");
    fs::create_dir_all(&folder).map_err(failed)?;
    for (name, picture) in &pictures {
        fs::write(folder.join(name), picture).map_err(failed)?;
    }
    fs::write(&list, json).map_err(failed)?;
    for picture in fs::read_dir(&folder).map_err(failed)? {
        let picture = picture.map_err(failed)?;
        if !pictures.contains_key(&*picture.file_name().to_string_lossy()) {
            fs::remove_file(picture.path()).map_err(failed)?;
        }
    }
    lines.push(format!(
        "{} plugins in {}",
        file.plugins.len(),
        list.display()
    ));
    Ok(lines)
}

/// Copies the plugin behind a link into `plugins`, and gives the lines to print. If something is wrong
/// nothing is written.
pub fn take(
    program: &Path,
    link: &str,
    plugins: &Path,
    fetch: &dyn Fetch,
) -> Result<Vec<String>, String> {
    let link = Wanted::Link(link.to_owned());
    let done = with(link, List::default(), fetch, |staged| {
        match &staged.offers[..] {
            [offer] => take_one(program, offer, plugins, fetch),
            offers => {
                let places = offers.iter();
                let places = places.map(|offer| visible(&offer.source.from.to_string()));
                let places = places.collect::<Vec<_>>().join("\n- ");
                Err(format!("give the link of one of these:\n- {places}"))
            }
        }
    });
    done.map_err(|fault| say(&fault))?
}

fn take_one(
    program: &Path,
    offer: &Offer,
    plugins: &Path,
    fetch: &dyn Fetch,
) -> Result<Vec<String>, String> {
    let plugin = offer.plugin.as_ref().map_err(say)?;
    let manifest = &plugin.manifest;
    let From::Link { place, commit } = &offer.source.from else {
        unreachable!("it comes from a link");
    };
    // The script of a stranger, which this computer may not run.
    let is_left_out = manifest.has_code() && !CONFINES;
    let mut wrong = lacks(program, plugin, &offer.folder, !is_left_out);
    wrong.extend(hidden(&offer.folder).map_err(|error| error.to_string())?);
    let to = plugins.join(&manifest.id);
    let before = match to.exists() {
        true => Some(plugins::read_by_others(&to)?),
        false => None,
    };
    let old = before.as_ref().map(|old| &old.manifest);
    if let Some(version) = old.and_then(|old| old.version)
        && manifest.version.is_none_or(|new| new <= version)
    {
        wrong.push(format!("{} has version {version} already", to.display()));
    }
    if !wrong.is_empty() {
        return Err(format!("it is not ready:\n- {}", wrong.join("\n- ")));
    }
    let end = Instant::now() + TIME_LIMIT;
    let beside = |name| match git::file(place, commit, name, fetch, end) {
        Ok(content) => Ok(Some(content)),
        Err(Fault::NoPage { .. }) => Ok(None),
        Err(fault) => Err(say(&fault)),
    };
    let (words, picture) = (beside("README.md")?, beside(PICTURE_FILE)?);

    let failed = |error: io::Error| format!("{}: {error}", to.display());
    unless_missing(fs::remove_dir_all(&to)).map_err(failed)?;
    copy(&offer.folder, &to).map_err(failed)?;
    let mut lines = vec![visible(&format!(
        "{} from {place} at {commit}",
        with_version(manifest)
    ))];
    if let Some(old) = old {
        lines.push(format!(
            "It takes the place of {}. Is it from the same author?",
            with_version(old)
        ));
    }
    let known = old.map(|old| (Rights::of(old), Key::of(old)));
    lines.extend(may(manifest, known.as_ref().map(|(may, key)| (may, *key))));
    if is_left_out {
        let text = "its pictures were not checked: nothing shuts its script in on this computer";
        lines.push(text.to_owned());
    }
    match words {
        Some(words) => fs::write(to.join("README.md"), words).map_err(failed)?,
        None => lines.push("it has no README.md".to_owned()),
    }
    match picture.filter(|picture| is_picture(picture)) {
        Some(picture) => fs::write(to.join(PICTURE_FILE), picture).map_err(failed)?,
        None => lines.push(format!(
            "it has no good picture.png. This draws one: inkberry catalog picture {}",
            to.display()
        )),
    }
    lines.push(format!(
        "Its files are in {}. Read them line by line.",
        to.display()
    ));
    Ok(lines)
}

/// Draws the first sample of the plugin in this folder as its `picture.png`.
pub fn picture(program: &Path, folder: &Path) -> Result<String, String> {
    let plugin = plugins::read(folder)?;
    let (name, json) = plugin.samples.first().ok_or("no samples/*.json to draw")?;
    let sample = read_sample(name, json)?;
    let looks = plugin.looks();
    let usual = themes::find(None).name;
    let look = if looks.contains(&usual) {
        usual
    } else {
        looks[0]
    };
    let request = sample_request(&plugin, &sample, look, "en", PICTURE, Palette::Spectra6);
    let (picture, problems) = draw(program, &plugin, &request)?;
    let picture = picture.ok_or_else(|| format!("its sample `{name}` shows nothing"))?;
    if !is_picture(&picture) {
        let (has, most) = (picture.len() >> 10, LARGEST_PICTURE >> 10);
        return Err(format!("the picture has {has} KB, and {most} are the most"));
    }
    let path = folder.join(PICTURE_FILE);
    fs::write(&path, picture).map_err(|error| format!("{}: {error}", path.display()))?;
    let problems = problems
        .iter()
        .map(|problem| format!("\n{}", visible(problem)));
    Ok(format!(
        "{}{}",
        path.display(),
        problems.collect::<String>()
    ))
}

/// The plugins below this folder, by the names of their folders, or what is wrong with each.
#[expect(clippy::type_complexity, reason = "two loops take it apart at once")]
fn all(plugins: &Path) -> Result<Vec<(String, PathBuf, Result<Found, Vec<String>>)>, String> {
    let folders = subfolders(plugins).map_err(|error| format!("{}: {error}", plugins.display()))?;
    if folders.is_empty() {
        return Err(format!("{}: there is no plugin", plugins.display()));
    }
    let named = folders.into_iter().map(|folder| {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        (visible(&name), folder.clone(), look(&folder, &name))
    });
    Ok(named.collect())
}

fn look(folder: &Path, name: &str) -> Result<Found, Vec<String>> {
    let here = format!("{}/", folder.display());
    let explain = |text: String| vec![visible(&text.replace(&here, ""))];
    if folder.is_symlink() {
        // An archive has none, so no board would find the plugin.
        return Err(explain(LINK.to_owned()));
    }
    let plugin = plugins::read_by_others(folder).map_err(explain)?;
    let sha256 = disk::hash(folder).map_err(|error| explain(error.to_string()))?;
    let Manifest { id, inkberry, .. } = &*plugin.manifest;
    let mut wrong = Vec::new();
    if id != name {
        wrong.push(format!(
            "its `id` is `{id}`, and the folder has to be called like that"
        ));
    }
    if plugins::is_built_in(id) {
        wrong.push("this is the name of a built-in plugin".to_owned());
    }
    if let Some(needs) = inkberry.filter(|needs| *needs > own_version()) {
        wrong.push(format!(
            "it needs Inkberry {needs}, and this is {}",
            own_version()
        ));
    }
    match hidden(folder) {
        Ok(hidden) => wrong.extend(hidden),
        Err(error) => wrong.push(error.to_string()),
    }
    let picture = match plugins::read_bytes(&folder.join(PICTURE_FILE), LARGEST_PICTURE) {
        Ok(picture) if is_picture(&picture) => picture,
        _ => {
            let text = "no picture.png of 800x480 with at most 100 KB: `inkberry catalog picture` draws it";
            wrong.push(text.to_owned());
            Vec::new()
        }
    };
    match wrong.is_empty() {
        true => Ok(Found {
            plugin,
            sha256,
            picture,
        }),
        false => Err(wrong),
    }
}

/// What keeps a plugin out of the list.
fn lacks(program: &Path, plugin: &Plugin, folder: &Path, draws: bool) -> Vec<String> {
    let verdict = pictures::check(program, plugin, draws).with_lacks(plugin, folder);
    let problems = verdict.problems.into_iter().map(|its| match its.picture {
        Some(picture) => format!("{picture}: {}", its.text),
        None => its.text,
    });
    let lacks = verdict.lacks.into_iter().flatten();
    let lacks = lacks.filter(|lack| lack.weight != Weight::Hint);
    let all = problems.chain(lacks.map(|lack| lack.text));
    all.map(|text| visible(&text)).collect()
}

/// One line for each thing that it may do. `before`: what it could do until now.
fn may(manifest: &Manifest, before: Option<(&Rights, Option<Key>)>) -> Vec<String> {
    let all = Rights::of(manifest);
    let more = before.map(|(before, _)| all.beyond(before));
    let more = more.map(|more| match more.is_none() {
        true => Vec::new(),
        false => rights(&more),
    });
    let is_new = |line: &String| more.as_ref().is_some_and(|more| more.contains(line));
    let mut lines: Vec<_> = rights(&all)
        .into_iter()
        .map(|line| (is_new(&line), line))
        .collect();
    let key = Key::of(manifest);
    let words = key.map(|key| match key {
        Key::Needed => "needs a key or a password",
        Key::Optional => "can use a key or a password",
    });
    let is_new = before.is_some_and(|(_, old)| old != key);
    lines.extend(words.map(|words| (is_new, words.to_owned())));
    let lines = lines.into_iter().map(|(is_new, line)| match is_new {
        true => format!("new: {line}"),
        false => line,
    });
    lines.map(|line| visible(&line)).collect()
}

/// Like "rates 1.2.0".
fn with_version(manifest: &Manifest) -> String {
    match manifest.version {
        Some(version) => format!("{} {version}", manifest.id),
        None => manifest.id.clone(),
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let explain = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
    let json = fs::read(path).map_err(|error| explain(&error))?;
    serde_json::from_slice(&json).map_err(|error| explain(&error))
}

/// The warnings that people write into `withdrawn.json`.
fn taken_back(path: &Path) -> Result<Vec<Taken>, String> {
    let all: Vec<Taken> = read_json(path)?;
    match all.iter().find(|its| !is_whole(its)) {
        None => Ok(all),
        Some(its) => {
            let its = serde_json::to_string(its).expect("an entry becomes JSON");
            Err(format!(
                "{}: a link or a hash cannot be read, or the reason is no word of ours: {its}",
                path.display()
            ))
        }
    }
}

/// The file with the plugins that stand first. Each is one of `ids`, and there once.
fn first_ones<'a>(path: &Path, ids: impl Iterator<Item = &'a str>) -> Result<Vec<String>, String> {
    let first: Vec<String> = read_json(path)?;
    let mut ids: Vec<_> = ids.collect();
    for id in &first {
        let Some(place) = ids.iter().position(|its| its == id) else {
            let (path, id) = (path.display(), visible(id));
            return Err(format!(
                "{path}: there is no plugin `{id}`, or it is named twice"
            ));
        };
        ids.swap_remove(place);
    }
    Ok(first)
}

fn text(file: &File) -> String {
    let json = serde_json::to_string_pretty(file);
    json.expect("an entry becomes JSON") + "\n"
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
        may: Rights::of(manifest),
        key: Key::of(manifest),
        picture,
    })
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

fn is_whole(taken: &Taken) -> bool {
    let Some(read) = catalog::withdrawn(taken) else {
        return false;
    };
    read.place.is_some() == taken.link.is_some()
        && read.sha256.is_some() == taken.sha256.is_some()
        && read.why != super::Why::Other
}

/// Whether every phone can show it. It is read to its end.
fn is_picture(picture: &[u8]) -> bool {
    let is_whole = || {
        let mut reader = png::Decoder::new(io::Cursor::new(picture))
            .read_info()
            .ok()?;
        let size = reader.info().size();
        let mut pixels = vec![0; reader.output_buffer_size().filter(|_| size == PICTURE)?];
        reader.next_frame(&mut pixels).ok()?;
        reader.finish().ok()
    };
    picture.len() as u64 <= LARGEST_PICTURE && is_whole().is_some()
}
