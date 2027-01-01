//! What the user chose.

use std::collections::{BTreeMap, HashSet};
use std::ops::Not;
use std::str::FromStr;
use std::{fmt, iter};

use jiff::civil::{Date, Time};
use serde::de::{Deserializer, Error, Unexpected};
use serde::{Deserialize, Serialize, Serializer};
use toml::de::{DeTable, DeValue, ValueDeserializer};
use toml::{Table, Value};

use crate::Map;
use crate::data::{Place, Shared};
use crate::i18n::Locale;
use crate::manifest::Manifest;

/// As long as nobody has chosen, and for a plugin that says nothing about looks.
pub(crate) const FIRST_LOOK: &str = "calendar";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// None: not chosen yet. `language` gives the one to use.
    pub lang: Option<String>,
    /// Like "DE"; comes with the place.
    pub region: Option<String>,
    pub imperial: bool,
    /// Whether the clock counts to 12 and not to 24.
    pub twelve_hours: bool,
    pub place: Option<Place>,
    /// That of the phone, which counts only without a place.
    pub time_zone: Option<String>,
    /// 0 is off.
    pub change_every_minutes: u32,
    /// How long a screen chosen by hand stays; 0 is until another choice.
    pub by_hand_minutes: u32,
    /// Whether presses use the fast mode of a panel that has one.
    pub fast: bool,
    /// Whether the light of a panel that has one may go on.
    pub light: bool,
    /// Whether a line says what the buttons do.
    pub labels: bool,
    pub rotation: Turn,
    pub margins: Margins,
    /// By the button's name.
    pub buttons: BTreeMap<String, Role>,
    /// Each has at least one of the calendars.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
    pub calendars: Vec<Calendar>,
    pub screens: Vec<Screen>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            lang: None,
            region: None,
            imperial: false,
            twelve_hours: false,
            place: None,
            time_zone: None,
            change_every_minutes: 0,
            by_hand_minutes: 10,
            fast: true,
            light: true,
            labels: true,
            rotation: Turn::None,
            margins: Margins::default(),
            buttons: BTreeMap::new(),
            accounts: Vec::new(),
            calendars: Vec::new(),
            screens: Vec::new(),
        }
    }
}

impl Settings {
    /// For a list written by hand: an unknown key is a mistake. `themes` are the names that a theme
    /// can have.
    pub fn parse(text: &str, themes: &[&str]) -> Result<Settings, String> {
        let mut document = Document::parse(text, themes)?;
        match document.unknown.is_empty() {
            true => Ok(document.settings),
            false => Err(document.unknown.swap_remove(0)),
        }
    }

    /// Two screens, accounts or calendars with the same name could not be told apart.
    fn check_names(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut screens = self.screens.iter();
        if let Some(screen) = screens.find(|screen| !ids.insert(&screen.id)) {
            return Err(format!("two screens are called `{}`", screen.id));
        }
        let mut ids = HashSet::new();
        if !self.accounts.iter().all(|account| ids.insert(&account.id)) {
            return Err("two accounts have the same id".to_owned());
        }
        let mut names = HashSet::new();
        for Calendar { name, source } in &self.calendars {
            if !names.insert(name) {
                return Err(format!("two calendars are called `{name}`"));
            }
            if let Source::Account(its) = source
                && self.account(&its.id).is_none()
            {
                return Err(format!("the calendar `{name}` has no account"));
            }
        }
        Ok(())
    }

    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    pub fn calendar(&self, name: &str) -> Option<&Calendar> {
        let mut calendars = self.calendars.iter();
        calendars.find(|calendar| calendar.name == name)
    }

    /// None: neither the screen nor the panel has one.
    pub fn place_of<'a>(&'a self, screen: &'a Screen) -> Option<&'a Place> {
        screen.place.as_ref().or(self.place.as_ref())
    }

    /// The town of the panel as a text in which a script finds the right one of several with the same
    /// name, and not exactly where the panel is: "Portland, US (45.52, -122.68)".
    pub fn town(&self) -> Option<String> {
        let place = self.place.as_ref()?;
        let region = self.region.iter().map(|region| format!(", {region}"));
        Some(format!(
            "{}{} ({:.2}, {:.2})",
            place.name,
            region.collect::<String>(),
            place.latitude,
            place.longitude
        ))
    }

    /// English until the user chooses.
    pub fn language(&self) -> &str {
        self.lang.as_deref().unwrap_or("en")
    }

