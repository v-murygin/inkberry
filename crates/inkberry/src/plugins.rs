//! Built-in plugins, plugins in folders, and requests for pictures of their samples.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Cursor, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::Arc;

use axum::body::Bytes;
use inkberry_core::Map;
use inkberry_core::app::Notice;
use inkberry_core::data::{PhotoFacts, Place, Sample};
use inkberry_core::i18n::{Locale, Texts};
use inkberry_core::image::{Edge, Look, Palette};
use inkberry_core::job::{
    JobError, JobReply, JobRequest, Output, Part, PluginEvent, PluginText, Surface, page_lang,
};
use inkberry_core::load::PICTURE;
use inkberry_core::manifest::{Action, Credit, Head, Manifest, Origin, Ready};
use inkberry_core::panel::known;
use inkberry_core::settings::{Screen, look};
use qrcode::{Color, EcLevel, QrCode};
use serde_json::{Value, json};

use crate::job::script::runs;
use crate::job::{self, Fetched, Shown};
use crate::languages::{self, LOCALES, own_layers, texts};
use crate::photos::intake;
use crate::pictures;
use crate::problems::{Cause, Kind};
use crate::run::Door;
use crate::themes;

/// By their ids. The loop, the keeper and the pages share one copy of each.
pub type Plugins = BTreeMap<String, Arc<Plugin>>;

#[derive(Clone)]
pub struct Plugin {
    /// `Setup` has the same one.
    pub manifest: Arc<Manifest>,
    /// It comes with the program.
    pub is_ours: bool,
    pub template: String,
    /// Pairs of theme and the template that takes the place of `template` in it.
    pub layouts: Vec<(String, String)>,
    pub script: Option<String>,
    /// `summary.txt`: what Home says beside the title.
    pub summary: Option<String>,
    /// Pairs of language and JSON.
    pub texts: Vec<(String, String)>,
    /// Pairs of name and JSON.
    pub samples: Vec<(String, String)>,
    /// The photos that the samples name.
    pub pictures: Vec<Picture>,
    /// Where all of it lies, if this is only what `light` has left.
    pub folder: Option<PathBuf>,
}

/// A name and a file.
type Picture = (String, Bytes);
/// Width and height.
type Size = (u32, u32);

impl Plugin {
    /// What a job needs of it.
    pub fn text(&self, lang: &str, theme: &str) -> PluginText {
        let layout = self.layouts.iter().find(|(name, _)| name == theme);
        let (file, template) = match layout {
            Some((_, layout)) => (format!("themes/{theme}.html"), layout),
            None => ("template.html".to_owned(), &self.template),
        };
        PluginText {
            id: self.manifest.id.clone(),
            is_ours: self.is_ours,
            file,
            template: template.clone(),
            script: self.script.clone(),
            script_file: self.manifest.script.clone(),
            texts: languages::layers(&self.texts, lang),
        }
    }

    /// Without what a panel in this language does not need all the time: other languages than its own
    /// and English, and of the samples all but the names. The rest stays in `folder`.
    pub(crate) fn light(mut self, folder: &Path, lang: &str) -> Plugin {
        languages::leave_out(&mut self.texts, lang);
        for (_, json) in &mut self.samples {
            *json = String::new();
        }
        self.pictures = Vec::new();
        self.folder = Some(folder.to_owned());
        self
    }

    /// With what `light` has left out, for as long as somebody needs it.
    pub fn whole(&self) -> Result<Cow<'_, Plugin>, String> {
        match &self.folder {
            Some(folder) => read(folder).map(Cow::Owned),
            None => Ok(Cow::Borrowed(self)),
        }
    }

    /// One of `pictures`, with its size.
    pub(crate) fn picture(&self, name: &str) -> Option<(Size, Bytes)> {
        let (_, file) = self.pictures.iter().find(|(its, _)| its == name)?;
        Some((png_size(file)?, file.clone()))
    }
}

/// The most letters of a name, of a sentence and of whom the data are from. Longer ones are cut, so
/// that no plugin spoils a page.
pub const LONGEST_NAME: usize = 40;
pub const LONGEST_ABOUT: usize = 160;

impl Plugin {
    /// Its name in this language.
    pub fn name(&self, lang: &str) -> String {
        let name = written(&self.texts, &self.manifest.name, lang);
        name.map_or_else(|| self.manifest.id.clone(), |name| cut(&name, LONGEST_NAME))
    }

    /// The sentence that says what it shows.
    pub fn about(&self, lang: &str) -> Option<String> {
        let about = written(&self.texts, self.manifest.about.as_ref()?, lang)?;
        Some(cut(&about, LONGEST_ABOUT))
    }

    /// The name that is proposed for a further copy.
    pub fn another(&self, lang: &str) -> Option<String> {
        let another = written(&self.texts, self.manifest.another.as_ref()?, lang)?;
        Some(cut(&another, LONGEST_NAME))
    }

    pub fn credit(&self) -> Option<Credit> {
        let credit = self.manifest.credit.clone()?;
        Some(Credit {
            name: cut(&tidy(&credit.name)?, LONGEST_NAME),
            licence: credit
                .licence
                .and_then(|licence| Some(cut(&tidy(&licence)?, LONGEST_NAME))),
            ..credit
        })
    }

    /// Those that it is made for and that this program has; else the one in which it is drawn.
    pub fn looks(&self) -> Vec<&'static str> {
        let known = themes::names();
        let looks = self.manifest.looks.iter().flatten();
        let looks = looks.filter_map(|look| known.iter().find(|known| *known == look));
        let looks: Vec<_> = looks.copied().collect();
        match looks.is_empty() {
            true => vec![themes::find(Some(look(&Screen::default(), &self.manifest, &known))).name],
            false => looks,
        }
    }
}

