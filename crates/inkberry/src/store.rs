//! The folder with settings, states and copied plugins, which survives a loss of power.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use inkberry_core::Map;
use inkberry_core::settings::Document;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::release::Asked;
use crate::themes;
use crate::web::auth::Phone;

/// Files have `.old` at the end of the last good copy, `.bad` of a damaged one, and `.new` while
/// they are written.
pub struct Store {
    folder: PathBuf,
}

/// `told.json`: the address that the panel has shown last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub address: String,
    /// Another one each time that the board is switched on.
    pub boot: String,
}

type States = BTreeMap<String, Map>;

impl Store {
    /// Makes the folder, for its owner only, if there is none.
    pub fn open(folder: &Path) -> Result<Store, String> {
        let made = DirBuilder::new().recursive(true).mode(0o700).create(folder);
        made.map_err(|error| explain(folder, &error))?;
        Ok(Store {
            folder: folder.to_owned(),
        })
    }

    /// The second part says what is wrong with the files, unknown keys too. Without any file they
    /// are empty.
    pub fn settings(&self) -> Result<(Document, Vec<String>), String> {
        let path = self.settings_path();
        if is_new(&path) {
            return Ok(Default::default());
        }
        let (document, problem) = read_or_copy(&path, parse_settings)?;
        let used = match problem {
            None => path,
            Some(_) => beside(&path, ".old"),
        };
        let unknown = document.unknown().iter();
        let unknown = unknown.map(|key| format!("{}, {key}", used.display()));
        let problems = problem.into_iter().chain(unknown).collect();
        Ok((document, problems))
    }

    /// Not if `settings` gives a copy or nothing instead.
    pub fn has_good_settings(&self) -> bool {
        read(&self.settings_path(), parse_settings).is_ok()
    }

    pub fn save_settings(&self, document: &Document) -> Result<(), String> {
        write(&self.settings_path(), &document.text()?, parse_settings)
    }

    /// The states of the screens by their ids, and what is wrong with the files.
    pub fn states(&self) -> (States, Vec<String>) {
        let path = self.states_path();
        match read_or_copy(&path, parse_json) {
            Ok((states, problem)) => (states, problem.into_iter().collect()),
            Err(_) if is_new(&path) => Default::default(),
            Err(problem) => (States::new(), vec![problem]),
        }
    }

    pub fn save_states(&self, states: &States) -> Result<(), String> {
        let text = serde_json::to_string(states).expect("states are JSON already");
        write(&self.states_path(), &text, parse_json::<States>)
    }

    /// The phones that are signed in, and what is wrong with the file.
    pub fn phones(&self) -> (Vec<Phone>, Vec<String>) {
        let path = self.phones_path();
        if !path.exists() {
            return Default::default();
        }
        match read(&path, parse_json) {
            Ok(phones) => (phones, Vec::new()),
            Err(problem) => (Vec::new(), vec![problem]),
        }
    }

    /// Keeps no copy, in which a phone that was signed out could come back.
    pub fn save_phones(&self, phones: &[Phone]) -> Result<(), String> {
        let path = self.phones_path();
        let text = serde_json::to_string(phones).expect("phones have only text as keys");
        replace(&path, text.as_bytes(), None).map_err(|error| explain(&path, &error))
    }

    /// When GitHub was asked for the newest version. None: never, or the file cannot be read.
    pub fn asked(&self) -> Option<Asked> {
        read(&self.asked_path(), parse_json).ok()
    }

    /// Keeps no copy: without the file we just ask again.
    pub fn save_asked(&self, asked: &Asked) -> Result<(), String> {
        let path = self.asked_path();
        let text = serde_json::to_string(asked).expect("a time and a version become JSON");
        replace(&path, text.as_bytes(), None).map_err(|error| explain(&path, &error))
    }

    /// None: never, or the file cannot be read.
    pub fn told(&self) -> Option<Told> {
        read(&self.told_path(), parse_json).ok()
    }

