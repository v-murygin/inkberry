//! Changes of the settings, each as small as one form of a page.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::{mem, slice};

use jiff::civil::Date;
use serde_json::{Value, json};

use crate::Map;
use crate::app::Setup;
use crate::data::{Place, Shared};
use crate::home::{Host, host_of, is_home, whole};
use crate::i18n;
use crate::image::Palette;
use crate::manifest::{Ability, Manifest, Needs, Setting, SettingKind};
use crate::panel::Panel;
use crate::rights::Rights;
use crate::settings::{
    Account, Calendar, Collection, Fingerprint, Hours, Link, Margins, Role, Screen, Secret,
    Settings, Source, Turn,
};

const MOST_SCREENS: usize = 40;
pub const MOST_CALENDARS: usize = 20;
const LONGEST_TEXT: usize = 1000;
const LONGEST_NAME: usize = 40;
/// In minutes.
const LONGEST_TURN: u64 = 720;
const LONGEST_BY_HAND: u32 = 1440;
/// The plugins of the first list, as far as there are any.
const FIRST: [&str; 4] = ["today", "weather", "calendar", "tasks"];

/// One for each form. An `Option` that a form did not show is `None` and stays as it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Language {
        lang: String,
        imperial: Option<bool>,
        twelve_hours: Option<bool>,
    },
    /// The phone's, when the setup goes on without a place.
    Zone(String),
    Place {
        place: Place,
        /// None: not known.
        region: Option<String>,
    },
    Panel {
        rotation: Turn,
        fast: Option<bool>,
        light: Option<bool>,
        /// None also on a panel that is too small for any.
        margins: Option<Margins>,
    },
    Buttons {
        /// The role of every button that has one of its own.
        roles: BTreeMap<String, Role>,
        labels: bool,
    },
    Schedule {
        /// Every screen's id.
        order: Vec<String>,
        /// By their ids. None: always. A screen that is not named keeps its hours.
        when: BTreeMap<String, Option<Hours>>,
        /// 0: the first in the list whose time is now.
        change_every_minutes: u32,
        by_hand_minutes: u32,
    },
    /// The schedule passes over a screen for one day.
    Rest {
        id: String,
        /// None: it comes back today.
        day: Option<Date>,
    },
    /// The same until someone puts it back.
    Out {
        id: String,
        out: bool,
    },
    Screen {
        /// None: a new one at the end of the list.
        id: Option<String>,
        plugin: String,
        /// An empty one takes it away.
        name: Option<String>,
        view: Option<String>,
        out: Option<bool>,
        /// Some(None): always.
        when: Option<Option<Hours>>,
        theme: Option<String>,
        /// Some(None): that of the panel.
        place: Option<Option<Place>>,
        /// Some(None): as at home.
        imperial: Option<Option<bool>>,
        /// Those that the form shows.
        settings: Map,
        /// New ones by their keys; none takes one away. Those that are not named stay.
        secrets: BTreeMap<String, Option<Secret>>,
    },
    /// Somebody agrees to the certificate that a device at home has made itself.
    Trust {
        /// The screen that asks the device.
        id: String,
        /// `host:port`.
        site: String,
        fingerprint: Fingerprint,
    },
    Remove {
        id: String,
    },
    /// Fills the empty list after the setup.
    Start,
    Calendar {
        calendar: Calendar,
        /// A new source for the calendar with this name.
        replaces: bool,
        /// The ids of the screens that shall show the new one. Those that ask for only some
        /// calendars get its name too.
        shown_by: Vec<String>,
    },
    /// Signs in to a server with calendars, or anew to one that is there.
    Account {
        /// From `SignIn`. An empty id is a new account.
        account: Account,
        /// The names and addresses of all calendars that it has from now on.
        calendars: Vec<(String, Link)>,
        /// As above, for those that are new.
        shown_by: Vec<String>,
    },
    /// Also in the setting of every screen that names it.
    RenameCalendar {
        name: String,
        to: String,
    },
    /// Every screen of a plugin that is taken off the board, and their buttons.
    Uninstall {
        plugin: String,
    },
    /// Also out of those settings. A screen that showed only this one then shows none, not all.
    RemoveCalendar {
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub change: Change,
    /// What `Change::seen` gave when the form was made.
    pub seen: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Someone else has changed the same thing meanwhile.
    Changed,
    Wrong {
        /// Like `theme`, `days`, `days.weather`, `buttons.B` or `settings.text`.
        field: String,
        /// The key of a text: `unknown`, `no_address`, `too_long`, `too_many`, `out_of_range`, `no_day`,
        /// `no_name`, `taken`, `none`, `no_user`, `no_password`, `moved` or `first`, for the button that
        /// has no other role.
        reason: &'static str,
    },
    NotSaved(String),
    /// The board does not know the time yet.
    NoClock,
    /// The screen or the photo is no longer there.
    Gone,
}

