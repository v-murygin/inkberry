//! The manifest of a plugin, `plugin.toml`.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use jiff::civil::{Date, Time};
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::Map;
use crate::data::Shared;
use crate::home::{Host, host_of, is_home, is_whole};
use crate::image::Profile;
use crate::input::FITS;
use crate::settings::Screen;
use crate::sites::SiteName;
use crate::version::Version;

/// The newest format that this program reads.
pub const FORMAT: u32 = 1;
/// Keys and files that came after format 1, each with its version of Inkberry. A key has its tables
/// in front, like `sources.method`, and perhaps the value that is new, like `settings.type=secret` or
/// `script=*.py` for its end; a file or folder begins with a slash, like `/fonts`.
pub const LATER: &[(&str, Version)] = &[
    ("sites", ASKS),
    ("sources.load", ASKS),
    ("settings.type=address", ASKS),
    ("settings.type=secret", ASKS),
    ("script=*.py", ASKS),
    ("settings.prefill", HELPS),
    ("settings.needs.*", HELPS),
    ("settings.help", HELPS),
    ("uses=air", HELPS),
];
/// Since then plugins ask by themselves, and there is Python.
const ASKS: Version = Version {
    major: 0,
    minor: 2,
    patch: 0,
};
/// Since then the page of a plugin helps with keys and the town, and there is the air.
const HELPS: Version = Version {
    major: 0,
    minor: 2,
    patch: 1,
};

/// What is read before the rest, with unknown keys passed over: a plugin for a newer Inkberry can
/// have some.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Head {
    pub id: String,
    pub name: Option<String>,
    #[serde(deserialize_with = "any_api")]
    pub api: u32,
    #[serde(default, deserialize_with = "inkberry")]
    pub inkberry: Option<Version>,
    /// None also if it is no version.
    #[serde(default, deserialize_with = "any_version")]
    pub version: Option<Version>,
}

impl Head {
    pub fn read(text: &str) -> Result<Head, String> {
        toml::from_str(text).map_err(|error| explain(error, text))
    }

    pub fn is_newer_than(&self, program: Version) -> bool {
        self.api > FORMAT || self.inkberry.is_some_and(|needs| needs > program)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(deserialize_with = "name")]
    pub id: String,
    /// The number of the format; 0 means the same as 1.
    #[serde(deserialize_with = "api")]
    pub api: u32,
    pub name: String,
    #[serde(default, deserialize_with = "version")]
    pub version: Option<Version>,
    #[serde(default, deserialize_with = "author")]
    pub author: Option<String>,
    /// By its SPDX name, like `MIT`.
    #[serde(default, deserialize_with = "licence")]
    pub licence: Option<String>,
    #[serde(default, deserialize_with = "homepage")]
    pub homepage: Option<String>,
    /// The oldest one that can use the plugin.
    #[serde(default, deserialize_with = "inkberry")]
    pub inkberry: Option<Version>,
    /// Absent: `Category::Other`, see `category()`.
    pub category: Option<Category>,
    /// One sentence: what it shows.
    pub about: Option<String>,
    /// The name that is proposed for a further copy.
    pub another: Option<String>,
    /// The themes that it is made for, perhaps some that only a newer program knows. None: it does
    /// not say.
    #[serde(default, deserialize_with = "some_names")]
    pub looks: Option<Vec<String>>,
    #[serde(default, deserialize_with = "file_name")]
    pub script: Option<String>,
    #[serde(rename = "update", deserialize_with = "minutes")]
    pub update_minutes: u32,
    #[serde(default)]
    pub uses: Vec<Shared>,
    /// The first one is shown first.
    #[serde(default, deserialize_with = "names")]
    pub views: Vec<String>,
    pub later: Option<Later>,
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// What people type on the phone.
    #[serde(default, rename = "input")]
    pub inputs: Vec<Input>,
    /// Whether the line of labels stands under it.
    #[serde(default = "yes")]
    pub labels: bool,
    /// Which settings steer the photos.
    pub photos: Option<PhotoKeys>,
    /// Those that its scripts may ask, see `Load`.
    #[serde(default)]
    pub sites: Vec<SiteName>,
    #[serde(default)]
    pub sources: Vec<Source>,
    pub credit: Option<Credit>,
    #[serde(default, rename = "action")]
    pub actions: Vec<Action>,
}

/// What a plugin is about, for the list. Its name is a text of the program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Calendar,
    Weather,
    News,
    Work,
    Finance,
    Travel,
    Sport,
    Entertainment,
    Photos,
    Home,
    #[default]
    Other,
}

impl Category {
    /// In the order of the pages.
    pub const ALL: [Category; 11] = [
        Category::Calendar,
        Category::Weather,
        Category::News,
        Category::Work,
        Category::Finance,
        Category::Travel,
        Category::Sport,
        Category::Entertainment,
        Category::Photos,
        Category::Home,
        Category::Other,
    ];

