//! The pages of the plugins: the list, one of them, and what can be added. The page of one is made
//! from its manifest and knows no plugin by its id.

use inkberry_core::app::{Meaning, Missing, Page, Setup, missing};
use inkberry_core::buttons::{Press, meaning};
use inkberry_core::change::{Change, offered};
use inkberry_core::data::{Place, Shared};
use inkberry_core::home::is_home;
use inkberry_core::i18n::zone;
use inkberry_core::manifest::{
    Action, Help, InputKind, Manifest, Needs, Ready, Setting, SettingKind,
};
use inkberry_core::rights::Rights;
use inkberry_core::schedule::stretches;
use inkberry_core::settings::{Screen, Settings, look};
use jiff::ToSpan;
use minijinja::context;
use minijinja::value::{Serde, Value};
use serde_json::json;

use super::form::{self, Form};
use super::others::{self, Given};
use super::{Visit, start};
use crate::fetch::{Site, escape_all, for_script, unfilled};
use crate::plugins::{LONGEST_ABOUT, LONGEST_NAME, Plugin, cut, tidy, written, written_in};
use crate::problems::Kind;
use crate::run::screen_title;
use crate::themes;

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    ("plugins.html", include_str!("../../../pages/plugins.html")),
    ("plugin.html", include_str!("../../../pages/plugin.html")),
    ("added.html", include_str!("../../../pages/added.html")),
    ("never.html", include_str!("../../../pages/never.html")),
    ("town.html", include_str!("../../../pages/town.html")),
    ("trust.html", include_str!("../../../pages/trust.html")),
];

/// The page at `visit.path`, if it is one of these.
pub(super) fn page(visit: &Visit) -> Option<String> {
    let parts: Vec<_> = visit.path.split('/').collect();
    match parts[..] {
        ["plugins"] => Some(visit.plugins()),
        ["plugins", "add", plugin] => visit.one(&visit.unlisted(plugin)?),
        ["plugins", "add", plugin, "place"] => visit.town(&visit.unlisted(plugin)?),
        ["plugins", id, "added"] => visit.added(id),
        ["plugins", id, "place"] => visit.town(&visit.listed(id)?),
        ["plugins", id] => match visit.listed(id) {
            Some(its) => visit.one(&its),
            None => visit.without_plugin(id),
        },
        _ => None,
    }
}

/// A plugin whose page is open.
struct Its<'a> {
    plugin: &'a Plugin,
    /// As it is saved, or as it begins.
    screen: Screen,
    is_new: bool,
    /// How many of the list have the same plugin.
    count: usize,
    address: String,
}

impl Its<'_> {
    fn manifest(&self) -> &Manifest {
        &self.plugin.manifest
    }

    fn has_place(&self) -> bool {
        let uses = &self.manifest().uses;
        uses.contains(&Shared::Weather) || uses.contains(&Shared::Place)
    }

    fn has_units(&self) -> bool {
        self.manifest().uses.contains(&Shared::Weather)
    }
}

/// The fields that change a picture. A button can have the name of a plugin.
fn is_drawn(name: &str) -> bool {
    let known = [
        "change", "id", "plugin", "name", "theme", "view", "place", "town", "units",
    ];
    known.contains(&name) || name.starts_with("settings.") || name.starts_with("input.")
}

fn preview(form: &Form) -> String {
    let fields = form.0.iter().filter(|(name, _)| is_drawn(name));
    let mut query = form_urlencoded::Serializer::new(String::new());
    format!("/preview?{}", query.extend_pairs(fields).finish())
}

/// Like `preview`, with another value in one field.
fn preview_with(form: &Form, field: &str, value: &str) -> String {
    let mut form = form.clone();
    form.0.retain(|(name, _)| name != field);
    form.0.push((field.to_owned(), value.to_owned()));
    preview(&form)
}

/// The id of the plugin that is being added, where the setup already has it. No screen can have it.
const NEW: &str = "add";

/// The field that decides whether a setting shows, and with which values, as the form sends them.
fn needs(needs: &Needs) -> Option<Value> {
    let Needs::Setting { key, values } = needs else {
        return None; // the panel decides, see `offered`
    };
    let word = |value: &serde_json::Value| match value.as_bool() {
        Some(true) => "on".to_owned(),
        Some(false) => "off".to_owned(),
        None => value.as_str().unwrap_or_default().to_owned(),
    };
    let values: Vec<_> = values.iter().map(word).collect();
    Some(context! { field => format!("settings.{key}"), values => values.join(" ") })
}