fn wrong(field: impl Into<String>, reason: &'static str) -> Refusal {
    let field = field.into();
    Refusal::Wrong { field, reason }
}

fn check(is_right: bool, field: &str, reason: &'static str) -> Result<(), Refusal> {
    match is_right {
        true => Ok(()),
        false => Err(wrong(field, reason)),
    }
}

impl Change {
    /// A hash of what it changes, as it is now.
    pub fn seen(&self, settings: &Settings) -> u64 {
        let shown = |option: Option<bool>, now: bool| option.map(|_| now);
        // No form shows whether it rests or whom it trusts, and of a secret only whether it is there.
        let screen = |id: &String| {
            let screen = settings.screens.iter().find(|screen| screen.id == *id);
            screen.map(|screen| Screen {
                rests_on: None,
                secrets: {
                    let secrets = screen.secrets.keys();
                    secrets.map(|key| (key.clone(), Secret::hidden())).collect()
                },
                trusted: BTreeMap::new(),
                ..screen.clone()
            })
        };
        let thing = match self {
            Change::Language {
                imperial,
                twelve_hours,
                ..
            } => json!([
                settings.lang,
                shown(*imperial, settings.imperial),
                shown(*twelve_hours, settings.twelve_hours)
            ]),
            Change::Zone(_) => json!(settings.time_zone),
            Change::Place { .. } => json!(settings.place),
            Change::Panel {
                fast,
                light,
                margins,
                ..
            } => json!([
                settings.rotation,
                shown(*fast, settings.fast),
                shown(*light, settings.light),
                margins.map(|_| settings.margins)
            ]),
            Change::Buttons { .. } => json!([settings.buttons, settings.labels]),
            Change::Schedule { .. } => {
                let screens = settings.screens.iter();
                let screens: Vec<_> = screens.map(|its| (&its.id, &its.when)).collect();
                json!([
                    screens,
                    settings.change_every_minutes,
                    settings.by_hand_minutes
                ])
            }
            Change::Screen { id, .. } => json!(id.as_ref().and_then(screen)),
            Change::Remove { id } => json!(screen(id)),
            Change::Calendar { calendar, .. } => json!(settings.calendar(&calendar.name)),
            Change::Account { account, .. } => {
                let known = settings.account(&account.id);
                let calendars = settings.calendars.iter().filter(|its| its.is_of(account));
                json!([
                    known.map(|its| (&its.address, &its.user)),
                    calendars.collect::<Vec<_>>()
                ])
            }
            Change::RenameCalendar { name, .. } | Change::RemoveCalendar { name } => {
                json!(settings.calendar(name))
            }
            // Each says how things shall be, so the last one wins.
            Change::Rest { .. }
            | Change::Out { .. }
            | Change::Trust { .. }
            | Change::Start
            | Change::Uninstall { .. } => Value::Null,
        };
        let mut hasher = DefaultHasher::new();
        thing.to_string().hash(&mut hasher);
        hasher.finish()
    }