    /// As `plugin.toml` and the list have it.
    pub fn word(self) -> &'static str {
        match self {
            Category::Calendar => "calendar",
            Category::Weather => "weather",
            Category::News => "news",
            Category::Work => "work",
            Category::Finance => "finance",
            Category::Travel => "travel",
            Category::Sport => "sport",
            Category::Entertainment => "entertainment",
            Category::Photos => "photos",
            Category::Home => "home",
            Category::Other => "other",
        }
    }

    pub fn of(word: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|its| its.word() == word)
    }
}

/// From this hour until midnight, `view` is the first one.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Later {
    pub view: String,
    pub from: Time,
    /// The key of a box that has to be ticked for it.
    pub setting: Option<String>,
}

/// Whom the licence of the plugin's data wants to be named.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credit {
    pub name: String,
    #[serde(deserialize_with = "https")]
    pub url: String,
    pub licence: Option<String>,
    #[serde(default, deserialize_with = "some_https")]
    pub licence_url: Option<String>,
}

/// The page of the plugin has fields for it. What is typed lies in the state under `key`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(deserialize_with = "name")]
    pub key: String,
    #[serde(rename = "type")]
    pub kind: InputKind,
    pub label: String,
    /// The key of a box: while it is ticked, a new text takes over the panel.
    pub takes_over: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputKind {
    /// One message, see `input::Note`.
    Text,
    /// Lines to tick off, see `input::Line`.
    List,
}

/// The keys of choices.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhotoKeys {
    /// How often they change, out of `EVERY`.
    pub every: Option<String>,
    /// How they look, out of `Profile::NAMES`.
    pub profile: Option<String>,
}

const MOST_SOURCES: usize = 8;
/// So a person can read them all.
const MOST_SITES: usize = 20;
/// All manifests stay in the memory.
const MOST_SETTINGS: usize = 50;
const MOST_STEPS: usize = 4;
const MOST_OPTIONS: usize = 100;
/// So a page can show the whole of it.
const LONGEST_ADDRESS: usize = 300;
const LONGEST_LICENCE: usize = 40;
const EVERY: [&str; 4] = ["never", "1h", "3h", "1d"];

impl PhotoKeys {
    /// `settings` are those of `Manifest::settings_with`.
    pub fn profile(&self, settings: &Map) -> Profile {
        let chosen = self.profile.as_ref().and_then(|key| settings.get(key));
        let chosen = chosen.and_then(|name| Profile::deserialize(name).ok());
        chosen.unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    #[serde(deserialize_with = "name")]
    pub key: String,
    /// Absent: the key.
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub kind: SettingKind,
    /// Those of a choice. The label of each is the plugin's text `<key>.<option>`.
    #[serde(default, deserialize_with = "names")]
    pub options: Vec<String>,
    /// The page shows each option as a picture of the plugin.
    #[serde(default)]
    pub pictures: bool,
    /// A secret and an address have none: a person types them.
    #[serde(default)]
    pub default: Value,
    /// Of a secret or an address: the plugin has something to show without it.
    #[serde(default)]
    pub optional: bool,
    /// Without it the setting is not shown, and nobody misses it.
    pub needs: Option<Needs>,
    /// What the page of a plugin that is being added proposes. The plugin waits while it is empty.
    pub prefill: Option<Prefill>,
    /// Of a secret or an address: where a person gets it.
    pub help: Option<Help>,
}

/// All of it is plain text of the plugin, like a label.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Help {
    /// One line that says what it costs.
    pub cost: Option<String>,
    /// The page on which it is made.
    #[serde(default, deserialize_with = "link")]
    pub link: Option<String>,
    #[serde(default)]
    pub steps: Vec<String>,
}

impl Help {
    /// Whom the link leads to, as the page shows it.
    pub fn host(&self) -> Option<&str> {
        match host_of(self.link.as_ref()?) {
            Ok(Host::Fixed(host)) => Some(host),
            _ => None,
        }
    }

    pub fn texts(&self) -> impl Iterator<Item = &String> {
        self.cost.iter().chain(&self.steps)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingKind {
    Bool,
    Text,
    /// A day like `2027-06-19`, or an empty text for none.
    Date,
    /// One of the options.
    Choice,
    /// The names of some of the user's calendars; none means all.
    Calendar,
    /// A key or password. It is in `Screen::secrets`, never among the settings.
    Secret,
    /// A whole address, which a script may ask because a person has typed it.
    Address,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "WrittenNeeds")]
pub enum Needs {
    Panel(Ability),
    /// Another setting of the plugin, a choice or a box, with one of these values.
    Setting {
        key: String,
        values: Vec<Value>,
    },
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "`needs` is \"color\", or one setting with its values, like `{ service = [\"own\"] }`"
)]
enum WrittenNeeds {
    Panel(Ability),
    Setting(BTreeMap<String, Vec<Value>>),
}

impl TryFrom<WrittenNeeds> for Needs {
    type Error = &'static str;