impl Visit {
    fn listed(&self, id: &str) -> Option<Its<'_>> {
        let (screen, _) = self.state.setup.screen(id)?;
        Some(Its {
            plugin: self.state.plugins.get(&screen.plugin)?,
            screen: screen.clone(),
            is_new: false,
            count: self.count(&screen.plugin),
            address: address(id),
        })
    }

    /// For one that cannot come without a calendar or a place, or before somebody has written
    /// something or added a photo: a picture of its sample, if it has one, and what is missing.
    pub(super) fn waiting(&self, screen: &Screen) -> Option<(Option<String>, String)> {
        let why = self.lacks(screen)?;
        let its = self.listed(&screen.id);
        Some(match its.filter(|its| !its.plugin.samples.is_empty()) {
            Some(its) => {
                let form = self.drawn(&screen.id, its.manifest(), &self.saved_form(&its));
                (
                    Some(preview(&form)),
                    [why, self.text("stop"), self.text("plugins.sample")].concat(),
                )
            }
            None => (None, why),
        })
    }

    fn unlisted(&self, plugin: &str) -> Option<Its<'_>> {
        let its = self.state.plugins.get(plugin)?;
        let town = self.state.setup.settings.town();
        let settings = its.manifest.settings.iter();
        let settings = settings.filter(|setting| setting.prefill.is_some());
        let settings = settings.filter_map(|its| Some((its.key.clone(), town.clone()?.into())));
        Some(Its {
            plugin: its,
            screen: Screen {
                id: NEW.to_owned(),
                plugin: plugin.to_owned(),
                settings: settings.collect(),
                ..Screen::default()
            },
            is_new: true,
            count: self.count(plugin),
            address: format!("/plugins/add/{}", escape_all(plugin)),
        })
    }

    /// The picture of a plugin with nothing to show yet: with an example of a text, or the sample of
    /// one with photos.
    fn stand_in(&self, its: &Its, form: &Form) -> Option<String> {
        let manifest = its.manifest();
        let has_one = !manifest.inputs.is_empty() || !its.plugin.samples.is_empty();
        has_one.then(|| preview(&self.drawn(&its.screen.id, manifest, form)))
    }

    fn count(&self, plugin: &str) -> usize {
        let screens = self.state.setup.settings.screens.iter();
        screens.filter(|screen| screen.plugin == plugin).count()
    }

    fn plugins(&self) -> String {
        let state = &self.state;
        let here = self.page.as_ref().and_then(Page::screen);
        let own = state.setup.settings.screens.iter().map(|screen| {
            let draws = state.draws(&screen.id).then(|| tile(&screen.id));
            let (src, when) = match self.waiting(screen) {
                Some((sample, why)) => (sample, why),
                None if state.setup.screen(&screen.id).is_none() => {
                    (draws, self.text("plugins.not_here"))
                }
                None => (draws, self.when(screen)),
            };
            context! {
                id => &screen.id,
                address => address(&screen.id),
                title => self.title(&screen.id),
                src,
                is_here => here == Some(&screen.id),
                when,
                ..self.of_others(&screen.plugin),
            }
        });
        let runs = state.plugins.iter().map(|(id, plugin)| {
            let (title, count) = (plugin.name(&self.lang), self.count(id));
            let offer = context! {
                id,
                title => &title,
                lang => self.foreign(&plugin.texts, Some(&plugin.manifest.name)),
                about => plugin.about(&self.lang),
                about_lang => self.foreign(&plugin.texts, plugin.manifest.about.as_ref()),
                count,
                address => format!("/plugins/add/{}", escape_all(id)),
                src => sample(plugin),
                ..self.of_others(id),
            };
            ((count > 0, false, title.to_lowercase()), offer)
        });
        let refused = state.refused.iter().map(|refused| {
            let title = refused.title(&self.lang);
            let about = refused.sentence(&self.lang);
            let offer = context! {
                id => &refused.id,
                title => &title,
                lang => self.foreign(&refused.texts, refused.name.as_ref()),
                about,
                about_lang => self.foreign(&refused.texts, refused.about.as_ref()),
                is_refused => true,
                origin => state.sources.contains_key(&refused.id)
                    .then(|| others::address(&refused.id)),
            };
            ((false, true, title.to_lowercase()), offer)
        });
        let mut offers: Vec<_> = runs.chain(refused).collect();
        offers.sort_by(|(one, _), (other, _)| one.cmp(other));
        let offers = offers.into_iter().map(|(_, offer)| offer);

        let said = if self.query.get("deleted").is_some() {
            Some(self.text("plugins.gone.done"))
        } else if self.query.get("again").is_some() {
            Some(self.checked())
        } else if let Some(name) = self.query.get("uninstalled").and_then(tidy) {
            let name = json!({ "name": self.quoted(&cut(&name, LONGEST_NAME)) });
            Some(self.text_with("others.delete.done", name))
        } else if let Some(id) = self.query.get("updated") {
            let version = self.state.setup.plugins.get(id);
            let version = version.and_then(|manifest| manifest.version);
            Some(match version {
                Some(version) => {
                    let version = json!({ "version": version.to_string() });
                    self.text_with("others.update.done", version)
                }
                None => self.text("others.update.done_any"),
            })
        } else {
            None
        };
        self.render(
            "plugins.html",
            context! {
                own => own.collect::<Vec<_>>(),
                offers => offers.collect::<Vec<_>>(),
                more => self.more(),
                give => self.forms(&Given::default()),
                said,
                saved => (),
            },
        )
    }

    /// What only a plugin by somebody else has: who made it, its own page and a new version.
    fn of_others(&self, id: &str) -> Value {
        let source = self.state.sources.get(id);
        let plugin = self.state.plugins.get(id);
        context! {
            by => plugin.and_then(|plugin| self.author(plugin)),
            origin => source.map(|_| others::address(id)),
            follows => source.is_some_and(|its| its.as_ref().is_some_and(others::follows)),
            update => source.and_then(|_| self.update(id)),
            is_withdrawn => self.state.news.withdrawn.contains_key(id),
        }
    }

    /// What has come of "Check again".
    fn checked(&self) -> String {
        let refused = self.state.refused.iter();
        let wrong = refused.filter(|refused| refused.cause.kind == Kind::Refused);
        let names: Vec<_> = wrong
            .map(|refused| self.quoted(&refused.title(&self.lang)))
            .collect();
        match names.is_empty() {
            true => self.text("plugins.checked.right"),
            false => self.text_with(
                "plugins.checked.wrong",
                json!({ "names": self.list(names) }),
            ),
        }
    }

    /// The form as it is saved, or as it begins.
    fn saved_form(&self, its: &Its) -> Form {
        let (screen, manifest) = (&its.screen, its.manifest());
        let mut fields = self.hidden(&Change::Screen {
            id: (!its.is_new).then(|| screen.id.clone()),
            plugin: screen.plugin.clone(),
            name: None,
            view: None,
            out: None,
            when: None,
            theme: None,
            place: None,
            imperial: None,
            settings: Default::default(),
            secrets: Default::default(),
        });
        let mut add = |name: &str, value: &str| fields.push((name.to_owned(), value.to_owned()));
        let values = manifest.settings_with(&screen.settings);
        let offered = offered(manifest, &self.state.setup.panel);
        for setting in offered.filter(|its| its.kind != SettingKind::Secret) {
            let name = format!("settings.{}", setting.key);
            match &values[&setting.key] {
                serde_json::Value::Bool(true) => add(&name, "on"),
                serde_json::Value::String(value) => add(&name, value),
                serde_json::Value::Array(names) if names.is_empty() => {
                    add(&name, "");
                    let calendars = self.state.setup.settings.calendars.iter();
                    calendars.for_each(|calendar| add(&name, &calendar.name));
                }
                serde_json::Value::Array(names) => {
                    let names = names.iter().filter_map(|name| name.as_str());
                    names.for_each(|calendar| add(&name, calendar));
                }
                _ => {}
            }
        }
        if its.plugin.looks().len() > 1 {
            add("theme", look(screen, manifest, &themes::names()));
        }
        if let [first, _, ..] = &manifest.views[..] {
            let view = screen.view.as_ref();
            add(
                "view",
                view.filter(|view| manifest.views.contains(view))
                    .unwrap_or(first),
            );
        }
        if its.has_place() {
            let place = screen.place.as_ref();
            add("place", if place.is_some() { "own" } else { "panel" });
            if let Some(place) = place {
                add("town", &json!([place, null]).to_string());
            }
        }
        if its.has_units() {
            let units = match screen.imperial {
                None => "home",
                Some(false) => "metric",
                Some(true) => "imperial",
            };
            add("units", units);
        }
        if !its.is_new {
            add("name", screen.name.as_deref().unwrap_or_default());
        }
        let now = self.fields(Some(screen));
        let read = |value: &Value, key: &str| value.get_attr(key).unwrap_or_default();
        for (name, key) in [("when", "kind"), ("from", "from"), ("to", "to")] {
            add(name, &read(&now, key).to_string());
        }
        for day in read(&now, "days").try_iter().into_iter().flatten() {
            if read(&day, "on").is_true() {
                add("day", &read(&day, "id").to_string());
            }
        }
        fields.extend(self.written(&screen.id, manifest));
        let mut form = Form(fields);
        self.propose_name(its, &mut form);
        form
    }

    /// The form of one in the list, as its page has it.
    pub(in crate::web) fn form_of(&self, id: &str) -> Option<Form> {
        Some(self.saved_form(&self.listed(id)?))
    }

    /// The form of one that is being added, perhaps with a place of its own.
    pub(in crate::web) fn new_form(&self, plugin: &str, place: Option<Place>) -> Option<Form> {
        let mut its = self.unlisted(plugin)?;
        its.screen.place = place;
        Some(self.saved_form(&its))
    }

    /// A further copy gets a name, unless somebody has typed or erased it.
    fn propose_name(&self, its: &Its, form: &mut Form) {
        if its.is_new && its.count > 0 && form.get("name").is_none() {
            let name = self.another_name(its, town(form).as_deref());
            form.0.push(("name".to_owned(), name));
        }
    }

    /// The name that is proposed for a further copy: with its own place, or that of the plugin, or a
    /// number. No other one has it.
    fn another_name(&self, its: &Its, town: Option<&str>) -> String {
        let name = its.plugin.name(&self.lang);
        let town = town.and_then(|town| town.split(',').next());
        let own = town.map(|town| format!("{name}, {}", town.trim()));
        let own = own.or_else(|| its.plugin.another(&self.lang));
        let first = own.iter().map(|own| cut(own, LONGEST_NAME));
        let base = own.as_ref().unwrap_or(&name);
        let later = (2..).map(|number| {
            let number = format!(" {number}");
            cut(base, LONGEST_NAME - number.len()) + &number
        });
        let screens = &self.state.setup.settings.screens;
        let titles: Vec<_> = screens.iter().map(|its| self.title(&its.id)).collect();
        let mut names = first.chain(later);
        let free = names.find(|name| !titles.contains(name));
        free.expect("the list has an end")
    }

    /// The form that the page shows, and whether it has something that is not saved.
    fn form(&self, its: &Its) -> (Form, bool) {
        let refused = self.refused.as_ref().map(|(form, _)| form);
        let open = refused.or(self.carried.as_ref());
        match open.filter(|form| form.get("change") == Some("screen")) {
            None => (self.saved_form(its), false),
            Some(form) => {
                let mut form = Form(form.carried());
                self.propose_name(its, &mut form);
                (form, true)
            }
        }
    }

    /// The page of a plugin, also of one that is being added.
    fn one(&self, its: &Its) -> Option<String> {
        if self.is_removal() {
            return None;
        }
        let (form, is_open) = self.form(its);
        let (plugin, manifest, screen) = (its.plugin, its.manifest(), &its.screen);
        let setup = &self.state.setup;

        let missing = missing(&setup.settings, &with_place(screen, &form), manifest);
        let is_stopped = !its.is_new && !is_open && self.state.is_stopped(&screen.id);
        // In place of what is missing or does not come the loop takes a sample.
        let has_samples = !plugin.samples.is_empty();
        let is_blank = self.is_blank(screen, manifest);
        let drawn = self.drawn(&screen.id, manifest, &form);
        let photos = self.wall(screen, manifest);
        let src = match missing.any() {
            true => has_samples.then(|| preview(&form)),
            false if is_stopped => None,
            false if is_blank => self.stand_in(its, &form),
            false if is_open || its.is_new => Some(preview(&drawn)),
            false => Some(tile(&screen.id)),
        };
        let has_pictures = has_samples || src.is_some();
        let option = |field: &str, value: &str, name: String, lang: Option<String>| {
            let src = has_pictures.then(|| preview_with(&drawn, field, value));
            context! { value, name, lang, src }
        };

        let (mut pictures, mut fields, mut boxes) = (Vec::new(), Vec::new(), Vec::new());
        let mut calendars = Vec::new();
        let input = manifest.inputs.first();
        let takes_over = input.and_then(|input| input.takes_over.as_ref());
        // With another one the secrets go, see `Change::Screen`.
        let rights = Rights::of(manifest);
        let asks = rights.home.iter().chain(&rights.sites);
        let hosts: Vec<_> = asks.filter_map(|asks| asks.host_from.as_ref()).collect();
        let has_address = !hosts.is_empty();
        for setting in offered(manifest, &setup.panel) {
            if takes_over == Some(&setting.key) {
                continue; // it stands with the message
            }
            let field = format!("settings.{}", setting.key);
            let label = self.label(plugin, setting);
            let lang = self.foreign(&plugin.texts, setting.label.as_ref());
            let options = setting.options.iter().map(|value| {
                let (name, lang) =
                    self.word(plugin, &[format!("t:{}.{value}", setting.key)], value);
                option(&field, value, name, lang)
            });
            let needs = setting.needs.as_ref().and_then(needs);
            let help = setting.help.as_ref();
            let help = help.map(|help| self.help(plugin, help));
            // The key says so too, but `needs` can hide it.
            let goes = !screen.secrets.is_empty() && hosts.contains(&&setting.key);
            let goes = goes.then(|| self.text("plugins.secret.goes"));
            match setting.kind {
                SettingKind::Choice => {
                    let options: Vec<_> = options.collect();
                    let list = if setting.pictures {
                        &mut pictures
                    } else {
                        &mut fields
                    };
                    list.push(
                        context! { field, label, lang, needs, options, note => self.next_photo(manifest, setting) },
                    );
                }
                SettingKind::Text => {
                    let town = setup.settings.town().filter(|_| setting.prefill.is_some());
                    let is_ours = town.is_some() && form.get(&field) == town.as_deref();
                    let note = is_ours.then(|| self.text("plugins.town")).or(goes);
                    fields.push(context! { field, label, lang, needs, note });
                }
                SettingKind::Date => {
                    fields.push(context! { field, label, lang, needs, kind => "date" });
                }
                SettingKind::Address => {
                    let optional = setting.optional;
                    fields.push(
                        context! { field, label, lang, needs, help, kind => "url", optional, note => goes },
                    );
                }
                SettingKind::Secret => fields.push(context! {
                    field => format!("secret.{}", setting.key),
                    forget => format!("forget.{}", setting.key),
                    is_lost => form.get(&format!("{}{}", form::AGAIN, setting.key)).is_some(),
                    label,
                    lang,
                    needs,
                    help,
                    kind => "secret",
                    is_there => screen.secrets.contains_key(&setting.key),
                    has_address,
                    optional => setting.optional,
                }),
                SettingKind::Bool => boxes.push(context! { field, label, lang, needs }),
                SettingKind::Calendar => {
                    let from = (!its.is_new).then_some(&*screen.id);
                    let part = self.calendar_boxes(from, &field, &form);
                    calendars.push(context! { label, lang, needs, ..part });
                }
            }
        }
        let looks = plugin.looks().into_iter();
        let looks = looks.map(|theme| option("theme", theme, self.theme(theme), None));
        let views = manifest.views.iter().map(|view| {
            let keys = [format!("t:first.{view}"), format!("t:views.{view}")];
            let (name, lang) = self.word(plugin, &keys, view);
            context! { value => view, name, lang }
        });

        let is_message = input.is_some_and(|input| input.kind == InputKind::Text);
        let title = match (its.is_new, its.count) {
            (false, _) => self.title(&screen.id),
            (true, 0) if is_message => self.text("inputs.text.write"),
            (true, count) => {
                let key = if count > 0 {
                    "plugins.adds_another"
                } else {
                    "plugins.adds"
                };
                let name = self.quoted(&plugin.name(&self.lang));
                self.text_with(key, json!({ "name": name }))
            }
        };
        let message = self.message(&screen.id);
        let unfilled = self.unfilled(its);
        let is_taken = !its.is_new
            && !is_blank
            && !is_message
            && !screen.out
            && !missing.any()
            && unfilled.is_none()
            && screen.when.is_none();
        let is_taken = is_taken && self.hidden_by(setup, &screen.id).is_some();
        let is_installed = its.is_new && self.query.get("installed").is_some();
        let rest = self.query.get("rest");
        let check = self.check.as_ref();
        let rest = check.filter(|check| is_installed && rest == Some(&check.token));
        let lead = match (its.is_new, its.count) {
            (false, _) if missing.any() => Some(self.waits(missing, plugin)),
            (false, _) if unfilled.is_some() => unfilled,
            (false, _) if is_blank && is_message => Some(self.text("inputs.text.none")),
            (false, _) if is_blank && input.is_some() => Some(self.text("inputs.list.none")),
            (false, _) if message.is_some() => message.as_ref().map(|its| self.sent(its.sent)),
            (false, _) => {
                let when = self.sentence(&self.when(screen));
                Some(match self.photo_count(&screen.id) {
                    Some(count) => self.sentences(&count, &when),
                    None => when,
                })
            }
            (true, 0) if is_installed => Some(self.text("others.installed.lead")),
            (true, 0) => plugin.about(&self.lang),
            (true, _) => Some(self.text("plugins.copy")),
        };
        let page = context! {
            src,
            is_open,
            input => self.input(plugin, screen, &form),
            is_copy => its.is_new && its.count > 0,
            hidden => hidden(&form),
            pictures,
            looks => looks.collect::<Vec<_>>(),
            views => views.collect::<Vec<_>>(),
            switch => self.switch(manifest),
            fields,
            boxes,
            calendars,
            place => its.has_place().then(|| self.place(its, &form)),
            units => its.has_units().then(|| self.units(setup.settings.imperial)),
            usual_name => self.usual_name(its),
            hours => self.fields((!its.is_new).then_some(screen)),
            never => self.never(its),
            is_taken,
            credits => credits(plugin, &self.text("plugins.weather"), &self.text("plugins.data")),
        };
        let id = (!its.is_new).then_some(&*screen.id);
        let mut more = json!({
            "wrong": self.text("plugins.wrong"),
            "example": self.example(&screen.id, manifest, &form),
        });
        if photos.is_some() {
            self.add_photo_data(id, &mut more);
        }
        let removal = (!its.is_new).then(|| self.removal(&screen.id));
        Some(self.render(
            "plugin.html",
            context! {
                id,
                photos,
                is_deleted => self.query.get("deleted").is_some(),
                title,
                lead,
                address => &its.address,
                show => (!missing.any() && !is_blank && !self.state.lacks_panel()).then(|| self.show_it()),
                stranger => self.stranger(&screen.id),
                asks_device => self.asks_device(its),
                said => message.is_some().then_some("inputs.text.said"),
                form => page,
                gone => removal,
                stays => self.state.sources.contains_key(&screen.plugin),
                is_installed,
                rest => rest.map(|check| format!("/install/{}", check.token)),
                typed => Serde(form.by_name()),
                data => self.data(&[], more),
            },
        ))
    }

    /// What a source still needs from the person. After a change the panel has not tried it yet, so
    /// there is no problem that says it.
    fn unfilled(&self, its: &Its) -> Option<String> {
        let (manifest, screen) = (its.manifest(), &its.screen);
        let locale = self.state.setup.settings.locale_of(screen, manifest);
        let mut sources = manifest.sources.iter();
        let key = sources.find_map(|source| unfilled(manifest, &source.name, screen, &locale))?;
        let setting = manifest.settings.iter().find(|its| its.key == key)?;
        let label = json!({ "setting": self.label(its.plugin, setting) });
        let what = self.text_with("problems.what.setting", label);
        Some(self.sentences(&what, &self.text("problems.meanwhile.no_setting")))
    }

    /// The device whose certificate this plugin waits for, for trust.html.
    fn stranger(&self, id: &str) -> Option<Value> {
        let its = self.state.stranger(id)?;
        let (screen, _) = self.state.setup.screen(id)?;
        let site = its.site.name();
        Some(context! {
            host => &its.site.host,
            fingerprint => its.fingerprint.to_string(),
            is_changed => screen.trusted.contains_key(&site),
            hidden => self.hidden(&Change::Trust {
                id: id.to_owned(),
                site,
                fingerprint: its.fingerprint,
            }),
        })
    }

    /// Whether the plugin may just now be asking a device that turns out to be a stranger.
    fn asks_device(&self, its: &Its) -> bool {
        let whom = for_script(its.manifest(), &its.screen);
        let may_be_one =
            |site: &Site| is_home(&site.host) && !whom.trusted.contains_key(&site.name());
        self.query.get("saved").is_some()
            && self.state.stranger(&its.screen.id).is_none()
            && whom.typed.iter().any(may_be_one)
    }

    /// Why a plugin does not appear, and what its picture is.
    fn waits(&self, missing: Missing, plugin: &Plugin) -> String {
        let why = self.text(&format!("plugins.{}", missing.key()));
        match plugin.samples.is_empty() {
            true => why,
            false => self.sentences(&why, &self.text("plugins.sample")),
        }
    }

    /// Whether a refused form is not that of the page but the question before a plugin goes.
    fn is_removal(&self) -> bool {
        let refused = self.refused.as_ref();
        refused.is_some_and(|(form, _)| form.get("change") == Some("remove"))
    }

    /// One of the list whose plugin is not there. All that is left is to delete it.
    fn without_plugin(&self, id: &str) -> Option<String> {
        let mut screens = self.state.setup.settings.screens.iter();
        screens.find(|screen| screen.id == id)?;
        if self.is_removal() {
            return None;
        }
        let page = context! {
            id,
            title => self.title(id),
            lead => self.sentence(&self.text("plugins.not_here")),
            gone => self.removal(id),
        };
        Some(self.render("plugin.html", page))
    }

    /// After a new one was saved.
    fn added(&self, id: &str) -> Option<String> {
        let its = self.listed(id)?;
        let manifest = its.manifest();
        let name = self.quoted(&self.title(id));
        let missing = missing(&self.state.setup.settings, &its.screen, manifest);
        let has_samples = !its.plugin.samples.is_empty();
        let is_blank = self.is_blank(&its.screen, manifest);
        let is_message = self.message(id).is_some();
        let takes_over = is_message && self.takes_over(&its.screen, manifest);
        let title = match is_message {
            true if takes_over => self.text("inputs.text.is_sent"),
            true => self.text("inputs.text.is_saved"),
            false => self.text_with("plugins.added", json!({ "name": name })),
        };
        let lead = match takes_over {
            true => {
                let stays = self.stays(its.plugin, "inputs.text.stays", json!({}));
                let is_drawn = self.query.get("saved") == Some("draws");
                let draws = is_drawn.then(|| {
                    let seconds = start::seconds(self.state.setup.panel.normal);
                    self.text_with("inputs.text.draws", json!({ "seconds": seconds }))
                });
                match draws {
                    Some(draws) => self.sentences(&draws, &stays),
                    None => stays,
                }
            }
            false if missing.any() => self.waits(missing, its.plugin),
            false => self.sentence(&self.when(&its.screen)),
        };
        let form = self.saved_form(&its);
        let page = context! {
            id,
            title,
            lead,
            src => match missing.any() {
                true => has_samples.then(|| preview(&form)),
                false if is_blank => self.stand_in(&its, &form),
                false => Some(tile(id)),
            },
            name => self.title(id),
            show => (!missing.any() && !is_blank && !takes_over && !self.state.lacks_panel())
                .then(|| self.show_it()),
            is_sent => takes_over,
            stranger => self.stranger(id),
            asks_device => self.asks_device(&its),
            never => self.never(&its).filter(|_| self.hidden_by(&self.state.setup, id).is_some() && !its.screen.out),
        };
        Some(match is_message {
            true => self.render("added.html", context! { saved => (), ..page }), // its title says it
            false => self.render("added.html", page),
        })
    }

    /// The search for a place of its own, with everything that was typed on the page before.
    fn town(&self, its: &Its) -> Option<String> {
        if !its.has_place() {
            return self.one(its);
        }
        let (form, _) = self.form(its);
        let mut taken = form.clone();
        taken
            .0
            .retain(|(name, _)| !["place", "town"].contains(&&**name));
        taken.0.push(("place".to_owned(), "own".to_owned()));
        // A name that was only proposed goes with the place.
        let proposed = its.is_new && its.count > 0;
        let proposed = proposed.then(|| self.another_name(its, town(&form).as_deref()));
        taken
            .0
            .retain(|(name, value)| name != "name" || proposed.as_ref() != Some(value));

        let name = match its.is_new {
            true => its.plugin.name(&self.lang),
            false => self.title(&its.screen.id),
        };
        let quoted = self.quoted(&name);
        let panel = self.state.setup.settings.place.as_ref();
        let lead = match panel {
            Some(panel) => {
                let vars = json!({ "name": quoted, "place": panel.name });
                self.text_with("plugins.place.lead", vars)
            }
            None => self.text_with("plugins.place.lead_none", json!({ "name": quoted })),
        };
        let page = context! {
            back => &its.address,
            name,
            quoted,
            lead,
            kept => form.0,
            taken => taken.0,
        };
        Some(self.render("town.html", page))
    }

    /// The part of the page about the place.
    fn place(&self, its: &Its, form: &Form) -> Value {
        let settings = &self.state.setup.settings;
        let own = form
            .get("town")
            .and_then(form::found)
            .map(|(place, _)| place);
        // With calendars, their times are what one sees.
        let is_elsewhere = own.as_ref().is_some_and(|own| {
            let own = zone(&own.time_zone).ok();
            own.is_some_and(|own| own != self.state.setup.zone())
                && !its.manifest().uses.contains(&Shared::Calendars)
        });
        context! {
            panel => settings.place.as_ref().map(|place| &place.name),
            own => own.map(|own| own.name),
            is_elsewhere,
        }
    }

    /// What it is called without a name of its own.
    fn usual_name(&self, its: &Its) -> String {
        if its.is_new {
            return its.plugin.name(&self.lang);
        }
        let mut setup = self.state.setup.clone();
        let mut screens = setup.settings.screens.iter_mut();
        if let Some(screen) = screens.find(|screen| screen.id == its.screen.id) {
            screen.name = None;
        }
        let screen = setup.screen(&its.screen.id).map(|(screen, _)| screen);
        let title = screen.map(|screen| screen_title(&setup, screen, its.plugin));
        title.unwrap_or_default()
    }

    /// Why it would never come if it were always on: another one that always is stands above it.
    fn never(&self, its: &Its) -> Option<Value> {
        let mut setup = self.state.setup.clone();
        let screens = &mut setup.settings.screens;
        if its.is_new {
            screens.push(its.screen.clone());
        }
        let screen = screens
            .iter_mut()
            .find(|screen| screen.id == its.screen.id)?;
        (screen.when, screen.out) = (None, false);
        let by = &self.hidden_by(&setup, &its.screen.id)?.id;
        let id = escape_all(&its.screen.id);
        let address = (!its.is_new).then(|| format!("/schedule?id={id}#w-{id}"));
        Some(context! {
            is_message => self.takes_over(&its.screen, its.manifest()),
            by => self.quoted(&self.title(by)),
            button => setup.panel.buttons.first(),
            address,
        })
    }

    /// Whether a message of it has the panel for an hour.
    pub(in crate::web) fn takes_over(&self, screen: &Screen, manifest: &Manifest) -> bool {
        let input = manifest.inputs.first();
        let key = input.and_then(|input| input.takes_over.as_ref());
        key.is_some_and(|key| manifest.settings_with(&screen.settings)[key] == true)
    }

    /// The button that brings the other view of a plugin, if there is one.
    fn switch(&self, manifest: &Manifest) -> Option<&str> {
        self.button(manifest, |action| action.does == Some(Ready::SwitchView))
    }

    /// The button for this action of a plugin, if there is one.
    pub(super) fn button(
        &self,
        manifest: &Manifest,
        is_it: impl Fn(&Action) -> bool,
    ) -> Option<&str> {
        let place = manifest.actions.iter().position(is_it)?;
        let is_it = |its: &Meaning| *its == Meaning::Action(place + 1);
        self.buttons(&self.state.setup.settings, is_it)
            .into_iter()
            .next()
    }

    /// The names of those that have such a meaning when they are pressed.
    fn buttons(&self, settings: &Settings, is_it: impl Fn(&Meaning) -> bool) -> Vec<&str> {
        let panel = &self.state.setup.panel;
        let buttons = panel.buttons.iter().enumerate();
        let buttons =
            buttons.filter(|(place, _)| is_it(&meaning(Press::Short(*place), settings, panel)));
        buttons.map(|(_, name)| &**name).collect()
    }

    /// "Show it for 10 minutes".
    fn show_it(&self) -> String {
        let (key, count) = match self.state.setup.settings.by_hand_minutes {
            0 => return self.text("plugins.show.until_choice"),
            minutes if minutes.is_multiple_of(60) => ("plugins.show.hours", minutes / 60),
            minutes => ("plugins.show.minutes", minutes),
        };
        self.text_with(key, json!({ "count": count }))
    }

    /// The question before a plugin goes: what is lost, what stays, and what changes on the panel.
    pub(super) fn removal(&self, id: &str) -> Value {
        let setup = &self.state.setup;
        let hidden = self.hidden(&Change::Remove { id: id.to_owned() });
        let after = form::apply(&Form(hidden.clone()), &self.state, self.today());
        let after = Setup {
            settings: after.unwrap_or_else(|_| setup.settings.clone()),
            ..setup.clone()
        };
        let mut lost = self.text("plugins.gone.lost");
        let uses = setup.screen(id).map(|(_, manifest)| &manifest.uses[..]);
        let uses = |shared| uses.is_some_and(|uses| uses.contains(&shared));
        let has_place = uses(Shared::Weather) || uses(Shared::Place);
        for (stays, key) in [
            (has_place, "plugins.gone.place"),
            (uses(Shared::Calendars), "plugins.gone.calendars"),
        ] {
            if stays {
                lost = self.sentences(&lost, &self.text(key));
            }
        }
        if let Some(erased) = self.erased(id).or_else(|| self.lost_photos(id)) {
            lost = self.sentences(&erased, &lost);
        }
        let name = self.quoted(&self.title(id));
        let opens = |its: &Meaning| *its == Meaning::Screen(id.to_owned());
        let buttons = self.buttons(&setup.settings, opens).into_iter();
        let idle = self.buttons(&after.settings, |its| *its == Meaning::Nothing);
        let buttons = buttons.map(|button| {
            context! {
                opens => self.text_with("plugins.gone.opens", json!({ "button": button, "name": name })),
                is_idle => idle.contains(&button),
            }
        });
        context! {
            title => self.text_with("plugins.gone.title", json!({ "name": name })),
            hidden,
            lines => [Some(lost), self.heirs(id, &after)].into_iter().flatten().collect::<Vec<_>>(),
            buttons => buttons.collect::<Vec<_>>(),
        }
    }

    /// Who takes the time of a plugin that goes. None: it never comes.
    fn heirs(&self, id: &str, after: &Setup) -> Option<String> {
        let setup = &self.state.setup;
        let can_show = |id: &str| self.has_content(id);
        let monday = jiff::civil::date(2024, 1, 1); // any week
        let (mut names, mut comes, mut leaves_gap) = (Vec::new(), false, false);
        for day in (0..7).map(|days| monday + days.days()) {
            let next = stretches(after, day, can_show);
            let mine = stretches(setup, day, can_show).into_iter();
            for part in mine.filter(|part| part.screens.iter().any(|its| its == id)) {
                comes = true;
                for other in next
                    .iter()
                    .filter(|it| it.from < part.to && part.from < it.to)
                {
                    leaves_gap |= other.screens.is_empty();
                    for screen in &other.screens {
                        let name = self.quoted(&self.title(screen));
                        if !names.contains(&name) {
                            names.push(name);
                        }
                    }
                }
            }
        }
        if !comes {
            return None;
        }
        let when = setup
            .screen(id)
            .and_then(|(screen, _)| screen.when.as_ref());
        let begin = match when {
            Some(hours) => {
                let hours = self.hours(Some(hours));
                self.text_with("plugins.gone.at", json!({ "hours": hours }))
            }
            None => self.text("plugins.gone.rest"),
        };
        let vars = json!({ "begin": begin, "count": names.len(), "names": self.formats().list_with_and(&names) });
        Some(match names.is_empty() {
            true => self.text_with("plugins.gone.nobody", vars),
            false if setup.settings.change_every_minutes > 0 => self.text("plugins.gone.turns"),
            false if leaves_gap => {
                let heirs = self.text_with("plugins.gone.heirs", vars);
                self.sentences(&heirs, &self.text("plugins.gone.gap"))
            }
            false => self.text_with("plugins.gone.heirs", vars),
        })
    }

    pub(in crate::web) fn label(&self, plugin: &Plugin, setting: &Setting) -> String {
        let label = setting.label.as_ref();
        let label = label.and_then(|label| written(&plugin.texts, label, &self.lang));
        cut(label.as_ref().unwrap_or(&setting.key), LONGEST_ABOUT)
    }

    /// How one gets a key, as plain text of the plugin.
    fn help(&self, plugin: &Plugin, help: &Help) -> Value {
        let say = |text: &String| {
            let said = written(&plugin.texts, text, &self.lang)?;
            let lang = self.foreign(&plugin.texts, Some(text));
            Some(context! { text => cut(&said, LONGEST_ABOUT), lang })
        };
        context! {
            cost => help.cost.as_ref().and_then(say),
            link => help.link.clone(),
            host => help.host(),
            steps => help.steps.iter().filter_map(say).collect::<Vec<_>>(),
        }
    }

    /// The first text that the plugin has of these keys, and its language if it is `foreign`.
    pub(in crate::web) fn word(
        &self,
        plugin: &Plugin,
        keys: &[String],
        or: &str,
    ) -> (String, Option<String>) {
        let mut keys = keys.iter();
        let found = keys.find_map(|key| Some((key, written(&plugin.texts, key, &self.lang)?)));
        match found {
            Some((key, word)) => {
                let lang = self.foreign(&plugin.texts, Some(key));
                (cut(&word, LONGEST_ABOUT), lang)
            }
            None => (cut(or, LONGEST_ABOUT), None),
        }
    }

    /// The language of a text of a plugin if it is another than that of the page.
    pub(super) fn foreign(
        &self,
        texts: &[(String, String)],
        text: Option<&String>,
    ) -> Option<String> {
        let (_, lang) = written_in(texts, text?, &self.lang)?;
        lang.filter(|lang| *lang != self.lang)
    }
}