/// Whether nobody sees this letter, or it turns the order of others around.
pub(crate) fn is_hidden(letter: char) -> bool {
    letter.is_control() && letter != '\t'
        || matches!(
            letter,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// For a line on a terminal: what a stranger has written cannot command it, turn anything around or
/// begin a line of its own.
pub(crate) fn visible(text: &str) -> String {
    let mut line = String::new();
    for letter in text.chars() {
        match is_hidden(letter) {
            true => line.extend(letter.escape_unicode()),
            false => line.push(letter),
        }
    }
    line
}

/// On one line, without the signs that turn the direction of all that follows. None if there is
/// nothing to see.
pub(crate) fn tidy(text: &str) -> Option<String> {
    if text
        .chars()
        .all(|letter| letter.is_whitespace() || is_hidden(letter))
    {
        return None; // inside of words some languages need such letters
    }
    let is_gap = |letter: char| {
        letter.is_whitespace()
            || letter.is_control()
            || matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let words = text.split(is_gap).filter(|word| !word.is_empty());
    Some(words.collect::<Vec<_>>().join(" "))
}

/// With the dots it is no longer than `most`.
pub(crate) fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        None => text.to_owned(),
        Some(_) => {
            let start: String = text.chars().take(most - 1).collect();
            format!("{}…", start.trim_end())
        }
    }
}

/// A text of the manifest in this language, else in English, else in any other. None if it is
/// missing in all of them.
pub(crate) fn written(texts: &[(String, String)], text: &str, lang: &str) -> Option<String> {
    Some(written_in(texts, text, lang)?.0)
}

/// The same with the language that the text has. That of one without `t:` is nobody's guess.
pub(crate) fn written_in(
    texts: &[(String, String)],
    text: &str,
    lang: &str,
) -> Option<(String, Option<String>)> {
    let Some(key) = text.strip_prefix("t:") else {
        return Some((tidy(text)?, None));
    };
    languages::layers(texts, lang)
        .into_iter()
        .find_map(|layer| {
            let texts = Texts::new(slice::from_ref(&layer)).ok()?;
            Some((tidy(&texts.get(key, &Map::new())?)?, Some(layer.0)))
        })
}

/// The sizes at which every plugin must look right.
pub const SIZES: [(u32, u32); 3] = [(800, 480), (480, 800), (1600, 1200)];
/// A size that only Home and the notices have to fit as well.
pub const SMALL: (u32, u32) = (250, 122);

pub fn built_in() -> Vec<Plugin> {
    let today = Plugin {
        manifest: own_manifest(include_str!("../../../plugins/today/plugin.toml")),
        is_ours: true,
        template: include_str!("../../../plugins/today/template.html").to_owned(),
        layouts: owned(&[
            (
                "calendar",
                include_str!("../../../plugins/today/themes/calendar.html"),
            ),
            (
                "board",
                include_str!("../../../plugins/today/themes/board.html"),
            ),
        ]),
        script: None,
        summary: Some(include_str!("../../../plugins/today/summary.txt").to_owned()),
        texts: owned(texts!("plugins/today/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[
            (
                "morning",
                include_str!("../../../plugins/today/samples/morning.json"),
            ),
            (
                "evening",
                include_str!("../../../plugins/today/samples/evening.json"),
            ),
        ]),
    };
    let weather = Plugin {
        manifest: own_manifest(include_str!("../../../plugins/weather/plugin.toml")),
        is_ours: true,
        template: include_str!("../../../plugins/weather/template.html").to_owned(),
        layouts: owned(&[
            (
                "calendar",
                include_str!("../../../plugins/weather/themes/calendar.html"),
            ),
            (
                "board",
                include_str!("../../../plugins/weather/themes/board.html"),
            ),
        ]),
        script: None,
        summary: Some(include_str!("../../../plugins/weather/summary.txt").to_owned()),
        texts: owned(texts!("plugins/weather/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[(
            "berlin",
            include_str!("../../../plugins/weather/samples/berlin.json"),
        )]),
    };
    let calendar = Plugin {
        manifest: own_manifest(include_str!("../../../plugins/calendar/plugin.toml")),
        is_ours: true,
        template: include_str!("../../../plugins/calendar/template.html").to_owned(),
        layouts: owned(&[
            (
                "calendar",
                include_str!("../../../plugins/calendar/themes/calendar.html"),
            ),
            (
                "board",
                include_str!("../../../plugins/calendar/themes/board.html"),
            ),
        ]),
        script: None,
        summary: Some(include_str!("../../../plugins/calendar/summary.txt").to_owned()),
        texts: owned(texts!("plugins/calendar/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[
            (
                "agenda",
                include_str!("../../../plugins/calendar/samples/agenda.json"),
            ),
            (
                "month",
                include_str!("../../../plugins/calendar/samples/month.json"),
            ),
        ]),
    };
    let note = Plugin {
        manifest: own_manifest(include_str!("../../../plugins/note/plugin.toml")),
        is_ours: true,
        template: include_str!("../../../plugins/note/template.html").to_owned(),
        layouts: Vec::new(),
        script: None,
        summary: Some(include_str!("../../../plugins/note/summary.txt").to_owned()),
        texts: owned(texts!("plugins/note/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[
            (
                "short",
                include_str!("../../../plugins/note/samples/short.json"),
            ),
            (
                "long",
                include_str!("../../../plugins/note/samples/long.json"),
            ),
        ]),
    };
    let tasks = Plugin {
        manifest: own_manifest(include_str!("../../../plugins/tasks/plugin.toml")),
        is_ours: true,
        template: include_str!("../../../plugins/tasks/template.html").to_owned(),
        layouts: Vec::new(),
        script: Some(include_str!("../../../plugins/tasks/main.js").to_owned()),
        summary: Some(include_str!("../../../plugins/tasks/summary.txt").to_owned()),
        texts: owned(texts!("plugins/tasks/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[
            (
                "home",
                include_str!("../../../plugins/tasks/samples/home.json"),
            ),
            (
                "empty",
                include_str!("../../../plugins/tasks/samples/empty.json"),
            ),
        ]),
    };
    let photos = Plugin {
        manifest: own_manifest(include_str!("../../../plugins/photos/plugin.toml")),
        is_ours: true,
        template: include_str!("../../../plugins/photos/template.html").to_owned(),
        layouts: Vec::new(),
        script: None,
        summary: Some(include_str!("../../../plugins/photos/summary.txt").to_owned()),
        texts: owned(texts!("plugins/photos/locales")),
        pictures: vec![
            (
                "wide.png".to_owned(),
                Bytes::from_static(include_bytes!("../../../plugins/photos/samples/wide.png")),
            ),
            (
                "upright.png".to_owned(),
                Bytes::from_static(include_bytes!(
                    "../../../plugins/photos/samples/upright.png"
                )),
            ),
        ],
        folder: None,
        samples: owned(&[
            (
                "wide",
                include_str!("../../../plugins/photos/samples/wide.json"),
            ),
            (
                "upright",
                include_str!("../../../plugins/photos/samples/upright.json"),
            ),
        ]),
    };
    vec![today, weather, calendar, note, tasks, photos]
}