    fn try_from(written: WrittenNeeds) -> Result<Needs, &'static str> {
        let mut settings = match written {
            WrittenNeeds::Panel(ability) => return Ok(Needs::Panel(ability)),
            WrittenNeeds::Setting(settings) => settings.into_iter(),
        };
        match (settings.next(), settings.next()) {
            (Some((key, values)), None) if !values.is_empty() => Ok(Needs::Setting { key, values }),
            _ => Err("`needs` names one setting, with at least one value"),
        }
    }
}

/// What a panel may be able to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ability {
    Color,
}

/// What the program can propose for a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Prefill {
    /// See `Settings::town`.
    Place,
}

impl Setting {
    /// Whether it counts for what is chosen. `settings` are all of the plugin, see `settings_with`.
    pub fn applies(&self, settings: &Map) -> bool {
        match &self.needs {
            Some(Needs::Setting { key, values }) => {
                settings.get(key).is_some_and(|its| values.contains(its))
            }
            _ => true,
        }
    }

    /// All values of a choice or a box.
    pub(crate) fn choices(&self) -> Vec<Value> {
        match self.kind {
            SettingKind::Bool => vec![false.into(), true.into()],
            _ => self.options.iter().map(|its| json!(its)).collect(),
        }
    }

    fn fits(&self, value: &Value) -> bool {
        match self.kind {
            SettingKind::Bool => value.is_boolean(),
            SettingKind::Text => value.is_string(),
            SettingKind::Date => value.as_str().is_some_and(is_day),
            SettingKind::Choice => self.options.iter().any(|option| value == option),
            SettingKind::Calendar => match value {
                Value::Array(names) => names.iter().all(Value::is_string),
                _ => value.is_string(),
            },
            SettingKind::Secret => false,
            SettingKind::Address => value
                .as_str()
                .is_some_and(|its| its.is_empty() || is_whole(its)),
        }
    }

    /// The value as templates see it. A single calendar was once a text.
    fn tidy(&self, value: &Value) -> Value {
        match (self.kind, value.as_str()) {
            (SettingKind::Calendar, Some("")) => json!([]),
            (SettingKind::Calendar, Some(name)) => json!([name]),
            (SettingKind::Address, None) => json!(""),
            _ => value.clone(),
        }
    }

    /// Checks what concerns more than one value.
    fn check(&self) -> Result<(), String> {
        let explain = |problem: &str| Err(format!("setting `{}`: {problem}", self.key));
        match (self.kind, self.options.is_empty()) {
            (SettingKind::Choice, true) => return explain("a choice needs options"),
            (SettingKind::Choice, false) | (_, true) => {}
            (_, false) => return explain("only a choice has options"),
        }
        if self.options.len() > MOST_OPTIONS {
            let count = self.options.len();
            return explain(&format!(
                "{count} options, at most {MOST_OPTIONS} are possible"
            ));
        }
        let is_for_color = matches!(self.needs, Some(Needs::Panel(_)));
        let is_empty = self.kind == SettingKind::Text && self.default == "";
        if self.prefill.is_some() && (!is_empty || is_for_color) {
            return explain(
                "`prefill` is for a text with an empty default and without `needs = \"color\"`",
            );
        }
        let is_typed = matches!(self.kind, SettingKind::Secret | SettingKind::Address);
        match &self.help {
            Some(_) if !is_typed => return explain("only a secret or an address has `help`"),
            Some(help) if help.steps.len() > MOST_STEPS => {
                return explain(&format!("its help has at most {MOST_STEPS} steps"));
            }
            _ => {}
        }
        if is_typed {
            return match (&self.default, is_for_color) {
                (Value::Null, false) => Ok(()),
                (Value::Null, true) => explain("it cannot have `needs = \"color\"`"),
                _ => explain("it has no default: a person types it"),
            };
        }
        if self.optional {
            return explain("only a secret or an address is optional");
        }
        if self.default.is_null() {
            return explain("it needs a default");
        }
        if !self.fits(&self.default) {
            return explain("the default does not fit its type");
        }
        if self.pictures && self.kind != SettingKind::Choice {
            return explain("only a choice has pictures");
        }
        if self.kind == SettingKind::Calendar && self.tidy(&self.default) != json!([]) {
            return explain("the default of a calendar has to be empty");
        }
        unique("option", self.options.iter())
    }
}

/// Whether it is a date in the only form that a page of the phone sends, or empty.
fn is_day(text: &str) -> bool {
    text.is_empty() || text.parse().is_ok_and(|day: Date| day.to_string() == text)
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Written")]
pub struct Source {
    pub name: String,
    pub from: Origin,
    pub every_minutes: u32,
}

/// Where the data of a source come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Address(Address),
    Script(Load),
}

/// What the program fetches by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    /// `{{key}}` in it stands for a setting, or for one of `OF_PANEL`.
    pub url: String,
    pub format: Format,
}