    /// The time is UTC as long as neither a place nor a phone has said where the board is.
    pub fn locale(&self) -> Locale {
        let place = self.place.as_ref();
        let zone = place.map(|place| &place.time_zone);
        let zone = zone.or(self.time_zone.as_ref());
        Locale {
            lang: self.language().to_owned(),
            region: self.region.clone(),
            time_zone: zone.map_or("UTC", String::as_str).to_owned(),
            imperial: self.imperial,
            twelve_hours: self.twelve_hours,
            place: self.place.clone(),
        }
    }

    /// With its own units and place, and in the time of this place; in that of the panel if the plugin uses
    /// calendars, or an appointment at ten would stand there at another hour.
    pub fn locale_of(&self, screen: &Screen, manifest: &Manifest) -> Locale {
        let place = screen.place.as_ref();
        let place = place.filter(|_| !manifest.uses.contains(&Shared::Calendars));
        let locale = self.locale();
        Locale {
            time_zone: place.map_or(locale.time_zone, |place| place.time_zone.clone()),
            imperial: screen.imperial.unwrap_or(locale.imperial),
            place: self.place_of(screen).cloned(),
            ..locale
        }
    }
}

/// How a screen looks: as the user chose if its plugin has that look, else like `calendar` if it
/// has that, else like its first. `known` are the looks of this program.
pub fn look<'a>(screen: &'a Screen, manifest: &'a Manifest, known: &[&'a str]) -> &'a str {
    let looks = manifest.looks.iter().flatten().map(String::as_str);
    let looks: Vec<_> = looks.filter(|look| known.contains(look)).collect();
    let chosen = screen.theme.as_deref().into_iter().chain([FIRST_LOOK]);
    let mut chosen = chosen.filter(|look| looks.contains(look));
    let first = looks.first().copied().unwrap_or(FIRST_LOOK);
    chosen.next().unwrap_or(first)
}

/// A settings file with the keys that this version does not know.
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub settings: Settings,
    /// In the order of the file, like `others`.
    unknown: Vec<String>,
    others: Vec<Other>,
}

/// A key that this version does not know.
#[derive(Clone, Debug)]
struct Other {
    /// Its place in the text.
    start: usize,
    path: Vec<Step>,
    value: Value,
}

#[derive(Clone, Debug)]
enum Step {
    Key(String),
    /// A screen or an account by its id or a calendar by its name, because they change places.
    Entry(&'static str, String),
}

impl Document {
    /// Errors name line and key, and never a value but what two screens or two calendars are called:
    /// it may be the link of a calendar. `themes` are the names that a theme can have.
    pub fn parse(text: &str, themes: &[&str]) -> Result<Document, String> {
        let explain = |error| explain(&error, text);
        let mut file = DeTable::parse(text).map_err(explain)?;
        let settings = Settings::deserialize(toml::Deserializer::from(file.clone()));
        let mut settings = settings.map_err(explain)?;
        settings.check_names()?;
        check_themes(file.get_ref(), text, themes)?;
        // Once there was one theme for all screens that had none of their own.
        if let Some(theme) = file.get_mut().remove("theme") {
            for screen in &mut settings.screens {
                let own = screen.theme.take();
                screen.theme = own.or(theme.get_ref().as_str().map(str::to_owned));
            }
        }
        let known = table(&settings)?;
        let mut others = Vec::new();
        find_others(file.get_ref(), &known, &[], &mut others).map_err(explain)?;
        others.sort_by_key(|other| other.start);
        let unknown = others.iter().map(|other| other.explain(text)).collect();
        Ok(Document {
            settings,
            unknown,
            others,
        })
    }

    /// Like "line 3: unknown key `screens.colour`".
    pub fn unknown(&self) -> &[String] {
        &self.unknown
    }

    /// Takes other settings. The unknown keys of a screen or calendar that is gone go with it: the
    /// next one of its name is another.
    pub fn replace(&mut self, settings: Settings) {
        let is_there = |step: &Step| match step {
            Step::Key(_) => true,
            Step::Entry("id", id) => {
                settings.account(id).is_some()
                    || settings.screens.iter().any(|screen| screen.id == *id)
            }
            Step::Entry(_, name) => settings.calendar(name).is_some(),
        };
        self.others.retain(|other| other.path.iter().all(is_there));
        self.settings = settings;
    }