fn own_manifest(text: &str) -> Arc<Manifest> {
    let manifest = Manifest::parse(text);
    Arc::new(manifest.expect("the manifest of a built-in plugin is tested"))
}

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = pairs.iter();
    pairs
        .map(|&(name, content)| (name.to_owned(), content.to_owned()))
        .collect()
}

/// Home and the notices, which are like plugins but cannot be put into the list.
pub fn own() -> Vec<Plugin> {
    let home = Plugin {
        manifest: own_manifest(include_str!("../own/home/plugin.toml")),
        is_ours: true,
        template: include_str!("../own/home/template.html").to_owned(),
        layouts: owned(&[
            ("calendar", include_str!("../own/home/themes/calendar.html")),
            ("board", include_str!("../own/home/themes/board.html")),
        ]),
        script: None,
        summary: None,
        texts: owned(texts!("crates/inkberry/own/home/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[("day", include_str!("../own/home/samples/day.json"))]),
    };
    let notice = Plugin {
        manifest: own_manifest(include_str!("../own/notice/plugin.toml")),
        is_ours: true,
        template: include_str!("../own/notice/template.html").to_owned(),
        layouts: Vec::new(),
        script: None,
        summary: None,
        texts: owned(texts!("crates/inkberry/own/notice/locales")),
        pictures: Vec::new(),
        folder: None,
        samples: owned(&[
            ("start", include_str!("../own/notice/samples/start.json")),
            ("broken", include_str!("../own/notice/samples/broken.json")),
        ]),
    };
    vec![home, notice]
}

/// Whether this is the id of Home or of the notices, which no plugin may have.
pub(crate) fn is_own(id: &str) -> bool {
    ["home", "notice"].contains(&id)
}

/// The data of Home. `first_button` is the name of the panel's first button, if it has one.
pub fn home_data(door: &Door, first_button: Option<&str>) -> Map {
    map(json!({ "door": self::door(door), "first_button": first_button }))
}

/// The data of a notice. `broken` is the title of a screen that fails, for `Notice::Broken`. As
/// long as nobody has chosen a language the panel `is_new`, and `Notice::Start` asks for the setup.
pub fn notice_data(notice: Notice, door: &Door, broken: Option<&str>, is_new: bool) -> Map {
    let key = match notice {
        Notice::Start if is_new => "setup",
        _ => notice.key(),
    };
    map(json!({ "door": self::door(door), "notice": key, "screen": broken }))
}

fn map(value: Value) -> Map {
    match value {
        Value::Object(map) => map,
        _ => unreachable!("it was written as an object"),
    }
}

/// What Home and the notices see as `data.door`: address, name with its port, the code as
/// "4839 2071", and the QR code as the `path` of an SVG with `size` modules. Without an address
/// there is only the code.
pub fn door(door: &Door) -> Value {
    let (start, end) = door.code.split_at(door.code.len() / 2);
    let code = format!("{start} {end}");
    let Some(address) = &door.address else {
        return json!({ "address": null, "name": null, "code": code, "path": null, "size": null });
    };
    let (_, port) = address.rsplit_once(':').unwrap_or_default();
    let (path, size) = qr(&format!("http://{address}/c/{}", door.code));
    json!({
        "address": address, "name": format!("{}.local:{port}", door.name), "code": code,
        "path": path, "size": size
    })
}

/// The dark modules of a QR code as a path, one stroke of 1 for each line of them, and how many
/// modules a side has.
fn qr(text: &str) -> (String, usize) {
    let code = QrCode::with_error_correction_level(text, EcLevel::M)
        .expect("an address is short enough for a QR code");
    let size = code.width();
    let mut path = String::new();
    for (y, row) in code.to_colors().chunks(size).enumerate() {
        let mut x = 0;
        for run in row.chunk_by(|a, b| a == b) {
            if run[0] == Color::Dark {
                path += &format!("M{x} {y}h{0}v1h-{0}z", run.len());
            }
            x += run.len();
        }
    }
    (path, size)
}

/// Opens the folder `name` if it holds a `plugin.toml`, otherwise the built-in plugin `name`, or
/// Home or the notices.
pub fn open(name: &str) -> Result<Plugin, String> {
    let own = own().into_iter().find(|own| own.manifest.id == name);
    match own.filter(|_| !Path::new(name).join("plugin.toml").is_file()) {
        Some(own) => Ok(own),
        None => open_beside(Path::new(""), name),
    }
}

/// Opens `folder/id` if it holds a `plugin.toml`, otherwise the built-in plugin `id`.
pub fn open_beside(folder: &Path, id: &str) -> Result<Plugin, String> {
    let folder = folder.join(id);
    if folder.join("plugin.toml").is_file() {
        return read(&folder);
    }
    let mut plugins = built_in();
    match plugins.iter().position(|plugin| plugin.manifest.id == id) {
        Some(found) => Ok(plugins.swap_remove(found)),
        None => {
            let known: Vec<_> = plugins.iter().map(|p| p.manifest.id.as_str()).collect();
            Err(format!(
                "`{}` is neither a folder with a plugin.toml nor a built-in plugin ({})",
                folder.display(),
                known.join(", ")
            ))
        }
    }
}

/// A copied plugin that cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The name of its folder.
    pub id: String,
    pub cause: Cause,
    /// As the manifest has them, as far as they can be read.
    pub name: Option<String>,
    pub about: Option<String>,
    /// Pairs of language and JSON.
    pub texts: Vec<(String, String)>,
}

impl Refused {
    fn new(folder: &Path, reason: String, lang: &str) -> Refused {
        let id = folder.file_name().unwrap_or_default();
        let manifest = read_file(&folder.join("plugin.toml"), LARGEST_MANIFEST).unwrap_or_default();
        // They stay in the memory, so not those of a folder that is too large.
        let texts = files(folder).and_then(|_| read_files(folder, "locales"));
        let mut texts = texts.unwrap_or_default();
        languages::leave_out(&mut texts, lang);
        Refused {
            id: id.to_string_lossy().into_owned(),
            cause: Cause::new(Kind::Refused, reason),
            name: glimpse(&manifest, "name"),
            about: glimpse(&manifest, "about"),
            texts,
        }
    }

    /// A good plugin with a script, in a program without them.
    fn needs_scripts(plugin: Plugin) -> Refused {
        let Manifest {
            id, name, about, ..
        } = Arc::unwrap_or_clone(plugin.manifest);
        let text = format!("{id}: has a script, and this program runs none");
        Refused {
            cause: Cause::new(Kind::NeedsScripts, text),
            id,
            name: Some(name),
            about,
            texts: plugin.texts,
        }
    }

    /// Its name in this language, or that of its folder.
    pub fn title(&self, lang: &str) -> String {
        let name = self.name.as_ref();
        let name = name.and_then(|name| written(&self.texts, name, lang));
        cut(name.as_ref().unwrap_or(&self.id), LONGEST_NAME)
    }

    /// The sentence that says what it shows.
    pub fn sentence(&self, lang: &str) -> Option<String> {
        let about = written(&self.texts, self.about.as_ref()?, lang)?;
        Some(cut(&about, LONGEST_ABOUT))
    }
}

/// A text of a manifest that has a mistake somewhere, if it stands on a line of its own before the
/// first table.
fn glimpse(manifest: &str, key: &str) -> Option<String> {
    let lines = manifest.lines().map(str::trim);
    let mut lines = lines.take_while(|line| !line.starts_with('['));
    lines.find_map(|line| {
        let (name, value) = line.split_once('=')?;
        let value = value.trim();
        if name.trim() != key {
            return None;
        }
        match value.strip_prefix('\'') {
            Some(value) => Some(value.split_once('\'')?.0.to_owned()),
            // A text of TOML on one line is one of JSON. A comment may follow.
            None => serde_json::Deserializer::from_str(value)
                .into_iter()
                .next()?
                .ok(),
        }
    })
}

/// The built-in plugins and those in `folder`, and why others were refused. A program without
/// scripts, or without those in Python, refuses every plugin that has one. Those in `folder` are `light`, for a panel in this
/// language.
pub fn all(folder: &Path, lang: &str) -> (Plugins, Vec<Refused>) {
    let built_in = built_in().into_iter();
    let mut plugins: Plugins = built_in
        .map(|plugin| (plugin.manifest.id.clone(), Arc::new(plugin)))
        .collect();
    let mut refused = Vec::new();
    let folders = subfolders(folder).unwrap_or_else(|error| {
        let reason = format!("{}: {error}", folder.display());
        refused.push(Refused::new(folder, reason, lang));
        Vec::new()
    });
    for folder in folders {
        match read_copied(&folder, &plugins) {
            Ok(plugin) => {
                let plugin = plugin.light(&folder, lang);
                plugins.insert(plugin.manifest.id.clone(), Arc::new(plugin));
            }
            Err(reason) => refused.push(Refused::new(&folder, reason, lang)),
        }
    }
    let needy = plugins.extract_if(.., |_, plugin| !runs(&plugin.manifest));
    refused.extend(needy.map(|(_, plugin)| Refused::needs_scripts(Arc::unwrap_or_clone(plugin))));
    (plugins, refused)
}

/// Sorted. There are none if `folder` does not exist. Leaves out hidden ones and what macOS puts
/// into archives.
pub(crate) fn subfolders(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if entry.path().is_dir() && !name.starts_with('.') && name != "__MACOSX" {
            folders.push(entry.path());
        }
    }
    folders.sort();
    Ok(folders)
}