/// A script that asks the plugin's `sites` and the addresses that a person has typed. What its function
/// `load` returns are the data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Load {
    /// Its name in the folder of the plugin.
    pub file: String,
    /// What is in it. Whoever reads the folder puts it here: with another one the data are others.
    pub code: Arc<str>,
}

/// A source as the manifest has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(deserialize_with = "name")]
    name: String,
    #[serde(default, deserialize_with = "some_address")]
    url: Option<String>,
    format: Option<Format>,
    #[serde(default, deserialize_with = "file_name")]
    load: Option<String>,
    #[serde(rename = "every", deserialize_with = "minutes")]
    every_minutes: u32,
}

impl TryFrom<Written> for Source {
    type Error = String;

    fn try_from(written: Written) -> Result<Source, String> {
        let name = written.name;
        let explain = |problem: &str| Err(format!("source `{name}`: {problem}"));
        let from = match (written.url, written.format, written.load) {
            (Some(url), Some(format), None) => Origin::Address(Address { url, format }),
            (Some(_), None, None) => return explain("it needs a `format`"),
            (None, _, None) => return explain("it needs a `url` and a `format`, or a `load`"),
            (None, None, Some(file)) => Origin::Script(Load {
                file,
                code: Arc::default(),
            }),
            (.., Some(_)) => return explain("with `load` it has neither `url` nor `format`"),
        };
        Ok(Source {
            name,
            from,
            every_minutes: written.every_minutes,
        })
    }
}

/// What an address can take from the settings of the panel. The place is not among them: nothing
/// sends it to a stranger unasked.
pub const OF_PANEL: [&str; 2] = ["panel.language", "panel.units"];

impl Source {
    /// None: a script asks.
    pub fn address(&self) -> Option<&Address> {
        match &self.from {
            Origin::Address(address) => Some(address),
            Origin::Script(_) => None,
        }
    }

    pub fn load(&self) -> Option<&Load> {
        match &self.from {
            Origin::Address(_) => None,
            Origin::Script(load) => Some(load),
        }
    }

    /// Whether what comes of it are events of a calendar.
    pub fn is_calendar(&self) -> bool {
        self.address()
            .is_some_and(|address| address.format == Format::Calendar)
    }
}

impl Address {
    /// Whether it changes with the settings of the panel.
    pub fn reads_panel(&self) -> bool {
        self.keys().any(|key| OF_PANEL.contains(&key))
    }

    /// Those in it, in their order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let keys = self.url.split("{{").skip(1);
        keys.filter_map(|key| Some(key.split_once("}}")?.0.trim()))
    }

    /// Whether it leads to a device at home: a host that a person types, or one that can only be there.
    /// All others are sites.
    pub fn is_at_home(&self) -> bool {
        !matches!(host_of(&self.url), Ok(Host::Fixed(host)) if !is_home(host))
    }

    /// With a value in the place of each `{{key}}`. `value` gets the address up to there and the key.
    pub fn fill_url(
        &self,
        value: impl Fn(&str, &str) -> Result<String, String>,
    ) -> Result<String, String> {
        let mut filled = String::new();
        let mut rest = self.url.as_str();
        while let Some((before, after)) = rest.split_once("{{") {
            filled.push_str(before);
            let (key, after) = after
                .split_once("}}")
                .ok_or("its address has `{{` without `}}`")?;
            filled += &value(&filled, key.trim())?;
            rest = after;
        }
        Ok(filled + rest)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Json,
    Text,
    Calendar,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    #[serde(deserialize_with = "name")]
    pub id: String,
    pub label: String,
    /// Absent: the script's own.
    pub does: Option<Ready>,
    /// Whether it is safe to accept while the panel is drawing.
    pub repeat: bool,
}