    /// `settings` as they are now, and the unknown keys. An error if a screen holds what TOML
    /// cannot, like `null`.
    pub fn text(&self) -> Result<String, String> {
        let mut file = Value::Table(table(&self.settings)?);
        for other in &self.others {
            other.insert_into(&mut file);
        }
        let file = toml::to_string(&file).map_err(|error| error.to_string())?;
        Ok(format!(
            "# Written by Inkberry, which does not keep comments.\n{file}"
        ))
    }
}

impl Other {
    fn explain(&self, text: &str) -> String {
        let keys = self.path.iter().filter_map(|step| match step {
            Step::Key(key) => Some(key.as_str()),
            Step::Entry(..) => None,
        });
        let path = keys.collect::<Vec<_>>().join(".");
        let line = line(text, self.start);
        on_one_line(&format!("line {line}: unknown key `{path}`"))
    }

    /// Does nothing if the table, screen or calendar that it was in is gone.
    fn insert_into(&self, file: &mut Value) {
        let Some((Step::Key(key), parents)) = self.path.split_last() else {
            return;
        };
        let parent = parents.iter().try_fold(file, |value, step| match step {
            Step::Key(key) => value.get_mut(key),
            Step::Entry(key, name) => {
                let mut entries = value.as_array_mut()?.iter_mut();
                entries.find(|entry| entry.get(key).and_then(Value::as_str) == Some(name))
            }
        });
        if let Some(Value::Table(parent)) = parent {
            parent.insert(key.clone(), self.value.clone());
        }
    }
}

/// Looks at the file, which knows the lines, and not at the settings read from it.
fn check_themes(file: &DeTable, text: &str, themes: &[&str]) -> Result<(), String> {
    let screens = file
        .get("screens")
        .and_then(|list| list.get_ref().as_array());
    let screens = screens.into_iter().flatten();
    let screens =
        screens.filter_map(|screen| Some(("screens.theme", screen.get_ref().as_table()?)));
    let mut chosen = iter::once(("theme", file))
        .chain(screens)
        .filter_map(|(path, table)| Some((path, table.get("theme")?)));
    let is_unknown = |theme: &DeValue| theme.as_str().is_none_or(|name| !themes.contains(&name));
    match chosen.find(|(_, theme)| is_unknown(theme.get_ref())) {
        Some((path, theme)) => {
            let line = line(text, theme.span().start);
            let known = themes.join("`, `");
            Err(format!("line {line}: `{path}`: expected one of `{known}`"))
        }
        None => Ok(()),
    }
}

fn table(settings: &Settings) -> Result<Table, String> {
    Table::try_from(settings).map_err(|_| {
        "the settings of a screen hold a value that cannot be written".to_owned() // like `nan`
    })
}

/// Finds the keys of `file` that `known`, the same table without them, does not have.
fn find_others(
    file: &DeTable,
    known: &Table,
    path: &[Step],
    others: &mut Vec<Other>,
) -> Result<(), toml::de::Error> {
    let longer = |path: &[Step], step| [path, &[step]].concat();
    for (key, value) in file {
        let name = key.get_ref().as_ref();
        let path = longer(path, Step::Key(name.to_owned()));
        match (value.get_ref(), known.get(name)) {
            (_, None) => others.push(Other {
                start: key.span().start,
                path,
                value: Value::deserialize(ValueDeserializer::from(value.clone()))?,
            }),
            (DeValue::Table(file), Some(Value::Table(known))) => {
                find_others(file, known, &path, others)?;
            }
            (DeValue::Array(file), Some(Value::Array(known))) => {
                for (file, known) in file.iter().zip(known) {
                    let name = |key| Some((key, known.get(key)?.as_str()?));
                    if let (DeValue::Table(file), Value::Table(known)) = (file.get_ref(), known)
                        && let Some((key, name)) = name("id").or_else(|| name("name"))
                    {
                        let path = longer(&path, Step::Entry(key, name.to_owned()));
                        find_others(file, known, &path, others)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Never passes on TOML's own message, which can quote the value. Of the kinds listed here, what
/// follows the last "expected" is fixed text.
fn explain(error: &toml::de::Error, text: &str) -> String {
    const KINDS: [&str; 4] = [
        "invalid type",
        "invalid value",
        "invalid length",
        "unknown variant",
    ];
    let message = error.message();
    let all = error.to_string();
    let path = all.strip_prefix(message).map(str::trim); // "in `place.latitude`"
    let reason = match path.and_then(|path| path.strip_prefix("in ")) {
        None => "not valid TOML".to_owned(),
        Some(path) => {
            let reason = match message.rsplit_once(", expected ") {
                Some((_, expected)) if KINDS.iter().any(|kind| message.starts_with(kind)) => {
                    &format!("expected {expected}")
                }
                _ if message.starts_with("missing field") => message,
                _ => "cannot be used",
            };
            format!("{path}: {reason}")
        }
    };
    let line = error.span().map(|span| line(text, span.start));
    let line = line.map_or_else(String::new, |line| format!("line {line}: "));
    on_one_line(&(line + &reason))
}

fn line(text: &str, position: usize) -> usize {
    let before = text.bytes().take(position);
    1 + before.filter(|&byte| byte == b'\n').count()
}

/// The names of keys may hold anything.
fn on_one_line(message: &str) -> String {
    message.replace(char::is_control, "")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "WrittenCalendar", into = "WrittenCalendar")]
pub struct Calendar {
    /// Has 1 to 40 letters and differs from those of the others.
    pub name: String,
    pub source: Source,
}

/// Where the events of a calendar come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Link(Link),
    /// One of the calendars of an account.
    Account(Collection),
    /// The name of a file in the folder `calendars`, which the program has given it.
    File(String),
    Holidays(Holidays),
}

impl Source {
    pub fn link(&self) -> Option<&Link> {
        match self {
            Source::Link(link) => Some(link),
            _ => None,
        }
    }
}

/// A calendar as the file has it: with one of its sources.
#[derive(Clone, Serialize, Deserialize)]
struct WrittenCalendar {
    #[serde(deserialize_with = "calendar_name")]
    name: String,
    link: Option<Link>,
    account: Option<Collection>,
    #[serde(default, deserialize_with = "file_name")]
    file: Option<String>,
    holidays: Option<Holidays>,
}

impl TryFrom<WrittenCalendar> for Calendar {
    type Error = &'static str;

    fn try_from(its: WrittenCalendar) -> Result<Calendar, &'static str> {
        let source = match (its.link, its.account, its.file, its.holidays) {
            (Some(link), None, None, None) => Source::Link(link),
            (None, Some(collection), None, None) => Source::Account(collection),
            (None, None, Some(file), None) => Source::File(file),
            (None, None, None, Some(holidays)) => Source::Holidays(holidays),
            _ => return Err("not one source"),
        };
        Ok(Calendar {
            name: its.name,
            source,
        })
    }
}

impl From<Calendar> for WrittenCalendar {
    fn from(calendar: Calendar) -> WrittenCalendar {
        let mut its = WrittenCalendar {
            name: calendar.name,
            link: None,
            account: None,
            file: None,
            holidays: None,
        };
        match calendar.source {
            Source::Link(link) => its.link = Some(link),
            Source::Account(collection) => its.account = Some(collection),
            Source::File(file) => its.file = Some(file),
            Source::Holidays(holidays) => its.holidays = Some(holidays),
        }
        its
    }
}

/// A sign-in to a server with calendars (CalDAV). The password is here once, however many of its
/// calendars are connected.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    /// As a person has typed it. Only its site gets the password.
    pub address: Link,
    pub user: String,
    pub password: Secret,
    /// Like `Screen::trusted`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trusted: BTreeMap<String, Fingerprint>,
}

/// A calendar of an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    /// That of the account.
    pub id: String,
    pub address: Link,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holidays {
    /// Like "DE".
    pub country: String,
    /// Like "DE-BY". Without one only the days of the whole country count.
    pub region: Option<String>,
    /// Like "DE-MV-BBS": some have school holidays for each group of schools.
    pub group: Option<String>,
    /// Whether school holidays are wanted.
    #[serde(default)]
    pub school: bool,
}

/// It can lead to no other folder.
fn file_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let name = Option::<String>::deserialize(deserializer)?;
    let is_plain = |name: &String| {
        let stem = name.strip_suffix(".ics").unwrap_or_default();
        !stem.is_empty() && stem.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    match name.as_ref().is_none_or(is_plain) {
        true => Ok(name),
        false => Err(D::Error::invalid_value(
            Unexpected::Other("text"),
            &"the name of a file in the folder `calendars`",
        )),
    }
}

fn calendar_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let name = String::deserialize(deserializer)?;
    match name.chars().count() {
        1..=40 => Ok(name),
        length => Err(D::Error::invalid_length(length, &"1 to 40 letters")),
    }
}

/// The address of a calendar. Whoever has it can read the calendar, so it never prints itself.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Link(String);

impl Link {
    const EXPECTED: &str = "an address that begins with https, http or webcal";

    /// `webcal` means `https`. Looks no further than that: whether the rest is an address shows when
    /// it is fetched. An error does not repeat the text.
    pub fn new(text: &str) -> Result<Link, String> {
        let address = text.trim().split_once("://").and_then(|(scheme, rest)| {
            let scheme = match scheme.to_ascii_lowercase().as_str() {
                "https" | "webcal" => "https",
                "http" => "http",
                _ => return None,
            };
            Some(format!("{scheme}://{rest}"))
        });
        let address = address.ok_or_else(|| format!("not {}", Link::EXPECTED))?;
        Ok(Link(address))
    }

    pub fn url(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("…")
    }
}

impl<'de> Deserialize<'de> for Link {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Link, D::Error> {
        let text = String::deserialize(deserializer)?;
        Link::new(&text)
            .map_err(|_| D::Error::invalid_value(Unexpected::Other("text"), &Link::EXPECTED))
    }
}

/// A key or password that a plugin or an account needs for a service. It never prints itself, and nothing that draws
/// or shows gets it: only the request that needs it.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Secret(String);

impl Secret {
    const EXPECTED: &str = "a text of 1 to 2000 letters on one line";

    /// Without the spaces that come with copied text. An error does not repeat the text.
    pub fn new(text: &str) -> Result<Secret, String> {
        let text = text.trim();
        let is_right = (1..=2000).contains(&text.chars().count());
        match is_right && !text.contains(char::is_control) {
            true => Ok(Secret(text.to_owned())),
            false => Err(format!("not {}", Secret::EXPECTED)),
        }
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// Says that there is one, and not which.
    pub(crate) fn hidden() -> Secret {
        Secret("…".to_owned())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("…")
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Secret, D::Error> {
        let text = String::deserialize(deserializer)?;
        Secret::new(&text)
            .map_err(|_| D::Error::invalid_value(Unexpected::Other("text"), &Secret::EXPECTED))
    }
}

/// The SHA-256 of a certificate. It is written as devices show it: `AB:CD:…`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint(pub [u8; 32]);

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let pairs = self.0.iter().map(|byte| format!("{byte:02X}"));
        f.write_str(&pairs.collect::<Vec<_>>().join(":"))
    }
}

impl FromStr for Fingerprint {
    type Err = String;

    fn from_str(text: &str) -> Result<Fingerprint, String> {
        let byte = |pair: &str| {
            let is_pair = pair.len() == 2 && pair.bytes().all(|byte| byte.is_ascii_hexdigit());
            u8::from_str_radix(pair, 16).ok().filter(|_| is_pair)
        };
        let bytes: Option<Vec<u8>> = text.trim().split(':').map(byte).collect();
        let bytes = bytes.and_then(|bytes| bytes.try_into().ok());
        let wrong = || "not 32 pairs of 0-9 and A-F with `:` between them".to_owned();
        bytes.map(Fingerprint).ok_or_else(wrong)
    }
}

impl Serialize for Fingerprint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Fingerprint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Fingerprint, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(D::Error::custom)
    }
}