    /// The new settings, whatever the form has seen.
    fn make(self, setup: &Setup, langs: &[&str], themes: &[&str]) -> Result<Settings, Refusal> {
        let mut settings = setup.settings.clone();
        match self {
            Change::Language {
                lang,
                imperial,
                twelve_hours,
            } => {
                check(langs.contains(&lang.as_str()), "lang", "unknown")?;
                settings.lang = Some(lang);
                settings.imperial = imperial.unwrap_or(settings.imperial);
                settings.twelve_hours = twelve_hours.unwrap_or(settings.twelve_hours);
            }
            Change::Zone(zone) => {
                check_zone(&zone)?;
                settings.time_zone = Some(zone);
            }
            Change::Place { place, region } => {
                check_place(&place, region.as_deref())?;
                if settings.place.is_none() && region.as_deref() == Some("US") {
                    settings.imperial = true;
                }
                (settings.place, settings.region) = (Some(place), region);
            }
            Change::Panel {
                rotation,
                fast,
                light,
                margins,
            } => {
                if let Some(margins) = margins {
                    check_margins(&margins, setup.panel.most_margin)?;
                    settings.margins = margins;
                }
                settings.rotation = rotation;
                settings.fast = fast.unwrap_or(settings.fast);
                settings.light = light.unwrap_or(settings.light);
            }
            Change::Buttons { roles, labels } => {
                give_roles(&mut settings, roles, &setup.panel)?;
                settings.labels = labels;
            }
            Change::Schedule {
                order,
                when,
                change_every_minutes,
                by_hand_minutes,
            } => {
                sort(&mut settings.screens, &order)?;
                for (id, when) in when {
                    let when = tidy(when, &format!("days.{id}"))?;
                    find(&mut settings.screens, &id)?.when = when;
                }
                lift(&mut settings.screens, &setup.settings.screens);
                let shortest = setup.panel.min_interval.as_secs().div_ceil(60);
                let is_right = change_every_minutes == 0
                    || (shortest..=LONGEST_TURN).contains(&change_every_minutes.into());
                check(is_right, "change_every_minutes", "out_of_range")?;
                let is_right = by_hand_minutes <= LONGEST_BY_HAND;
                check(is_right, "by_hand_minutes", "out_of_range")?;
                settings.change_every_minutes = change_every_minutes;
                settings.by_hand_minutes = by_hand_minutes;
            }
            Change::Rest { id, day } => find(&mut settings.screens, &id)?.rests_on = day,
            Change::Out { id, out } => find(&mut settings.screens, &id)?.out = out,
            Change::Screen {
                id,
                plugin,
                name,
                view,
                out,
                when,
                theme,
                place,
                imperial,
                settings: values,
                secrets,
            } => {
                let screen = match id {
                    Some(id) => find(&mut settings.screens, &id)?,
                    None => add(&mut settings.screens, &plugin)?,
                };
                check(screen.plugin == plugin, "plugin", "unknown")?;
                let manifest = setup.plugins.get(&plugin);
                let manifest = manifest.ok_or_else(|| wrong("plugin", "unknown"))?;
                check_values(&values, manifest, &setup.panel)?;
                let old = screen.settings.clone();
                screen.settings.extend(values);
                // Otherwise whoever changes the address could send the secret to a site of their own.
                if leads_elsewhere(manifest, &old, &screen.settings) {
                    screen.secrets.clear();
                    screen.trusted.clear();
                }
                // In an older version of the plugin the key was a text.
                let is_secret = |key: &String| manifest.secrets().any(|its| its.key == *key);
                screen.settings.retain(|key, _| !is_secret(key));
                for (key, secret) in secrets {
                    let is_known = manifest.secrets().any(|setting| setting.key == key);
                    check(is_known, &format!("secret.{key}"), "unknown")?;
                    match secret {
                        Some(secret) => screen.secrets.insert(key, secret),
                        None => screen.secrets.remove(&key),
                    };
                }
                if let Some(name) = name {
                    let name = name.trim();
                    check(name.chars().count() <= LONGEST_NAME, "name", "too_long")?;
                    screen.name = (!name.is_empty()).then(|| name.to_owned());
                }
                if let Some(theme) = theme {
                    let mut looks = manifest.looks.iter().flatten();
                    let has_it = looks.any(|look| *look == theme);
                    let is_known = has_it && themes.contains(&theme.as_str());
                    check(is_known, "theme", "unknown")?;
                    screen.theme = Some(theme);
                }
                if let Some(when) = when {
                    screen.when = tidy(when, "days")?;
                }
                if let Some(place) = place {
                    if let Some(place) = &place {
                        let uses = |shared| manifest.uses.contains(&shared);
                        let has_use = uses(Shared::Weather) || uses(Shared::Place);
                        check(has_use, "place", "unknown")?;
                        check_place(place, None)?;
                    }
                    screen.place = place.filter(|place| settings.place.as_ref() != Some(place));
                }
                if let Some(imperial) = imperial {
                    let has_use = manifest.uses.contains(&Shared::Weather);
                    check(has_use || imperial.is_none(), "units", "unknown")?;
                    screen.imperial = imperial;
                }
                if let Some(view) = view {
                    check(manifest.views.contains(&view), "view", "unknown")?;
                    screen.view = Some(view);
                }
                screen.out = out.unwrap_or(screen.out);
                lift(&mut settings.screens, &setup.settings.screens);
            }
            Change::Trust {
                id,
                site,
                fingerprint,
            } => {
                let screen = find(&mut settings.screens, &id)?;
                screen.trusted.insert(site, fingerprint);
            }
            Change::Remove { id } => {
                settings.screens.retain(|screen| screen.id != id);
                let role = Role::Screen(id);
                settings.buttons.retain(|_, other| *other != role);
            }
            Change::Uninstall { plugin } => {
                let screens = &mut settings.screens;
                let gone = screens.extract_if(.., |screen| screen.plugin == plugin);
                let gone: Vec<_> = gone.map(|screen| Role::Screen(screen.id)).collect();
                settings.buttons.retain(|_, role| !gone.contains(role));
            }
            Change::Start if settings.screens.is_empty() => {
                let plugins = FIRST.into_iter();
                let mut plugins: Vec<_> = plugins
                    .filter_map(|plugin| setup.plugins.get_key_value(plugin))
                    .collect();
                if settings.place.is_none() {
                    // They have nothing to show yet.
                    plugins.sort_by_key(|(_, plugin)| plugin.uses.contains(&Shared::Weather));
                }
                for (plugin, _) in plugins {
                    add(&mut settings.screens, plugin)?;
                }
            }
            Change::Start => {}
            Change::Calendar {
                calendar,
                replaces: true,
                ..
            } => {
                find_calendar(&mut settings, &calendar.name)?.source = calendar.source;
                settings.drop_accounts();
            }
            Change::Calendar {
                calendar, shown_by, ..
            } => connect(&mut settings, &setup.plugins, calendar, &shown_by)?,
            Change::Account {
                mut account,
                calendars,
                shown_by,
            } => {
                check(!calendars.is_empty(), "calendar", "none")?;
                let mut accounts = settings.accounts.iter_mut();
                if account.id.is_empty() {
                    let mut ids = (1..).map(|number: usize| number.to_string());
                    let id = ids.find(|id| setup.settings.account(id).is_none());
                    account.id = id.expect("the list has an end");
                    settings.accounts.push(account.clone());
                } else {
                    let known = accounts.find(|its| its.id == account.id);
                    *known.ok_or(Refusal::Changed)? = account.clone();
                }
                let is_wanted =
                    |its: &Calendar| calendars.iter().any(|(name, _)| *name == its.name);
                let its_own = setup
                    .settings
                    .calendars
                    .iter()
                    .filter(|its| its.is_of(&account));
                for gone in its_own.filter(|its| !is_wanted(its)) {
                    disconnect(&mut settings, &setup.plugins, &gone.name);
                }
                for (name, address) in calendars {
                    let source = Source::Account(Collection {
                        id: account.id.clone(),
                        address,
                    });
                    let mut known = settings.calendars.iter_mut();
                    match known.find(|its| its.name == name && its.is_of(&account)) {
                        Some(known) => known.source = source,
                        None => {
                            let calendar = Calendar { name, source };
                            connect(&mut settings, &setup.plugins, calendar, &shown_by)?;
                        }
                    }
                }
            }
            Change::RenameCalendar { name, to } => {
                let mut others = settings.calendars.clone();
                others.retain(|calendar| calendar.name != name);
                let to = free_name(&others, &to, "to")?;
                find_calendar(&mut settings, &name)?.name.clone_from(&to);
                choose(&mut settings, &setup.plugins, |_, names| {
                    if let Some(place) = names.iter().position(|its| *its == name) {
                        names[place].clone_from(&to);
                    }
                });
            }
            Change::RemoveCalendar { name } => {
                disconnect(&mut settings, &setup.plugins, &name);
                settings.drop_accounts();
            }
        }
        Ok(settings)
    }
}