/// An action that needs no script.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ready {
    SwitchView,
    NextPage,
    PreviousPage,
    Refresh,
    /// Removes the text of the input.
    Clear,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let manifest: Manifest = toml::from_str(text).map_err(|error| explain(error, text))?;
        manifest.check()?;
        Ok(manifest)
    }

    pub fn category(&self) -> Category {
        self.category.unwrap_or_default()
    }

    /// The view to begin with at this time of day: that of `later`, that of the screen or the
    /// plugin's first. None: the plugin has no views.
    pub fn first_view<'a>(&'a self, screen: &'a Screen, local: Time) -> Option<&'a str> {
        let is_ticked = |key: &String| self.settings_with(&screen.settings)[key] == true;
        let later = self
            .later
            .as_ref()
            .filter(|later| later.from <= local && later.setting.as_ref().is_none_or(is_ticked));
        let own = screen.view.as_ref();
        let own = own.filter(|view| self.views.contains(view));
        let view = later.map(|later| &later.view).or(own);
        view.or(self.views.first()).map(String::as_str)
    }

    /// The view that follows; the first one after the last.
    pub fn view_after(&self, view: Option<&str>) -> Option<&str> {
        let mut views = self.views.iter().map(String::as_str);
        let first = views.clone().next();
        views.find(|name| Some(*name) == view);
        views.next().or(first)
    }

    /// The scripts that ask, by their sources.
    pub fn loads(&self) -> impl Iterator<Item = &Load> {
        self.sources.iter().filter_map(Source::load)
    }

    /// Whether anything of it is a program.
    pub fn has_code(&self) -> bool {
        self.script.is_some() || self.loads().next().is_some()
    }

    /// Of all its scripts the names, each once.
    pub fn code_files(&self) -> Vec<&str> {
        let loads = self.loads().map(|load| load.file.as_str());
        let mut files: Vec<_> = self.script.as_deref().into_iter().chain(loads).collect();
        files.sort_unstable();
        files.dedup();
        files
    }

    /// The secrets that it has, by their keys.
    pub fn secrets(&self) -> impl Iterator<Item = &Setting> {
        let settings = self.settings.iter();
        settings.filter(|setting| setting.kind == SettingKind::Secret)
    }

    /// Every setting that the plugin declares: the chosen value if it fits the type, else the
    /// default. Never a secret.
    pub fn settings_with(&self, chosen: &Map) -> Map {
        let settings = self.settings.iter();
        settings
            .filter(|setting| setting.kind != SettingKind::Secret)
            .map(|setting| {
                let value = chosen.get(&setting.key);
                let value = value.filter(|value| setting.fits(value));
                let value = value.unwrap_or(&setting.default);
                (setting.key.clone(), setting.tidy(value))
            })
            .collect()
    }

    /// The settings of the type `calendar` with the names in them. No name means all calendars.
    pub fn calendars(&self, chosen: &Map) -> Vec<(String, Vec<String>)> {
        let mut values = self.settings_with(chosen);
        let settings = self.settings.iter();
        let settings = settings.filter(|setting| setting.kind == SettingKind::Calendar);
        settings
            .map(|Setting { key, .. }| {
                let names = values.remove(key).unwrap_or_default();
                let names = serde_json::from_value(names).expect("the value fits its type");
                (key.clone(), names)
            })
            .collect()
    }

    /// Why `settings_with` would ignore some of the chosen values.
    pub fn misfits(&self, chosen: &Map) -> Vec<String> {
        let explain = |(key, value): (&String, &Value)| {
            let setting = self.settings.iter().find(|setting| setting.key == *key);
            let Some(setting) = setting else {
                return Some(format!("there is no setting `{key}`"));
            };
            let expected = match setting.kind {
                SettingKind::Bool => "true or false",
                SettingKind::Text => "a text",
                SettingKind::Date => "a date like `2027-06-19`",
                SettingKind::Calendar => "a list of calendars",
                SettingKind::Choice => &format!("one of `{}`", setting.options.join("`, `")),
                SettingKind::Address => "an address like `https://example.com/feed`",
                SettingKind::Secret => {
                    "a setting like others: leave it out of a sample, and in a list write it under \
                     `secrets`"
                }
            };
            (!setting.fits(value)).then(|| format!("the setting `{key}` is not {expected}"))
        };
        chosen.iter().filter_map(explain).collect()
    }

    /// The one that is named is a choice or a box and always there, so that nobody has to follow a chain.
    fn check_needs(&self, setting: &Setting) -> Result<(), String> {
        let Some(Needs::Setting { key, values }) = &setting.needs else {
            return Ok(());
        };
        let explain = |problem: String| Err(format!("setting `{}`: {problem}", setting.key));
        let named = key.escape_debug();
        let choices = [SettingKind::Choice, SettingKind::Bool];
        let mut settings = self.settings.iter();
        let other = settings.find(|its| its.key == *key && choices.contains(&its.kind));
        match other {
            None => explain(format!("it needs a choice or a box `{named}`")),
            Some(other) if other.needs.is_some() => {
                explain(format!("it needs `{named}`, which has `needs` itself"))
            }
            Some(other) => match values.iter().find(|value| !other.fits(value)) {
                Some(value) => explain(format!("`{named}` is never {value}")),
                None => Ok(()),
            },
        }
    }

    /// Checks what concerns more than one value.
    fn check(&self) -> Result<(), String> {
        for (count, most, what) in [
            (self.settings.len(), MOST_SETTINGS, "settings"),
            (self.sources.len(), MOST_SOURCES, "sources"),
            (self.sites.len(), MOST_SITES, "sites"),
        ] {
            if count > most {
                return Err(format!("{count} {what}, at most {most} are possible"));
            }
        }
        for setting in &self.settings {
            setting.check()?;
            // The page would not say that the plugin learns their names.
            if setting.kind == SettingKind::Calendar && !self.uses.contains(&Shared::Calendars) {
                let key = &setting.key;
                return Err(format!("setting `{key}`: `uses` does not name `calendars`"));
            }
            self.check_needs(setting)?;
        }
        if self.uses.contains(&Shared::Air) && !self.uses.contains(&Shared::Weather) {
            return Err("`uses`: `air` comes only with `weather`".to_owned());
        }
        let scripted = self.actions.iter().find(|action| action.does.is_none());
        if let (Some(action), None) = (scripted, &self.script) {
            return Err(format!("action `{}` needs a script", action.id));
        }
        let mut actions = self.actions.iter();
        let switch = actions.find(|action| action.does == Some(Ready::SwitchView));
        if let (Some(action), 0..=1) = (switch, self.views.len()) {
            return Err(format!("action `{}` needs two views to switch", action.id));
        }
        if let Some(Later { view, setting, .. }) = &self.later {
            match self.views.iter().position(|name| name == view) {
                None => return Err(format!("later: there is no view `{}`", view.escape_debug())),
                Some(0) => return Err(format!("later: `{view}` is the first view anyway")),
                Some(_) => {}
            }
            let mut boxes = self.settings.iter();
            let mut is_box =
                |key: &String| boxes.any(|its| its.key == *key && its.kind == SettingKind::Bool);
            if let Some(key) = setting.as_ref().filter(|key| !is_box(key)) {
                return Err(format!("later: there is no box `{}`", key.escape_debug()));
            }
        }
        self.check_inputs()?;
        self.check_photos()?;
        for source in &self.sources {
            self.check_source(source)
                .map_err(|problem| format!("source `{}`: {problem}", source.name))?;
        }
        self.check_loads()?;
        unique("look", self.looks.iter().flatten())?;
        unique("view", self.views.iter())?;
        unique("setting", self.settings.iter().map(|setting| &setting.key))?;
        unique("source", self.sources.iter().map(|source| &source.name))?;
        unique("action", self.actions.iter().map(|action| &action.id))
    }

    fn check_inputs(&self) -> Result<(), String> {
        if let [_, second, ..] = &self.inputs[..] {
            return Err(format!("input `{}`: there can be only one", second.key));
        }
        let input = self.inputs.first();
        if let Some(input) = input {
            let explain = |problem| Err(format!("input `{}`: {problem}", input.key));
            if input.key == FITS {
                return explain("the choices for photos have this name".to_owned());
            }
            if let Some(key) = &input.takes_over {
                if input.kind != InputKind::Text {
                    return explain("only a text takes over".to_owned());
                }
                let mut settings = self.settings.iter();
                if !settings.any(|its| its.key == *key && its.kind == SettingKind::Bool) {
                    return explain(format!("there is no box `{}`", key.escape_debug()));
                }
            }
        }
        let has_text = input.is_some_and(|input| input.kind == InputKind::Text);
        let mut clears = self.actions.iter();
        match clears.find(|action| action.does == Some(Ready::Clear)) {
            Some(Action { id, .. }) if !has_text => {
                Err(format!("action `{id}` needs an input of the type text"))
            }
            // A second press would remove a message that nobody has read.
            Some(Action { id, repeat, .. }) if *repeat => {
                Err(format!("action `{id}` clears and cannot repeat"))
            }
            _ => Ok(()),
        }
    }

    fn check_photos(&self) -> Result<(), String> {
        let Some(PhotoKeys { every, profile }) = &self.photos else {
            return Ok(());
        };
        if !self.uses.contains(&Shared::Photos) {
            return Err("photos: `uses` does not name them".to_owned());
        }
        for (key, known) in [(every, &EVERY[..]), (profile, &Profile::NAMES[..])] {
            let Some(key) = key else {
                continue;
            };
            let setting = self.settings.iter().find(|setting| setting.key == *key);
            let options = setting.filter(|setting| setting.kind == SettingKind::Choice);
            let options = options.map(|setting| setting.options.iter().map(String::as_str));
            if !options.is_some_and(|mut options| options.all(|option| known.contains(&option))) {
                return Err(format!(
                    "photos: `{}` is no choice out of `{}`",
                    key.escape_debug(),
                    known.join("`, `")
                ));
            }
        }
        Ok(())
    }

    /// Everything that says whom scripts may ask needs one that does.
    fn check_loads(&self) -> Result<(), String> {
        if self.loads().next().is_some() {
            return Ok(());
        }
        if !self.sites.is_empty() {
            return Err("`sites` are for a source with `load`, and there is none".to_owned());
        }
        let mut settings = self.settings.iter();
        match settings.find(|setting| setting.kind == SettingKind::Address) {
            Some(Setting { key, .. }) => Err(format!(
                "setting `{key}`: an address is for a source with `load`, and there is none"
            )),
            None => Ok(()),
        }
    }

    fn check_source(&self, source: &Source) -> Result<(), String> {
        // Templates see both kinds of data side by side.
        if serde_json::from_value::<Shared>(source.name.as_str().into()).is_ok() {
            return Err("shared data has this name".to_owned());
        }
        let address = match &source.from {
            Origin::Address(address) => address,
            Origin::Script(Load { file, .. }) => {
                return match file.ends_with(".js") || file.ends_with(".py") {
                    true => Ok(()),
                    false => Err(format!("`{file}` ends neither with .js nor with .py")),
                };
            }
        };
        let find = |key: &str| self.settings.iter().find(|setting| setting.key == key);
        address.fill_url(|_, key| match find(key) {
            Some(Setting {
                kind: SettingKind::Calendar,
                ..
            }) => Err(format!(
                "`{key}` has names of calendars, which go to nobody"
            )),
            Some(Setting {
                kind: SettingKind::Address,
                ..
            }) => Err(format!(
                "`{key}` is a whole address, which only a script can ask, see `load`"
            )),
            // The source would be asked all the same, and wait for a field that the page hides.
            Some(Setting {
                needs: Some(Needs::Setting { .. }),
                ..
            }) => Err(format!(
                "`{key}` needs another setting, so only a script can ask with it, see `load`"
            )),
            None if !OF_PANEL.contains(&key) => Err(format!(
                "its address needs a setting `{}`",
                key.escape_debug()
            )),
            _ => Ok(String::new()),
        })?;
        match host_of(&address.url)? {
            Host::Fixed(host) if address.url.starts_with("http://") && !is_home(host) => Err(
                "with http:// only a device in the home network can be asked, other sites need \
                 https://"
                    .to_owned(),
            ),
            Host::Fixed(_) => Ok(()),
            // An author could otherwise propose a device that nobody has chosen.
            Host::Typed(key) => match find(key) {
                Some(Setting {
                    kind: SettingKind::Text,
                    default,
                    needs: None,
                    ..
                }) if default == "" => Ok(()),
                _ => Err(format!(
                    "the host is a setting, so `{key}` has to be a text with an empty default and \
                     without `needs`: a person types it"
                )),
            },
        }
    }
}