/// A plugin with its settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub id: String,
    pub plugin: String,
    /// At most 40 letters. Absent: that of the plugin.
    pub name: Option<String>,
    /// Absent: always.
    pub when: Option<Hours>,
    /// See `look`.
    pub theme: Option<String>,
    /// Which of the plugin's views comes first. Absent: the plugin's own first one.
    pub view: Option<String>,
    /// Absent: that of the panel.
    pub place: Option<Place>,
    /// Whether it has °F and miles. Absent: as at home.
    pub imperial: Option<bool>,
    /// On this day, in the time of the panel, the schedule passes over it. Any other day means
    /// nothing.
    pub rests_on: Option<Date>,
    /// The schedule always passes over it. `when` stays for the day when it comes back.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub out: bool,
    #[serde(default)]
    pub settings: Map,
    /// Those of the type `secret`, by their keys. They are never among `settings`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secrets: BTreeMap<String, Secret>,
    /// The certificates that devices at home have made themselves and a person has agreed to, by
    /// `host:port`. They belong to the typed address like the secrets, and go with them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trusted: BTreeMap<String, Fingerprint>,
}

/// From `from` up to `to`, past midnight if `to` is earlier, all day if they are equal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hours {
    /// Those on which it begins; none means every day.
    pub days: Vec<Weekday>,
    pub from: Time,
    pub to: Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// What a mat covers of the picture, in millimetres on each side as one sees it. `Panel` says how much