impl Edit {
    /// The new settings. `langs` and `themes` are the names that a language and a theme can have.
    pub fn apply(
        self,
        setup: &Setup,
        langs: &[&str],
        themes: &[&str],
    ) -> Result<Settings, Refusal> {
        let is_late = self.seen != self.change.seen(&setup.settings);
        match self.change.make(setup, langs, themes) {
            // Sent twice, or two people want the same.
            Ok(settings) if settings == setup.settings => Ok(settings),
            // Also instead of a wrong field, which may be wrong only because of the other change.
            _ if is_late => Err(Refusal::Changed),
            result => result,
        }
    }
}

/// What a person types to sign in to a server with calendars.
#[derive(Clone, Debug)]
pub struct SignIn {
    /// Of the account that is there already.
    pub id: Option<String>,
    pub address: String,
    pub user: String,
    /// None: the saved one.
    pub password: Option<Secret>,
}

impl SignIn {
    /// The account as it would be saved. The saved password and the trust in a certificate belong to
    /// the site that they were meant for: whoever changes the address could send the password to one
    /// of their own.
    pub fn account(self, settings: &Settings) -> Result<Account, Refusal> {
        let address = whole(&self.address).ok_or_else(|| wrong("address", "no_address"))?;
        // Nobody else may read the password on its way.
        let address = match (host_of(&address), address.strip_prefix("http://")) {
            (Ok(Host::Fixed(host)), Some(rest)) if !is_home(host) => format!("https://{rest}"),
            _ => address,
        };
        let user = self.user.trim();
        check(!user.is_empty(), "user", "no_user")?;
        check_text(user, "user")?;
        let is_same_site = |its: &Account| site_of(its.address.url()) == site_of(&address);
        let known = match &self.id {
            Some(id) => Some(settings.account(id).ok_or(Refusal::Gone)?),
            // Whoever signs in once more gets no second account.
            None => {
                let mut accounts = settings.accounts.iter();
                accounts.find(|its| its.user == user && is_same_site(its))
            }
        };
        let same = known.filter(|known| is_same_site(known));
        let password = self.password.or(same.map(|same| same.password.clone()));
        let missing = if known.is_some() {
            "moved"
        } else {
            "no_password"
        };
        Ok(Account {
            id: known.map(|known| known.id.clone()).unwrap_or_default(),
            address: Link::new(&address).map_err(|_| wrong("address", "no_address"))?,
            user: user.to_owned(),
            password: password.ok_or_else(|| wrong("secret.password", missing))?,
            trusted: same.map(|same| same.trusted.clone()).unwrap_or_default(),
        })
    }
}