/// What a plugin has out of `later` although it does not ask for an Inkberry that knows it. `text`
/// is its manifest, `has` tells whether its folder has a file.
pub fn came_later<'a>(
    text: &str,
    has: impl Fn(&str) -> bool,
    later: &'a [(&'a str, Version)],
) -> Vec<&'a (&'a str, Version)> {
    let manifest = toml::from_str::<toml::Value>(text);
    let needs = Head::read(text).ok().and_then(|head| head.inkberry);
    let is_used = |name: &str| match name.strip_prefix('/') {
        Some(file) => has(file),
        None => manifest.as_ref().is_ok_and(|all| has_key(all, name)),
    };
    let later = later.iter();
    later
        .filter(|(name, version)| needs.is_none_or(|needs| needs < *version) && is_used(name))
        .collect()
}

/// `key` can have a value behind it, like `settings.type=secret` or `script=*.py`, and `settings.needs.*`
/// is one that is a table. Of a list of words, like `uses=air`, one is enough.
fn has_key(all: &toml::Value, key: &str) -> bool {
    match key.split_once('=') {
        Some((key, value)) => holds(all, key, Some(value)),
        None => holds(all, key, None),
    }
}

/// Of a list, one that has it is enough.
fn holds(value: &toml::Value, key: &str, wanted: Option<&str>) -> bool {
    if let toml::Value::Array(all) = value {
        return all.iter().any(|value| holds(value, key, wanted));
    }
    match key.split_once('.') {
        Some((table, key)) => {
            let table = value.get(table);
            if key == "*" {
                return table.is_some_and(toml::Value::is_table);
            }
            table.is_some_and(|value| holds(value, key, wanted))
        }
        None => {
            let is_wanted = |value: &toml::Value, its: &str| {
                let is_it = |value: &str| match its.strip_prefix('*') {
                    Some(end) => value.ends_with(end),
                    None => value == its,
                };
                value.as_str().is_some_and(is_it)
            };
            value.get(key).is_some_and(|value| match (wanted, value) {
                (None, _) => true,
                (Some(its), toml::Value::Array(all)) => {
                    all.iter().any(|value| is_wanted(value, its))
                }
                (Some(its), value) => is_wanted(value, its),
            })
        }
    }
}