/// of it counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Margins {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

/// How far the panel hangs turned clockwise. In the file: `rotation = 90`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    None,
    Right,
    Half,
    Left,
}

impl Turn {
    /// Width and height after the turn, or before it.
    pub fn size(self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Turn::None | Turn::Half => (width, height),
            Turn::Right | Turn::Left => (height, width),
        }
    }

    fn degrees(self) -> i64 {
        match self {
            Turn::None => 0,
            Turn::Right => 90,
            Turn::Half => 180,
            Turn::Left => 270,
        }
    }
}

impl Serialize for Turn {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.degrees())
    }
}

impl<'de> Deserialize<'de> for Turn {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Turn, D::Error> {
        let degrees = i64::deserialize(deserializer)?;
        let mut turns = [Turn::None, Turn::Right, Turn::Half, Turn::Left].into_iter();
        let turn = turns.find(|turn| turn.degrees() == degrees);
        turn.ok_or_else(|| {
            D::Error::invalid_value(Unexpected::Signed(degrees), &"0, 90, 180 or 270")
        })
    }
}

/// What the user can give to every button but the first: `{ action = 1 }`, `{ screen = "id" }`,
/// `"refresh"`, `"nothing"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Counts from 1, the most important action first.
    Action(usize),
    /// By the screen's id.
    Screen(String),
    Refresh,
    Nothing,
}