impl Calendar {
    /// Whether it is one of this account.
    pub fn is_of(&self, account: &Account) -> bool {
        matches!(&self.source, Source::Account(its) if its.id == account.id)
    }
}

impl Settings {
    /// Without calendars an account has no use, and nobody would see that its password is still there.
    fn drop_accounts(&mut self) {
        let calendars = &self.calendars;
        self.accounts
            .retain(|account| calendars.iter().any(|its| its.is_of(account)));
    }
}

/// Adds a calendar. `shown_by` as in `Change::Calendar`.
fn connect(
    settings: &mut Settings,
    plugins: &BTreeMap<String, Arc<Manifest>>,
    mut calendar: Calendar,
    shown_by: &[String],
) -> Result<(), Refusal> {
    let calendars = &settings.calendars;
    calendar.name = free_name(calendars, &calendar.name, "name")?;
    check(calendars.len() < MOST_CALENDARS, "name", "too_many")?;
    let others: Vec<_> = calendars.iter().map(|its| its.name.clone()).collect();
    choose(settings, plugins, |id, names| {
        let shows_it = shown_by.iter().any(|screen| screen == id);
        if shows_it && !names.is_empty() {
            names.retain(|name| others.contains(name));
            names.push(calendar.name.clone());
        } else if !shows_it && names.is_empty() {
            names.clone_from(&others);
        }
    });
    settings.calendars.push(calendar);
    Ok(())
}

/// Takes a calendar away, also out of the settings. A screen that showed only this one then shows none.
fn disconnect(settings: &mut Settings, plugins: &BTreeMap<String, Arc<Manifest>>, name: &str) {
    settings.calendars.retain(|calendar| calendar.name != name);
    choose(settings, plugins, |_, names| {
        if names.iter().any(|its| *its != name) {
            names.retain(|its| *its != name);
        }
    });
}