/// Names the line but does not quote it, as TOML's own message would. The message can still hold
/// the wrong value itself, so this is not enough for a file with secrets.
pub(crate) fn explain(mut error: toml::de::Error, text: &str) -> String {
    error.set_input(None);
    let message = error.to_string().trim_end().replace('\n', ", ");
    let message = message.replace(char::is_control, "");
    let Some(span) = error.span() else {
        return message;
    };
    let before = text.bytes().take(span.start);
    let line = 1 + before.filter(|&byte| byte == b'\n').count();
    format!("line {line}: {message}")
}

/// The rule for ids and all other names in a manifest.
pub fn check_name(name: &str) -> Result<(), String> {
    let allowed = |byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_');
    if (1..=32).contains(&name.len()) && name.bytes().all(allowed) {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not made of 1 to 32 of a-z, 0-9, - and _"
        ))
    }
}

fn unique<'a>(what: &str, names: impl Iterator<Item = &'a String>) -> Result<(), String> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(format!("two {what}s are called `{name}`"));
        }
    }
    Ok(())
}

// These run while TOML is read, so that its error knows the line.

fn yes() -> bool {
    true
}

fn name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    checked_name(String::deserialize(deserializer)?)
}

fn names<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    names.into_iter().map(checked_name).collect()
}