/// Because the folder must have the name of the plugin, only a built-in one can be there before.
fn read_copied(folder: &Path, plugins: &Plugins) -> Result<Plugin, String> {
    let plugin = read(folder)?;
    let id = &plugin.manifest.id;
    let refuse = |reason| Err(format!("{}: {reason}", folder.display()));
    if folder.file_name() != Some(OsStr::new(id)) {
        return refuse(format!("the folder must be called `{id}` like its plugin"));
    }
    if plugins.contains_key(id) || is_own(id) {
        return refuse(format!("`{id}` is the name of a built-in plugin"));
    }
    with_name(plugin, folder)
}

/// Opens a plugin that has to have a name for people.
pub(crate) fn read_by_others(folder: &Path) -> Result<Plugin, String> {
    with_name(read(folder)?, folder)
}

fn with_name(plugin: Plugin, folder: &Path) -> Result<Plugin, String> {
    match written(&plugin.texts, &plugin.manifest.name, "en") {
        Some(_) => Ok(plugin),
        None => Err(format!(
            "{}: the plugin has no name in any language",
            folder.display()
        )),
    }
}

/// The name of a plugin of which only the head can be read, or its id.
pub(crate) fn name_in(folder: &Path, head: &Head, lang: &str) -> String {
    let texts = read_files(folder, "locales").unwrap_or_default();
    let name = head.name.as_ref();
    let name = name.and_then(|name| written(&texts, name, lang));
    cut(name.as_ref().unwrap_or(&head.id), LONGEST_NAME)
}