fn find_calendar<'a>(settings: &'a mut Settings, name: &str) -> Result<&'a mut Calendar, Refusal> {
    let mut calendars = settings.calendars.iter_mut();
    let calendar = calendars.find(|calendar| calendar.name == name);
    calendar.ok_or(Refusal::Changed) // someone has disconnected it
}

/// The name without spaces around it, if none of these calendars has it.
fn free_name(others: &[Calendar], name: &str, field: &str) -> Result<String, Refusal> {
    let name = name.trim();
    check(!name.is_empty(), field, "no_name")?;
    check(name.chars().count() <= LONGEST_NAME, field, "too_long")?;
    let is_free = others.iter().all(|calendar| calendar.name != name);
    check(is_free, field, "taken")?;
    Ok(name.to_owned())
}

/// Changes the names in the settings of the type `calendar`, screen by screen. No name means all
/// calendars.
fn choose(
    settings: &mut Settings,
    plugins: &BTreeMap<String, Arc<Manifest>>,
    change: impl Fn(&str, &mut Vec<String>),
) {
    for screen in &mut settings.screens {
        let Some(manifest) = plugins.get(&screen.plugin) else {
            continue;
        };
        for (key, names) in manifest.calendars(&screen.settings) {
            let mut new = names.clone();
            change(&screen.id, &mut new);
            if new != names {
                screen.settings.insert(key, json!(new));
            }
        }
    }
}

fn check_zone(name: &str) -> Result<(), Refusal> {
    check(i18n::zone(name).is_ok(), "time_zone", "unknown")
}

fn check_margins(margins: &Margins, most: u32) -> Result<(), Refusal> {
    let Margins {
        top,
        right,
        bottom,
        left,
    } = *margins;
    for (side, margin) in [
        ("top", top),
        ("right", right),
        ("bottom", bottom),
        ("left", left),
    ] {
        check(margin <= most, &format!("margin.{side}"), "millimetres")?;
    }
    Ok(())
}

/// All seven days are kept as none, which means every day. So a form without any is refused before.
fn tidy(when: Option<Hours>, field: &str) -> Result<Option<Hours>, Refusal> {
    let Some(mut hours) = when else {
        return Ok(None);
    };
    check(!hours.days.is_empty(), field, "no_day")?;
    if hours.are_every_day() {
        hours.days.clear();
    }
    Ok(Some(hours))
}

/// Puts each screen that has got hours above the first one that is always on, or it would never
/// come. `before`: the screens as they were.
fn lift(screens: &mut [Screen], before: &[Screen]) {
    let has_hours = |screen: &Screen| screen.when.as_ref().is_some_and(|its| !its.are_always());
    let had_hours = |id: &str| {
        before
            .iter()
            .any(|screen| screen.id == id && has_hours(screen))
    };
    for place in 0..screens.len() {
        let screen = &screens[place];
        if !has_hours(screen) || had_hours(&screen.id) {
            continue;
        }
        if let Some(base) = screens[..place].iter().position(Screen::is_always_on) {
            screens[base..=place].rotate_right(1);
        }
    }
}

fn check_text(text: &str, field: &str) -> Result<(), Refusal> {
    check(text.chars().count() <= LONGEST_TEXT, field, "too_long")
}

fn check_place(place: &Place, region: Option<&str>) -> Result<(), Refusal> {
    check_text(&place.name, "place")?;
    let is_on_earth =
        (-90.0..=90.0).contains(&place.latitude) && (-180.0..=180.0).contains(&place.longitude);
    check(is_on_earth, "place", "out_of_range")?;
    check_zone(&place.time_zone)?;
    let is_code = |code: &str| code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase());
    check(region.is_none_or(is_code), "region", "unknown")
}