/// The place in the form that is chosen for this plugin alone.
fn town(form: &Form) -> Option<String> {
    let town = form
        .get("town")
        .filter(|_| form.get("place") == Some("own"));
    Some(form::found(town?)?.0.name)
}

/// The screen where the form has it.
fn with_place(screen: &Screen, form: &Form) -> Screen {
    let place = form.get("town").and_then(form::found);
    let place = place.filter(|_| form.get("place") == Some("own"));
    Screen {
        place: place.map(|(place, _)| place),
        ..screen.clone()
    }
}

/// Those that nobody sees.
fn hidden(form: &Form) -> Vec<(String, String)> {
    let names = ["change", "seen", "id", "plugin"];
    let fields = form.0.iter().filter(|(name, _)| names.contains(&&**name));
    fields.cloned().collect()
}

/// Whom the licences of its data want to be named. The shared weather is that of the program.
fn credits(plugin: &Plugin, weather: &str, data: &str) -> Vec<Value> {
    let uses = |shared| plugin.manifest.uses.contains(&shared);
    let weather = uses(Shared::Weather).then(|| {
        context! {
            label => weather,
            name => match uses(Shared::Air) {
                true => "Open-Meteo.com, CAMS ENSEMBLE",
                false => "Open-Meteo.com",
            },
            url => "https://open-meteo.com/",
            licence => "CC BY 4.0",
            licence_url => "https://creativecommons.org/licenses/by/4.0/",
        }
    });
    let own = plugin.credit().map(|its| {
        context! {
            label => data,
            name => its.name,
            url => its.url,
            licence => its.licence,
            licence_url => its.licence_url,
        }
    });
    weather.into_iter().chain(own).collect()
}

pub(super) fn address(id: &str) -> String {
    format!("/plugins/{}", escape_all(id))
}

fn tile(id: &str) -> String {
    format!("/tiles/{}", escape_all(id))
}

pub(super) fn sample(plugin: &Plugin) -> Option<String> {
    let id = escape_all(&plugin.manifest.id);
    let has_one = !plugin.samples.is_empty();
    has_one.then(|| format!("/samples/{id}"))
}