    /// Keeps no copy: without the file the address is shown once more.
    pub fn save_told(&self, told: &Told) -> Result<(), String> {
        let path = self.told_path();
        let text = serde_json::to_string(told).expect("two texts become JSON");
        replace(&path, text.as_bytes(), None).map_err(|error| explain(&path, &error))
    }

    /// The id of the panel that was there last. None: none yet, or the file cannot be read.
    pub fn panel(&self) -> Option<String> {
        read(&self.panel_path(), parse_json).ok()
    }

    /// Keeps no copy: the next good start writes it again.
    pub fn save_panel(&self, id: &str) -> Result<(), String> {
        let path = self.panel_path();
        let text = serde_json::to_string(id).expect("a text becomes JSON");
        replace(&path, text.as_bytes(), None).map_err(|error| explain(&path, &error))
    }

    fn settings_path(&self) -> PathBuf {
        self.folder.join("settings.toml")
    }

    fn states_path(&self) -> PathBuf {
        self.folder.join("states.json")
    }

    fn phones_path(&self) -> PathBuf {
        self.folder.join("phones.json")
    }

    fn asked_path(&self) -> PathBuf {
        self.folder.join("newest.json")
    }

    fn told_path(&self) -> PathBuf {
        self.folder.join("told.json")
    }

    fn panel_path(&self) -> PathBuf {
        self.folder.join("panel.json")
    }
}

/// Whether there is neither the file nor its copy.
fn is_new(path: &Path) -> bool {
    !path.exists() && !beside(path, ".old").exists()
}

/// A file without any key would be good TOML, but is what a loss of power can leave.
fn parse_settings(text: &str) -> Result<Document, String> {
    let mut lines = text.lines().map(str::trim);
    match lines.all(|line| line.is_empty() || line.starts_with('#')) {
        true => Err("there are no settings".to_owned()),
        false => Document::parse(text, &themes::names()),
    }
}

/// Does not pass on the message of JSON, which can quote what the user wrote.
fn parse_json<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|error| format!("line {}: cannot be read", error.line()))
}

/// The file, or its last good copy and why the file itself is not used.
fn read_or_copy<T>(
    path: &Path,
    parse: fn(&str) -> Result<T, String>,
) -> Result<(T, Option<String>), String> {
    let problem = match read(path, parse) {
        Ok(content) => return Ok((content, None)),
        Err(problem) => problem,
    };
    match read(&beside(path, ".old"), parse) {
        Ok(copy) => Ok((copy, Some(format!("{problem}. The last good copy is used")))),
        Err(_) => Err(problem),
    }
}

fn read<T>(path: &Path, parse: fn(&str) -> Result<T, String>) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|error| explain(path, &error))?;
    parse(&text).map_err(|problem| format!("{}, {problem}", path.display()))
}

/// Whenever the power goes, the old or the new content can be read afterwards. A damaged file is
/// put aside, not thrown away: it may be the user's own work with one slip in it.
fn write<T>(path: &Path, text: &str, parse: fn(&str) -> Result<T, String>) -> Result<(), String> {
    parse(text)?; // what cannot be read again must not take the place of what can
    let aside = match read(path, parse) {
        Ok(_) => ".old",
        Err(_) => ".bad",
    };
    replace(path, text.as_bytes(), Some(&beside(path, aside)))
        .map_err(|error| explain(path, &error))
}

/// `aside`: where the old file goes.
pub(crate) fn replace(path: &Path, content: &[u8], aside: Option<&Path>) -> io::Result<()> {
    let new = beside(path, ".new");
    unless_missing(fs::remove_file(&new))?; // with its rights, which may be others
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    file.write_all(content)?;
    file.sync_all()?;
    if let Some(aside) = aside {
        unless_missing(fs::rename(path, aside))?;
    }
    fs::rename(new, path)?;
    let folder = path.parent().expect("the file is in the store's folder");
    File::open(folder)?.sync_all()
}

fn unless_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut path = path.to_owned().into_os_string();
    path.push(ending);
    path.into()
}

fn explain(path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", path.display())
}