/// Leaves the roles of buttons that this panel does not have.
fn give_roles(
    settings: &mut Settings,
    roles: BTreeMap<String, Role>,
    panel: &Panel,
) -> Result<(), Refusal> {
    let free = panel.buttons.get(1..).unwrap_or_default();
    for (button, role) in &roles {
        let field = format!("buttons.{button}");
        check(panel.buttons.first() != Some(button), &field, "first")?;
        let exists = |id| settings.screens.iter().any(|screen| screen.id == id);
        let is_known = match role {
            Role::Action(number) => *number > 0,
            Role::Screen(id) => exists(id.as_str()),
            Role::Refresh | Role::Nothing => true,
        };
        check(free.contains(button) && is_known, &field, "unknown")?;
    }
    settings.buttons.retain(|button, _| !free.contains(button));
    settings.buttons.extend(roles);
    Ok(())
}

fn sort(screens: &mut Vec<Screen>, order: &[String]) -> Result<(), Refusal> {
    let mut rest = mem::take(screens);
    for id in order {
        let place = rest.iter().position(|screen| screen.id == *id);
        let place = place.ok_or_else(|| wrong("order", "unknown"))?;
        screens.push(rest.remove(place));
    }
    check(rest.is_empty(), "order", "unknown")
}

fn find<'a>(screens: &'a mut [Screen], id: &str) -> Result<&'a mut Screen, Refusal> {
    let mut screens = screens.iter_mut();
    let screen = screens.find(|screen| screen.id == id);
    screen.ok_or(Refusal::Changed) // someone has removed it
}

fn add<'a>(screens: &'a mut Vec<Screen>, plugin: &str) -> Result<&'a mut Screen, Refusal> {
    check(screens.len() < MOST_SCREENS, "plugin", "too_many")?;
    // `/plugins/add/…` is the address of the plugins that can be added, and a POST to
    // `/plugins/again` reads their folders.
    let is_free = |id: &String| {
        !["add", "again"].contains(&&**id) && screens.iter().all(|screen| screen.id != *id)
    };
    let later = (2..).map(|number| format!("{plugin}-{number}"));
    let mut ids = [plugin.to_owned()].into_iter().chain(later);
    let id = ids.find(is_free).expect("the list has an end");
    Ok(screens.push_mut(Screen {
        id,
        plugin: plugin.to_owned(),
        ..Screen::default()
    }))
}

/// Whether a host that a person types is another one now.
fn leads_elsewhere(manifest: &Manifest, old: &Map, new: &Map) -> bool {
    let rights = Rights::of(manifest);
    let mut keys = rights.home.iter().chain(&rights.sites);
    keys.any(|asks| {
        let Some(key) = &asks.host_from else {
            return false;
        };
        let site = |settings: &Map| {
            let typed = manifest.settings_with(settings).remove(key);
            site_of(typed.as_ref().and_then(Value::as_str).unwrap_or_default())
        };
        site(old) != site(new)
    })
}

/// Scheme, host and port of a typed address.
fn site_of(typed: &str) -> String {
    let typed = typed.trim().to_ascii_lowercase();
    let (scheme, rest) = typed.split_once("://").unwrap_or(("", &typed));
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    format!("{scheme}://{host}")
}

fn check_values(values: &Map, manifest: &Manifest, panel: &Panel) -> Result<(), Refusal> {
    for (key, value) in values {
        let field = format!("settings.{key}");
        let is_offered = offered(manifest, panel).any(|setting| setting.key == *key);
        let is_address = |its: &Setting| its.key == *key && its.kind == SettingKind::Address;
        let alone = Map::from_iter([(key.clone(), value.clone())]);
        let fits = manifest.misfits(&alone).is_empty();
        if !fits && manifest.settings.iter().any(is_address) {
            return Err(wrong(field, "no_address"));
        }
        check(is_offered && fits, &field, "unknown")?;
        let texts = value
            .as_array()
            .map_or(slice::from_ref(value), Vec::as_slice);
        for text in texts.iter().filter_map(Value::as_str) {
            check_text(text, &field)?;
        }
    }
    Ok(())
}

/// The settings of a plugin that this panel can use.
pub fn offered<'a>(manifest: &'a Manifest, panel: &Panel) -> impl Iterator<Item = &'a Setting> {
    let has_color = panel.palette != Palette::Mono;
    let settings = manifest.settings.iter();
    settings.filter(move |setting| match setting.needs {
        Some(Needs::Panel(Ability::Color)) => has_color,
        // The form holds it also while it does not apply, so that its value stays.
        Some(Needs::Setting { .. }) | None => true,
    })
}