#[cfg(test)]
mod tests {
    use jiff::civil::time;

    use super::*;

    fn read(text: &str) -> Settings {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn the_smallest_settings() {
        let expected = Settings {
            lang: None,
            region: None,
            imperial: false,
            twelve_hours: false,
            place: None,
            time_zone: None,
            change_every_minutes: 0,
            by_hand_minutes: 10,
            fast: true,
            light: true,
            labels: true,
            rotation: Turn::None,
            margins: Margins::default(),
            buttons: BTreeMap::new(),
            accounts: Vec::new(),
            calendars: Vec::new(),
            screens: Vec::new(),
        };
        assert_eq!(read(""), expected);

        let roles = "[buttons]\nB = \"refresh\"\nC = { action = 2 }\nD = { screen = \"x\" }";
        let expected = [
            ("B", Role::Refresh),
            ("C", Role::Action(2)),
            ("D", Role::Screen("x".to_owned())),
        ];
        let expected = expected.map(|(name, role)| (name.to_owned(), role));
        assert_eq!(read(roles).buttons, expected.into());
    }

    #[test]
    fn rotation_is_read() {
        for (degrees, turn) in [
            (0, Turn::None),
            (90, Turn::Right),
            (180, Turn::Half),
            (270, Turn::Left),
        ] {
            let line = format!("rotation = {degrees}\n");
            let settings = read(&line);
            assert_eq!(settings.rotation, turn);
            let written = toml::to_string(&settings).unwrap();
            assert!(written.contains(&line), "{written}");
        }
        for wrong in ["45", "-90", "360"] {
            let error = toml::from_str::<Settings>(&format!("rotation = {wrong}")).unwrap_err();
            let message = error.message();
            assert!(message.ends_with("expected 0, 90, 180 or 270"), "{message}");
        }
    }

    #[test]
    fn a_screen_may_have_hours() {
        let screen = "[[screens]]\nid = \"a\"\nplugin = \"card\"\n";
        let always = &read(screen).screens[0];
        assert_eq!((&always.when, always.settings.len()), (&None, 0));

        let hours = "when = { days = [\"mon\", \"sun\"], from = \"22:00\" }";
        let hours = read(&format!("{screen}{hours}")).screens[0].when.clone();
        let expected = Hours {
            days: vec![Weekday::Mon, Weekday::Sun],
            from: time(22, 0, 0, 0),
            to: time(0, 0, 0, 0),
        };
        assert_eq!(hours, Some(expected));
    }
}