fn some_names<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<String>>, D::Error> {
    names(deserializer).map(Some)
}

fn checked_name<E: Error>(name: String) -> Result<String, E> {
    check_name(&name).map_err(E::custom)?;
    Ok(name)
}

fn api<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    match any_api(deserializer)? {
        api @ 0..=FORMAT => Ok(api),
        api => Err(D::Error::custom(format!(
            "{api} is not supported, at most {FORMAT}"
        ))),
    }
}

/// A number that is too large for us is that of a newer format all the same.
fn any_api<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let api = u64::deserialize(deserializer)?;
    Ok(api.try_into().unwrap_or(u32::MAX))
}

fn version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Version>, D::Error> {
    named_version(deserializer, "version")
}

fn any_version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Version>, D::Error> {
    let version = Value::deserialize(deserializer)?;
    Ok(version.as_str().and_then(|text| text.parse().ok()))
}

fn inkberry<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Version>, D::Error> {
    named_version(deserializer, "inkberry")
}

fn named_version<'de, D: Deserializer<'de>>(
    deserializer: D,
    key: &str,
) -> Result<Option<Version>, D::Error> {
    let version = String::deserialize(deserializer)?.parse();
    let version = version.map_err(|error| D::Error::custom(format!("{key}: {error}")));
    version.map(Some)
}

fn author<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    match name.trim().is_empty() || name.contains(char::is_control) {
        true => Err(D::Error::custom("author: not a name on one line")),
        false => Ok(Some(name)),
    }
}

fn licence<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b" .-+()".contains(&byte);
    let is_short = name.len() <= LONGEST_LICENCE && name.bytes().all(is_allowed);
    match is_short && !name.trim().is_empty() {
        true => Ok(Some(name)),
        false => Err(D::Error::custom(format!(
            "licence: not a name like MIT with at most {LONGEST_LICENCE} letters"
        ))),
    }
}

fn file_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = String::deserialize(deserializer)?;
    if Path::new(&name).file_name() == Some(OsStr::new(&name)) {
        Ok(Some(name))
    } else {
        Err(D::Error::custom(format!(
            "`{name}` is not the name of a file in the plugin's folder"
        )))
    }
}

fn some_address<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let url = visible(deserializer)?;
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(Some(url))
    } else {
        Err(D::Error::custom(
            "the address does not start with https:// or http://",
        ))
    }
}

/// An address that people see as it is: pages and terminals show what an author has written, and other
/// signs could hide a part of it or turn it around.
fn visible<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let url = String::deserialize(deserializer)?;
    let mut parts = url.split("{{").flat_map(|part| part.split("}}"));
    // Around the name of a setting there can be a space.
    let is_visible = |part: &str| part.trim_matches(' ').bytes().all(|b| b.is_ascii_graphic());
    match url.len() <= LONGEST_ADDRESS && parts.all(is_visible) {
        true => Ok(url),
        false => Err(D::Error::custom(format!(
            "the address has more than {LONGEST_ADDRESS} letters, or others than a-z, 0-9 and the \
             usual signs: write them with %"
        ))),
    }
}

fn https<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let url = visible(deserializer)?;
    match url.starts_with("https://") {
        true => Ok(url),
        false => Err(D::Error::custom("the address does not start with https://")),
    }
}

fn some_https<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    https(deserializer).map(Some)
}

/// The pages show its host, so it has to be a plain one.
fn homepage<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    plain_page(deserializer, "homepage")
}

fn link<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    plain_page(deserializer, "link")
}

fn plain_page<'de, D: Deserializer<'de>>(
    deserializer: D,
    key: &str,
) -> Result<Option<String>, D::Error> {
    let url = https(deserializer)?;
    match host_of(&url) {
        Ok(Host::Fixed(_)) => Ok(Some(url)),
        Ok(Host::Typed(_)) => Err(D::Error::custom(format!("{key}: it has no settings"))),
        Err(error) => Err(D::Error::custom(format!("{key}: {error}"))),
    }
}

fn minutes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let time = String::deserialize(deserializer)?;
    parse_minutes(&time).ok_or_else(|| {
        D::Error::custom(format!(
            "`{time}` is not a time from 1 minute to 7 days like 30m, 6h or 1d"
        ))
    })
}

fn parse_minutes(time: &str) -> Option<u32> {
    let (number, unit) = [("m", 1), ("h", 60), ("d", 24 * 60)]
        .into_iter()
        .find_map(|(suffix, unit)| Some((time.strip_suffix(suffix)?, unit)))?;
    let minutes = number.parse::<u32>().ok()?.checked_mul(unit)?;
    (1..=7 * 24 * 60).contains(&minutes).then_some(minutes)
}
