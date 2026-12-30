//! The manifest of a plugin, `plugin.toml`.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

use jiff::civil::Time;
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::Map;
use crate::data::Shared;
use crate::settings::Screen;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(deserialize_with = "name")]
    pub id: String,
    #[serde(deserialize_with = "api")]
    pub api: u32,
    pub name: String,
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
    #[serde(default)]
    pub sources: Vec<Source>,
    pub credit: Option<Credit>,
    #[serde(default, rename = "action")]
    pub actions: Vec<Action>,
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
    pub default: Value,
    /// Without it the setting is not shown.
    pub needs: Option<Ability>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingKind {
    Bool,
    Text,
    /// One of the options.
    Choice,
    /// The names of some of the user's calendars; none means all.
    Calendar,
}

/// What a panel may be able to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ability {
    Color,
}

impl Setting {
    fn fits(&self, value: &Value) -> bool {
        match self.kind {
            SettingKind::Bool => value.is_boolean(),
            SettingKind::Text => value.is_string(),
            SettingKind::Choice => self.options.iter().any(|option| value == option),
            SettingKind::Calendar => match value {
                Value::Array(names) => names.iter().all(Value::is_string),
                _ => value.is_string(),
            },
        }
    }

    /// The value as templates see it. A single calendar was once a text.
    fn tidy(&self, value: &Value) -> Value {
        match (self.kind, value.as_str()) {
            (SettingKind::Calendar, Some("")) => json!([]),
            (SettingKind::Calendar, Some(name)) => json!([name]),
            _ => value.clone(),
        }
    }

    /// Checks what concerns more than one value.
    fn check(&self) -> Result<(), String> {
        let explain = |problem| Err(format!("setting `{}`: {problem}", self.key));
        match (self.kind, self.options.is_empty()) {
            (SettingKind::Choice, true) => return explain("a choice needs options"),
            (SettingKind::Bool | SettingKind::Text | SettingKind::Calendar, false) => {
                return explain("only a choice has options");
            }
            _ => {}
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

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    #[serde(deserialize_with = "name")]
    pub name: String,
    /// `{{key}}` in it stands for a setting.
    #[serde(deserialize_with = "address")]
    pub url: String,
    pub format: Format,
    #[serde(rename = "every", deserialize_with = "minutes")]
    pub every_minutes: u32,
}

impl Source {
    /// The address with a value in the place of each `{{key}}`. `value` gets the address up to
    /// there and the key.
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
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let manifest: Manifest = toml::from_str(text).map_err(|error| explain(error, text))?;
        manifest.check()?;
        Ok(manifest)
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

    /// Every setting that the plugin declares: the chosen value if it fits the type, else the
    /// default.
    pub fn settings_with(&self, chosen: &Map) -> Map {
        let settings = self.settings.iter();
        settings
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
                SettingKind::Calendar => "a list of calendars",
                SettingKind::Choice => &format!("one of `{}`", setting.options.join("`, `")),
            };
            (!setting.fits(value)).then(|| format!("the setting `{key}` is not {expected}"))
        };
        chosen.iter().filter_map(explain).collect()
    }

    /// Checks what concerns more than one value.
    fn check(&self) -> Result<(), String> {
        for setting in &self.settings {
            setting.check()?;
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
        for source in &self.sources {
            self.check_source(source)
                .map_err(|problem| format!("source `{}`: {problem}", source.name))?;
        }
        unique("look", self.looks.iter().flatten())?;
        unique("view", self.views.iter())?;
        unique("setting", self.settings.iter().map(|setting| &setting.key))?;
        unique("source", self.sources.iter().map(|source| &source.name))?;
        unique("action", self.actions.iter().map(|action| &action.id))
    }

    fn check_source(&self, source: &Source) -> Result<(), String> {
        // Templates see both kinds of data side by side.
        if serde_json::from_value::<Shared>(source.name.as_str().into()).is_ok() {
            return Err("shared data has this name".to_owned());
        }
        let known = |key: &str| self.settings.iter().any(|setting| setting.key == key);
        let filled = source.fill_url(|_, key| match known(key) {
            true => Ok(String::new()),
            false => Err(format!(
                "its address needs a setting `{}`",
                key.escape_debug()
            )),
        });
        filled.map(drop)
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
    match u32::deserialize(deserializer)? {
        0 => Ok(0),
        api => Err(D::Error::custom(format!("{api} is not supported, only 0"))),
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

fn address<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let url = String::deserialize(deserializer)?;
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(url)
    } else {
        Err(D::Error::custom(
            "the address does not start with https:// or http://",
        ))
    }
}

fn https<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let url = String::deserialize(deserializer)?;
    match url.starts_with("https://") {
        true => Ok(url),
        false => Err(D::Error::custom("the address does not start with https://")),
    }
}

fn some_https<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    https(deserializer).map(Some)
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