/// Whether a plugin with this id comes with the program.
pub(crate) fn is_built_in(id: &str) -> bool {
    is_own(id) || built_in().iter().any(|plugin| plugin.manifest.id == id)
}

/// Opens the folder of a plugin.
pub fn read(folder: &Path) -> Result<Plugin, String> {
    let path = folder.join("plugin.toml");
    let mut manifest = Manifest::parse(&read_file(&path, LARGEST_MANIFEST)?)
        .map_err(|error| format!("{}, {error}", path.display()))?;
    if let Some(name) = manifest.code_files().iter().find(|name| !is_plain(name)) {
        let key = if manifest.script.as_deref() == Some(name) {
            "script"
        } else {
            "load"
        };
        return Err(format!("{}, `{key}`: `{name}`: {PLAIN}", path.display()));
    }
    files(folder)?;
    let asks = manifest.loads().next().is_some();
    for source in &mut manifest.sources {
        if let Origin::Script(load) = &mut source.from {
            load.code = read_file(&folder.join(&load.file), LARGEST_TEXT)?.into();
        }
    }
    let script = manifest.script.as_ref();
    let samples = read_files(folder, "samples")?;
    Ok(Plugin {
        template: read_file(&folder.join("template.html"), LARGEST_TEXT)?,
        layouts: read_files(folder, "themes")?,
        script: script
            .map(|name| read_file(&folder.join(name), LARGEST_TEXT))
            .transpose()?,
        summary: read_optional(&folder.join("summary.txt"))?,
        texts: read_files(folder, "locales")?,
        pictures: read_pictures(&folder.join("samples"), &samples, asks)?,
        folder: None,
        is_ours: false,
        samples,
        manifest: Arc::new(manifest),
    })
}

/// What one plugin may have at most. What `light` leaves of each stays in the memory of the smallest
/// board, and a sample needs all of one.
pub const LARGEST_TEXT: u64 = 256 << 10;
/// Of `plugin.toml`, which takes several times as much when it is read.
pub const LARGEST_MANIFEST: u64 = 32 << 10;
pub const LARGEST_SUMMARY: u64 = 4 << 10;
/// The texts of one language.
pub const LARGEST_LANGUAGE: u64 = 64 << 10;
pub const LARGEST_WHOLE: u64 = 1 << 20;
pub const MOST_FILES: usize = 100;
/// What all plugins by others may have together.
pub const MOST_PLUGINS: usize = 40;
pub const LARGEST_TOGETHER: u64 = 8 << 20;

/// Whether a plugin consists of files like this, besides the photos that its samples name. `path`
/// begins in its folder. This list belongs to format 1 and to every hash: a kind of file that comes
/// later stands in `manifest::LATER` and counts only for plugins that need such an Inkberry.
pub(crate) fn is_wanted(path: &str, scripts: &[String]) -> bool {
    const FIXED: [&str; 4] = ["plugin.toml", "template.html", "summary.txt", "LICENSE"];
    match path.split_once('/') {
        None => is_plain(path) && (FIXED.contains(&path) || scripts.iter().any(|its| its == path)),
        Some(("themes", name)) => is_plain(name) && name.ends_with(".html"),
        Some(("locales" | "samples", name)) => is_plain(name) && name.ends_with(".json"),
        Some(_) => false,
    }
}

/// Whether a file with this name can go to the card and into a hash.
pub(crate) fn is_plain(name: &str) -> bool {
    let is_fine = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-');
    (1..=LONGEST_FILE_NAME).contains(&name.len())
        && !name.starts_with('.')
        && name.bytes().all(is_fine)
}

/// An archive can name many files that it does not have.
const LONGEST_FILE_NAME: usize = 100;
const PLAIN: &str = "the name of a file can only have A-Z a-z 0-9 . _ -, at most 100 of them, and no \
                     dot in front";

/// The most bytes of such a file.
pub(crate) fn largest(path: &str) -> u64 {
    match path.split_once('/') {
        None if path == "plugin.toml" => LARGEST_MANIFEST,
        None if path == "summary.txt" => LARGEST_SUMMARY,
        Some(("locales", _)) => LARGEST_LANGUAGE,
        Some(("samples", name)) if !name.ends_with(".json") => LARGEST_WHOLE,
        _ => LARGEST_TEXT,
    }
}

pub(crate) fn too_large(most: u64) -> String {
    match most >> 20 {
        0 => format!("larger than {} KB", most >> 10),
        most => format!("larger than {most} MB"),
    }
}

/// The scripts that a manifest names.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scripts {
    /// None also if the manifest or a name cannot be read, which refuses the plugin.
    pub files: Vec<String>,
    /// One of them asks by itself. Only then samples can name pictures in their data.
    pub ask: bool,
}

pub(crate) fn scripts_of(manifest: &str) -> Scripts {
    let Ok(manifest) = Manifest::parse(manifest) else {
        return Scripts::default();
    };
    let files = manifest.code_files().into_iter();
    Scripts {
        files: files
            .filter(|name| is_plain(name))
            .map(str::to_owned)
            .collect(),
        ask: manifest.loads().next().is_some(),
    }
}

/// The photo that a sample names, if it can lie beside it. It is found in every sample that is
/// JSON, so that all versions of Inkberry find the same.
pub(crate) fn photo_of(sample: &str) -> Option<String> {
    let sample: Value = serde_json::from_str(sample).ok()?;
    let photo = sample.get("photo")?.as_str()?;
    is_plain(photo).then(|| photo.to_owned())
}

