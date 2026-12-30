//! Built-in plugins, plugins in folders, and requests for pictures of their samples.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::slice;

use inkberry_core::Map;
use inkberry_core::app::Notice;
use inkberry_core::data::Sample;
use inkberry_core::i18n::{Locale, Texts};
use inkberry_core::image::Palette;
use inkberry_core::job::{JobRequest, Output, Part, PluginEvent, PluginText, Surface};
use inkberry_core::manifest::{Action, Credit, Manifest, Ready};
use inkberry_core::settings::{Screen, look};
use qrcode::{Color, EcLevel, QrCode};
use serde_json::{Value, json};

use crate::languages::{self, LOCALES, texts};
use crate::problems::{Cause, Kind};
use crate::run::Door;
use crate::themes;

#[derive(Clone)]
pub struct Plugin {
    pub manifest: Manifest,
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
}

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
            file,
            template: template.clone(),
            script: self.script.clone(),
            texts: languages::layers(&self.texts, lang),
        }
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

/// On one line, without the signs that turn the direction of all that follows. None if there is
/// nothing to see.
pub(crate) fn tidy(text: &str) -> Option<String> {
    let is_gap = |letter: char| {
        letter.is_whitespace()
            || letter.is_control()
            || matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    let words = text.split(is_gap).filter(|word| !word.is_empty());
    let words: Vec<_> = words.collect();
    (!words.is_empty()).then(|| words.join(" "))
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
    let Some(key) = text.strip_prefix("t:") else {
        return tidy(text);
    };
    languages::layers(texts, lang).iter().find_map(|layer| {
        let texts = Texts::new(slice::from_ref(layer)).ok()?;
        tidy(&texts.get(key, &Map::new())?)
    })
}

/// The sizes at which every plugin must look right.
pub const SIZES: [(u32, u32); 3] = [(800, 480), (480, 800), (1600, 1200)];
/// A size that only Home and the notices have to fit as well.
pub const SMALL: (u32, u32) = (250, 122);

pub fn built_in() -> Vec<Plugin> {
    let today = Plugin {
        manifest: Manifest::parse(include_str!("../../../plugins/today/plugin.toml"))
            .expect("the manifest of a built-in plugin is tested"),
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
        manifest: Manifest::parse(include_str!("../../../plugins/weather/plugin.toml"))
            .expect("the manifest of a built-in plugin is tested"),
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
        samples: owned(&[(
            "berlin",
            include_str!("../../../plugins/weather/samples/berlin.json"),
        )]),
    };
    let calendar = Plugin {
        manifest: Manifest::parse(include_str!("../../../plugins/calendar/plugin.toml"))
            .expect("the manifest of a built-in plugin is tested"),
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
    vec![today, weather, calendar]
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
        manifest: Manifest::parse(include_str!("../own/home/plugin.toml"))
            .expect("the manifest of Home is tested"),
        template: include_str!("../own/home/template.html").to_owned(),
        layouts: owned(&[
            ("calendar", include_str!("../own/home/themes/calendar.html")),
            ("board", include_str!("../own/home/themes/board.html")),
        ]),
        script: None,
        summary: None,
        texts: owned(texts!("crates/inkberry/own/home/locales")),
        samples: owned(&[("day", include_str!("../own/home/samples/day.json"))]),
    };
    let notice = Plugin {
        manifest: Manifest::parse(include_str!("../own/notice/plugin.toml"))
            .expect("the manifest of the notices is tested"),
        template: include_str!("../own/notice/template.html").to_owned(),
        layouts: Vec::new(),
        script: None,
        summary: None,
        texts: owned(NOTICE_TEXTS),
        samples: owned(&[
            ("start", include_str!("../own/notice/samples/start.json")),
            ("broken", include_str!("../own/notice/samples/broken.json")),
        ]),
    };
    vec![home, notice]
}

const NOTICE_TEXTS: &[(&str, &str)] = texts!("crates/inkberry/own/notice/locales");

/// Whether this is the id of Home or of the notices, which no plugin may have.
pub(crate) fn is_own(id: &str) -> bool {
    ["home", "notice"].contains(&id)
}

/// The data of Home. `first_button` is the name of the panel's first button, if it has one.
pub fn home_data(door: &Door, first_button: Option<&str>) -> Map {
    map(json!({ "door": self::door(door), "first_button": first_button }))
}

/// The data of a notice. `broken` is the title of a screen that fails, for `Notice::Broken`. As
/// long as `lang` is none, `Notice::Start` speaks every language.
pub fn notice_data(notice: Notice, door: &Door, broken: Option<&str>, lang: Option<&str>) -> Map {
    let name = match notice {
        Notice::Start => "start",
        Notice::NoClock => "no_clock",
        Notice::NoData => "no_data",
        Notice::Broken => "broken",
    };
    let mut data = map(json!({
        "door": self::door(door), "notice": name, "screen": broken, "languages": null
    }));
    if notice == Notice::Start && lang.is_none() {
        let to_do = match door.address {
            Some(_) => "setup.text",
            None => "offline",
        };
        let texts = NOTICE_TEXTS.iter().map(|(lang, _)| {
            let text = |key| find_text(NOTICE_TEXTS, key, lang).expect("the texts are tested");
            json!({
                "lang": lang, "title": text("setup.title"), "text": text(to_do),
                "open": text("open"), "code": text("code")
            })
        });
        data.insert("languages".to_owned(), texts.collect());
    }
    data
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
    fn new(folder: &Path, reason: String) -> Refused {
        let id = folder.file_name().unwrap_or_default();
        let manifest = read_file(&folder.join("plugin.toml")).unwrap_or_default();
        Refused {
            id: id.to_string_lossy().into_owned(),
            cause: Cause::new(Kind::Refused, reason),
            name: glimpse(&manifest, "name"),
            about: glimpse(&manifest, "about"),
            texts: read_files(&folder.join("locales"), "json").unwrap_or_default(),
        }
    }

    /// A good plugin with a script, in a program without them.
    fn needs_scripts(plugin: Plugin) -> Refused {
        let Manifest {
            id, name, about, ..
        } = plugin.manifest;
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
/// scripts refuses every plugin that has one.
pub fn all(folder: &Path) -> (BTreeMap<String, Plugin>, Vec<Refused>) {
    let built_in = built_in().into_iter();
    let mut plugins: BTreeMap<_, _> = built_in
        .map(|plugin| (plugin.manifest.id.clone(), plugin))
        .collect();
    let mut refused = Vec::new();
    let folders = subfolders(folder).unwrap_or_else(|error| {
        let reason = format!("{}: {error}", folder.display());
        refused.push(Refused::new(folder, reason));
        Vec::new()
    });
    for folder in folders {
        match read_copied(&folder, &plugins) {
            Ok(plugin) => {
                plugins.insert(plugin.manifest.id.clone(), plugin);
            }
            Err(reason) => refused.push(Refused::new(&folder, reason)),
        }
    }
    if !cfg!(feature = "scripts") {
        let needy = plugins.extract_if(.., |_, plugin| plugin.script.is_some());
        refused.extend(needy.map(|(_, plugin)| Refused::needs_scripts(plugin)));
    }
    (plugins, refused)
}

/// Sorted. There are none if `folder` does not exist. Leaves out hidden ones and what macOS puts
/// into archives.
fn subfolders(folder: &Path) -> io::Result<Vec<PathBuf>> {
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
fn read_copied(folder: &Path, plugins: &BTreeMap<String, Plugin>) -> Result<Plugin, String> {
    let plugin = read(folder)?;
    let id = &plugin.manifest.id;
    let refuse = |reason| Err(format!("{}: {reason}", folder.display()));
    if folder.file_name() != Some(OsStr::new(id)) {
        return refuse(format!("the folder must be called `{id}` like its plugin"));
    }
    if plugins.contains_key(id) || is_own(id) {
        return refuse(format!("`{id}` is the name of a built-in plugin"));
    }
    if written(&plugin.texts, &plugin.manifest.name, "en").is_none() {
        return refuse("the plugin has no name in any language".to_owned());
    }
    Ok(plugin)
}

/// Opens the folder of a plugin.
pub fn read(folder: &Path) -> Result<Plugin, String> {
    let path = folder.join("plugin.toml");
    let manifest = Manifest::parse(&read_file(&path)?)
        .map_err(|error| format!("{}, {error}", path.display()))?;
    let script = manifest.script.as_ref();
    Ok(Plugin {
        template: read_file(&folder.join("template.html"))?,
        layouts: read_files(&folder.join("themes"), "html")?,
        script: script
            .map(|name| read_file(&folder.join(name)))
            .transpose()?,
        summary: read_optional(&folder.join("summary.txt"))?,
        texts: read_files(&folder.join("locales"), "json")?,
        samples: read_files(&folder.join("samples"), "json")?,
        manifest,
    })
}

/// Much more than a file of a plugin needs, and little for the smallest board.
const LARGEST_FILE: u64 = 4 << 20;

fn read_file(path: &Path) -> Result<String, String> {
    let explain = |error| format!("{}: {error}", path.display());
    let file = fs::metadata(path).map_err(|error| explain(error.to_string()))?;
    if !file.is_file() {
        return Err(explain("not a file".to_owned())); // a pipe would never end
    }
    if file.len() > LARGEST_FILE {
        return Err(explain("larger than 4 MB".to_owned()));
    }
    fs::read_to_string(path).map_err(|error| explain(error.to_string()))
}

/// None if there is no such file.
fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match path.exists() {
        true => read_file(path).map(Some),
        false => Ok(None),
    }
}

/// Pairs of name and content, sorted. There are none if the folder does not exist. Hidden files are
/// left out: macOS adds some when it copies or packs a folder.
fn read_files(folder: &Path, ending: &str) -> Result<Vec<(String, String)>, String> {
    let explain = |error| format!("{}: {error}", folder.display());
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(explain)?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(explain)?.path();
        if path.extension().is_some_and(|its| its == ending)
            && let Some(name) = path.file_stem().map(OsStr::to_string_lossy)
            && !name.starts_with('.')
        {
            files.push((name.into_owned(), read_file(&path)?));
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
    find_text(LOCALES, key, lang).expect("the program has all its texts")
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
    let mut requests = Vec::new();
    for (name, json) in &plugin.samples {
        let sample = read_sample(name, json)?;
        for theme in themes {
            for &(width, height) in &sizes {
                for (color, palette) in [("color", Palette::Spectra6), ("mono", Palette::Mono)] {
                    for (lang, _) in LOCALES {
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
        event: PluginEvent::Draw,
        now: sample.now,
        locale: Locale {
            lang: lang.to_owned(),
            region: None,
            time_zone: sample.time_zone.clone(),
            imperial: false,
        },
        surface: Surface {
            width,
            height,
            palette,
        },
        theme: theme.to_owned(),
        view: view.cloned(),
        page: 0,
        line: with_tiles(sample_line(plugin, view.map(String::as_str), lang), &parts),
        settings: plugin.manifest.settings_with(&sample.settings),
        state: sample.state.clone(),
        data: sample.data.clone(),
        data_from: None,
        parts,
        output: Output::Frame,
        check: true,
    }
}

/// What four buttons do while the plugin is on the panel. Yours is unused.
fn sample_line(plugin: &Plugin, view: Option<&str>, lang: &str) -> Vec<(String, String)> {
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