/// The files of the pictures that the data of a sample name.
pub(crate) fn pictures_of(sample: &str) -> Vec<String> {
    let Ok(sample) = serde_json::from_str::<Value>(sample) else {
        return Vec::new();
    };
    let names = pictures::names(&sample["data"]).into_iter();
    let files = names.map(|name| &name[PICTURE.len()..]);
    files
        .filter(|name| is_plain(name))
        .map(str::to_owned)
        .collect()
}

/// The files that the plugin in this folder consists of, by their paths, with their sizes. An error
/// if they break one of the limits.
pub(crate) fn files(folder: &Path) -> Result<BTreeMap<String, u64>, String> {
    let manifest = read_file(&folder.join("plugin.toml"), LARGEST_MANIFEST)?;
    let scripts = scripts_of(&manifest);
    let mut paths = names(folder, "")?;
    for part in ["themes", "locales", "samples"] {
        let names = names(folder, part)?.into_iter();
        paths.extend(names.map(|name| format!("{part}/{name}")));
    }
    paths.retain(|path| is_wanted(path, &scripts.files));
    let mut files = BTreeMap::new();
    measure(folder, paths, &mut files)?;
    let samples = read_files(folder, "samples")?;
    let photos = samples.iter().flat_map(|(_, sample)| {
        let pictures = if scripts.ask {
            pictures_of(sample)
        } else {
            Vec::new()
        };
        photo_of(sample).into_iter().chain(pictures)
    });
    let photos: BTreeSet<_> = photos.collect();
    let photos = photos
        .into_iter()
        .map(|photo| format!("samples/{photo}"))
        .collect();
    measure(folder, photos, &mut files)?;
    Ok(files)
}

fn measure(
    folder: &Path,
    mut paths: Vec<String>,
    files: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    paths.sort(); // so that the first reason is always the same
    for path in paths {
        let size = size(&folder.join(&path), largest(&path))?;
        files.insert(path, size);
        let reason = match files.values().sum::<u64>() {
            _ if files.len() > MOST_FILES => format!("more than {MOST_FILES} files"),
            whole if whole > LARGEST_WHOLE => format!("together {}", too_large(LARGEST_WHOLE)),
            _ => continue,
        };
        return Err(format!("{}: {reason}", folder.display()));
    }
    Ok(())
}

/// What is in a part of a plugin's folder; nothing if there is no such part. The folder itself, for
/// which `part` is empty, can be a link.
fn names(folder: &Path, part: &str) -> Result<Vec<String>, String> {
    let path = folder.join(part);
    let explain = |error| format!("{}: {error}", path.display());
    if !part.is_empty() && path.is_symlink() {
        return Err(explain(LINK.to_owned()));
    }
    let entries = match fs::read_dir(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(|error| explain(error.to_string()))?,
    };
    let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
    let names = names.collect::<io::Result<_>>();
    names.map_err(|error| explain(error.to_string()))
}

/// It could lead to any file of the board.
pub(crate) const LINK: &str = "a link";

fn read_file(path: &Path, largest: u64) -> Result<String, String> {
    let bytes = read_bytes(path, largest)?;
    String::from_utf8(bytes).map_err(|error| format!("{}: {error}", path.display()))
}

pub(crate) fn read_bytes(path: &Path, largest: u64) -> Result<Vec<u8>, String> {
    size(path, largest)?;
    fs::read(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The bytes of a file that can be read.
fn size(path: &Path, largest: u64) -> Result<u64, String> {
    let explain = |error| format!("{}: {error}", path.display());
    let file = fs::symlink_metadata(path).map_err(|error| explain(error.to_string()))?;
    if file.is_symlink() {
        return Err(explain(LINK.to_owned()));
    }
    if !file.is_file() {
        return Err(explain("not a file".to_owned())); // a pipe would never end
    }
    if file.len() > largest {
        return Err(explain(too_large(largest)));
    }
    Ok(file.len())
}

/// The photos that the samples name, and with a script that `asks` the pictures in their data.
fn read_pictures(
    folder: &Path,
    samples: &[(String, String)],
    asks: bool,
) -> Result<Vec<Picture>, String> {
    let mut pictures = BTreeMap::new();
    for (sample, json) in samples {
        // One that cannot be read is named when it is drawn.
        let Some(name) = read_sample(sample, json).ok().and_then(|its| its.photo) else {
            continue;
        };
        if !is_plain(&name) {
            return Err(format!("sample `{sample}`: `{name}`: {PLAIN}"));
        }
        let path = folder.join(&name);
        let picture = read_bytes(&path, LARGEST_WHOLE)?;
        if png_size(&picture).is_none() {
            return Err(format!("{}: not a PNG", path.display()));
        }
        pictures.insert(name, Bytes::from(picture));
    }
    if !asks {
        return Ok(pictures.into_iter().collect());
    }
    for name in samples.iter().flat_map(|(_, json)| pictures_of(json)) {
        let path = folder.join(&name);
        let picture = read_bytes(&path, LARGEST_WHOLE)?;
        intake::size(&picture).map_err(|refusal| format!("{}: {refusal}", path.display()))?;
        pictures.insert(name, Bytes::from(picture));
    }
    Ok(pictures.into_iter().collect())
}

/// Every PNG has it at the same place. One without any dots is none.
fn png_size(file: &[u8]) -> Option<Size> {
    let sizes = file.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")?;
    let (sizes, _) = sizes.as_chunks::<4>();
    let (width, height) = (sizes.first()?, sizes.get(1)?);
    let size = (u32::from_be_bytes(*width), u32::from_be_bytes(*height));
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// None if there is no such file.
fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match path.exists() {
        true => read_file(path, LARGEST_SUMMARY).map(Some),
        false => Ok(None),
    }
}

/// Pairs of name and content of the files in `part` that belong to the plugin, sorted. There are
/// none if `part` does not exist. Hidden files are left out: macOS adds some when it copies or
/// packs a folder.
fn read_files(folder: &Path, part: &str) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    for name in names(folder, part)? {
        let path = format!("{part}/{name}");
        if is_wanted(&path, &[])
            && let Some((stem, _)) = name.rsplit_once('.')
        {
            let content = read_file(&folder.join(&path), largest(&path))?;
            files.push((stem.to_owned(), content));
        }
    }
    files.sort();
    Ok(files)
}

/// A name or label from the manifest: `t:key` is looked up in the plugin's texts, other text stays
/// as it is.
pub fn title(plugin: &Plugin, text: &str, lang: &str) -> String {
    translated(&plugin.texts, text, lang)
}

fn translated(texts: &[(String, String)], text: &str, lang: &str) -> String {
    let title = written(texts, text, lang);
    let key = || text.strip_prefix("t:").unwrap_or(text).to_owned();
    cut(&title.unwrap_or_else(key), LONGEST_ABOUT)
}

/// What an action is called while `view` is shown.
pub fn action_label(plugin: &Plugin, action: &Action, view: Option<&str>, lang: &str) -> String {
    let next = plugin.manifest.view_after(view);
    let next = next.filter(|_| action.does == Some(Ready::SwitchView));
    let label = match (next, action.label.strip_prefix("t:")) {
        (Some(next), Some(key)) => {
            view_name(plugin, key, next, lang).unwrap_or_else(|_| key.to_owned())
        }
        _ => title(plugin, &action.label, lang),
    };
    cut(&label, LONGEST_NAME)
}

/// The text `key.view`, or `key` if it is one text for all views.
pub(crate) fn view_name(
    plugin: &Plugin,
    key: &str,
    view: &str,
    lang: &str,
) -> Result<String, String> {
    find_text(&plugin.texts, &format!("{key}.{view}"), lang)
        .or_else(|error| find_text(&plugin.texts, key, lang).map_err(|_| error))
}

/// Looks in the language and then in English.
pub(crate) fn find_text(
    texts: &[(impl AsRef<str>, impl AsRef<str>)],
    key: &str,
    lang: &str,
) -> Result<String, String> {
    let texts = Texts::new(&languages::layers(texts, lang))?;
    let text = texts.get(key, &Map::new());
    text.ok_or_else(|| format!("missing text: {key}"))
}

/// One of the program's own texts.
pub(crate) fn own_text(key: &str, lang: &str) -> String {
    let texts = Texts::new(&own_layers(lang)).expect("the program's texts are tested");
    let text = texts.get(key, &Map::new());
    text.expect("the program has all its texts")
}

/// The languages of the program in which the plugin does not look like in another one.
pub(crate) fn langs_of(plugin: &Plugin) -> Vec<&'static str> {
    let mut seen = Vec::new();
    let langs = LOCALES.iter().map(|(lang, _)| *lang);
    let is_new = |lang: &&str| {
        let texts = languages::layers(&plugin.texts, lang);
        let page_lang = page_lang(&texts, lang).to_owned();
        let is_new = !seen.contains(&page_lang);
        seen.push(page_lang);
        is_new
    };
    langs.filter(is_new).collect()
}

/// Asks for every picture of the plugin in the given themes: each sample at every size, in every
/// palette, language and view. They come with the names of their files.
pub fn sample_requests(
    plugin: &Plugin,
    themes: &[&str],
) -> Result<Vec<(String, JobRequest)>, String> {
    if plugin.samples.is_empty() {
        return Err("no samples/*.json to draw".to_owned());
    }
    let mut sizes = SIZES.to_vec();
    sizes.extend(is_own(&plugin.manifest.id).then_some(SMALL));
    let langs = langs_of(plugin);
    let mut requests = Vec::new();
    for (name, json) in &plugin.samples {
        let sample = read_sample(name, json)?;
        for theme in themes {
            for &(width, height) in &sizes {
                for (color, palette) in [("color", Palette::Spectra6), ("mono", Palette::Mono)] {
                    for lang in &langs {
                        let id = &plugin.manifest.id;
                        let name = format!("{id}-{name}-{theme}-{width}x{height}-{color}-{lang}");
                        let size = (width, height);
                        let request = sample_request(plugin, &sample, theme, lang, size, palette);
                        requests.extend(in_every_view(&name, request, plugin));
                    }
                }
            }
        }
    }
    Ok(requests)
}

pub fn read_sample(name: &str, json: &str) -> Result<Sample, String> {
    serde_json::from_str(json).map_err(|error| format!("sample `{name}`: {error}"))
}

fn in_every_view(name: &str, request: JobRequest, plugin: &Plugin) -> Vec<(String, JobRequest)> {
    let views = &plugin.manifest.views;
    if views.is_empty() {
        return vec![(format!("{name}.png"), request)];
    }
    let with = |view: &String| JobRequest {
        view: Some(view.clone()),
        line: sample_line(plugin, Some(view.as_str()), &request.locale.lang),
        ..request.clone()
    };
    let views = views.iter();
    views
        .map(|view| (format!("{name}-{view}.png"), with(view)))
        .collect()
}

/// Asks for a picture of the sample in the first view, in metric units, with four buttons and all
/// checks. A setting that the sample leaves out has its default.
pub fn sample_request(
    plugin: &Plugin,
    sample: &Sample,
    theme: &str,
    lang: &str,
    (width, height): (u32, u32),
    palette: Palette,
) -> JobRequest {
    let view = plugin.manifest.views.first();
    let parts = sample.parts.iter().map(|part| Part {
        title: translated(&part.texts, &part.title, lang),
        texts: languages::layers(&part.texts, lang),
        ..part.clone()
    });
    let parts: Vec<_> = parts.collect();
    JobRequest {
        plugin: plugin.text(lang, theme),
        title: plugin.name(lang),
        event: PluginEvent::Draw,
        now: sample.now,
        locale: Locale {
            lang: lang.to_owned(),
            region: None,
            time_zone: sample.time_zone.clone(),
            imperial: false,
            twelve_hours: false,
            place: sample_place(sample),
        },
        surface: Surface {
            width,
            height,
            palette,
        },
        edge: Edge::default(),
        theme: theme.to_owned(),
        view: view.cloned(),
        page: 0,
        line: with_tiles(sample_line(plugin, view.map(String::as_str), lang), &parts),
        settings: plugin.manifest.settings_with(&sample.settings),
        state: sample_state(sample, lang),
        data: sample_data(plugin, sample, lang, (width, height)),
        data_from: None,
        parts,
        output: Output::Frame,
        check: true,
    }
}

/// Where the sample is, if its page can know that.
fn sample_place(sample: &Sample) -> Option<Place> {
    serde_json::from_value(sample.data.get("place")?.clone()).ok()
}

/// With its texts in this language, as far as it has them, and with `photos` if it names one.
pub(crate) fn sample_data(plugin: &Plugin, sample: &Sample, lang: &str, panel: (u32, u32)) -> Map {
    let mut data = in_words(&sample.data, sample, lang);
    if let Some(name) = &sample.photo
        && let Some((size, _)) = plugin.picture(name)
    {
        let facts = PhotoFacts::new(name, (1, 1), size, panel, &sample.state);
        data.insert(PHOTOS.to_owned(), json!(facts));
    }
    data
}

/// What somebody has written, in this language as far as the sample has it.
pub fn sample_state(sample: &Sample, lang: &str) -> Map {
    in_words(&sample.state, sample, lang)
}

fn in_words(map: &Map, sample: &Sample, lang: &str) -> Map {
    let mut map = map.clone();
    if let Some(words) = sample.words.get(lang) {
        map.values_mut().for_each(|its| translate(its, words));
    }
    map
}

/// Exchanges each text that `words` have.
fn translate(value: &mut Value, words: &BTreeMap<String, String>) {
    match value {
        Value::String(text) => {
            if let Some(word) = words.get(text) {
                text.clone_from(word);
            }
        }
        Value::Array(all) => all.iter_mut().for_each(|its| translate(its, words)),
        Value::Object(all) => all.values_mut().for_each(|its| translate(its, words)),
        _ => {}
    }
}

/// What templates call the photo's facts.
pub(crate) const PHOTOS: &str = "photos";

/// Whether it shows a photo or a picture from the network, which only a script can fetch.
pub(crate) fn has_photos(manifest: &Manifest, data: &Map) -> bool {
    let mut values = data.values();
    data.contains_key(PHOTOS)
        || manifest.loads().next().is_some()
            && values.any(|value| !pictures::names(value).is_empty())
}

/// Has `program` draw a request from `sample_request`, a photo in the colours of the Inky Impression 7.3".
pub fn draw_sample(
    program: &Path,
    plugin: &Plugin,
    request: &JobRequest,
) -> Result<(JobReply, Vec<u8>), JobError> {
    job::run(
        program,
        request,
        sample_shown(plugin, request, known()[0].colors()),
    )
}

/// The photo and the pictures of a request from `sample_request`; none if the sample names none.
/// `colors` are those of the panel for photos.
pub fn sample_shown(plugin: &Plugin, request: &JobRequest, colors: &[[u8; 3]]) -> Option<Shown> {
    let photo = request.data.get(PHOTOS).and_then(|photos| {
        let (_, file) = plugin.picture(photos.get("name")?.as_str()?)?;
        Some(Box::new(Cursor::new(file)) as Box<dyn Read + Send>)
    });
    let names = request.data.values().flat_map(pictures::names);
    let names: BTreeSet<_> = names.collect();
    let pictures = names.into_iter().filter_map(|name| {
        let mut files = plugin.pictures.iter();
        let (_, file) = files.find(|(its, _)| *its == name[PICTURE.len()..])?;
        Some(Fetched {
            name: name.to_owned(),
            bytes: file.len() as u64,
            file: Box::new(Cursor::new(file.clone())),
        })
    });
    let pictures: Vec<_> = pictures.collect();
    (photo.is_some() || !pictures.is_empty()).then(|| Shown {
        look: photo_look(&plugin.manifest, request, colors),
        photo,
        pictures,
    })
}

/// How a photo looks with the settings of a request.
pub(crate) fn photo_look(manifest: &Manifest, request: &JobRequest, colors: &[[u8; 3]]) -> Look {
    let keys = manifest.photos.as_ref();
    let profile = keys.map(|keys| keys.profile(&request.settings));
    Look::new(request.surface.palette, colors, profile.unwrap_or_default())
}

/// What four buttons do while the plugin is on the panel. Yours is unused.
fn sample_line(plugin: &Plugin, view: Option<&str>, lang: &str) -> Vec<(String, String)> {
    if !plugin.manifest.labels {
        return Vec::new();
    }
    let next = own_text("buttons.next", lang);
    let action = |place: usize| {
        let action = plugin.manifest.actions.get(place);
        action.map_or_else(String::new, |action| {
            action_label(plugin, action, view, lang)
        })
    };
    [
        ("A", next),
        ("B", action(0)),
        ("C", action(1)),
        ("D", String::new()),
    ]
    .map(|(button, text)| (button.to_owned(), text))
    .into()
}

/// The buttons on Home open its tiles.
fn with_tiles(mut line: Vec<(String, String)>, parts: &[Part]) -> Vec<(String, String)> {
    for (button, text) in &mut line {
        if let Some(part) = parts.iter().find(|p| p.button.as_ref() == Some(button)) {
            text.clone_from(&part.title);
        }
    }
    line
}
