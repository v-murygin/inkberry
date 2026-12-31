//! What people type into a plugin, on its page: a message or a list of tasks. All of it comes from
//! the input in the manifest, so every plugin with one gets the page.

use inkberry_core::app::Setup;
use inkberry_core::data::Shared;
use inkberry_core::input::{LONGEST_NOTE, LONGEST_TASK, Line, MOST_OPEN, Note, mark};
use inkberry_core::manifest::{Action, Input, InputKind, Manifest, Ready};
use inkberry_core::schedule::hidden_by;
use inkberry_core::settings::Screen;
use jiff::Timestamp;
use minijinja::{Value, context};
use serde_json::json;

use super::form::Form;
use super::{Visit, text};
use crate::languages::formats;
use crate::plugins::{Plugin, title};

pub(super) const TEMPLATES: &[(&str, &str)] =
    &[("input.html", include_str!("../../../pages/input.html"))];
/// So many tasks are in the list that a picture shows before somebody has written one.
const EXAMPLES: usize = 5;

type Fields = Vec<(String, String)>;

fn field(name: impl Into<String>, value: impl Into<String>) -> (String, String) {
    (name.into(), value.into())
}

impl Visit {
    /// The message that this screen has.
    pub(super) fn message(&self, id: &str) -> Option<Note> {
        let (_, manifest) = self.state.setup.screen(id)?;
        let input = manifest.inputs.first()?;
        Note::of(self.state.states.get(id)?, &input.key)
    }

    /// The tasks of a screen, the open ones first and then the newest of those that are done. None:
    /// nobody has ever written one.
    fn tasks(&self, id: &str, input: &Input) -> Option<(Vec<Line>, Vec<Line>)> {
        let lines = self.state.states.get(id)?.get(&input.key)?.as_array()?;
        let lines = lines
            .iter()
            .filter_map(|line| serde_json::from_value(line.clone()).ok());
        let (open, mut done): (Vec<Line>, Vec<_>) =
            lines.partition(|line: &Line| line.done.is_none());
        done.sort_by_key(|line| std::cmp::Reverse(line.done));
        Some((open, done))
    }

    /// Whether a plugin has nothing to show until somebody writes something or adds a photo.
    pub(super) fn is_blank(&self, screen: &Screen, manifest: &Manifest) -> bool {
        let photos = self.state.photos.get(&screen.id);
        let is_empty = |input: &Input| match input.kind {
            InputKind::Text => self.message(&screen.id).is_none(),
            InputKind::List => self.tasks(&screen.id, input).is_none(),
        };
        manifest.inputs.iter().any(is_empty)
            || manifest.uses.contains(&Shared::Photos) && photos.is_none_or(Vec::is_empty)
    }

    /// Whether a plugin is not blank. A blank one never comes, so it has no part in the day.
    pub(super) fn has_content(&self, id: &str) -> bool {
        let its = self.state.setup.screen(id);
        its.is_none_or(|(screen, manifest)| !self.is_blank(screen, manifest))
    }

    /// The one above that leaves this one no time.
    pub(super) fn hidden_by<'a>(&self, setup: &'a Setup, id: &str) -> Option<&'a Screen> {
        hidden_by(setup, id, |id| self.has_content(id))
    }

    /// The fields of what is written, as it is saved. `form::read_entry` reads them.
    pub(super) fn written(&self, id: &str, manifest: &Manifest) -> Fields {
        let Some(input) = manifest.inputs.first() else {
            return Vec::new();
        };
        if input.kind == InputKind::Text {
            let note = self.message(id);
            let sent = note.as_ref().map(|note| note.sent.to_string());
            let text = note.map(|note| note.text).unwrap_or_default();
            return vec![
                field("input.text", text),
                field("input.seen", sent.unwrap_or_default()),
            ];
        }
        let (open, done) = self.tasks(id, input).unwrap_or_default();
        let mut fields = Vec::new();
        for (place, line) in open.into_iter().chain(done).enumerate() {
            let id = line.id.to_string();
            let is_done = u8::from(line.done.is_some());
            let seen = format!("{}/{is_done}/{place}", mark(&line.text));
            fields.push(field("input.line", &id));
            fields.push(field(format!("input.seen.{id}"), seen));
            fields.push(match line.done {
                Some(_) => field("input.done", id),
                None => field(format!("input.text.{id}"), line.text),
            });
        }
        fields
    }

    /// What the pictures show where nothing is written. Nothing for a list that was emptied: it has
    /// a picture of its own.
    pub(super) fn example(&self, id: &str, manifest: &Manifest, form: &Form) -> Fields {
        let Some(input) = manifest.inputs.first() else {
            return Vec::new();
        };
        match input.kind {
            InputKind::Text => {
                let seen = form.get("input.seen").unwrap_or_default();
                let text = self.text("inputs.text.example");
                vec![field("input.text", text), field("input.seen", seen)]
            }
            InputKind::List if self.tasks(id, input).is_some() => Vec::new(),
            InputKind::List => (1..=EXAMPLES)
                .map(|number| {
                    field(
                        "input.new",
                        self.text(&format!("inputs.list.example.{number}")),
                    )
                })
                .collect(),
        }
    }

    /// The form as pictures in the page ask for it. Their addresses take a message along, but no
    /// list: that would be longer than a request may be. plugin.js has the same rule.
    pub(super) fn drawn(&self, id: &str, manifest: &Manifest, form: &Form) -> Form {
        let text = form.get("input.text").unwrap_or_default();
        let can_be_sent =
            text.contains(char::is_alphanumeric) && text.chars().count() <= LONGEST_NOTE;
        let mut drawn = form.clone();
        if !can_be_sent {
            drawn.0.retain(|(name, _)| !name.starts_with("input."));
            drawn.0.extend(self.example(id, manifest, form));
        }
        drawn
    }

    /// The part of the page where one writes, for `input.html`.
    pub(super) fn input(&self, plugin: &Plugin, screen: &Screen, form: &Form) -> Option<Value> {
        let manifest = &plugin.manifest;
        let input = manifest.inputs.first()?;
        let label = title(plugin, &input.label, &self.lang);
        let lang = self.foreign(&plugin.texts, Some(&input.label));
        Some(match input.kind {
            InputKind::Text => {
                let key = input.takes_over.as_ref();
                let setting =
                    key.and_then(|key| manifest.settings.iter().find(|its| its.key == *key));
                let takes_over = setting.map(|setting| {
                    let label = setting.label.as_ref().unwrap_or(&setting.key);
                    context! {
                        field => format!("settings.{}", setting.key),
                        label => title(plugin, label, &self.lang),
                        lang => self.foreign(&plugin.texts, Some(label)),
                        note => self.stays(plugin, "inputs.text.over", json!({})),
                    }
                });
                let is_there = self.message(&screen.id).is_some();
                context! { kind => "text", css => "note", label, lang, takes_over, is_there }
            }
            InputKind::List => {
                let (_, done) = self.tasks(&screen.id, input).unwrap_or_default();
                let panel = &self.state.setup.panel;
                context! {
                    kind => "list",
                    css => "tasks",
                    js => "tasks",
                    label,
                    lang,
                    rows => rows(form),
                    done => still_done(form, &done),
                    is_tall => panel.width < panel.height,
                    buttons => self.actions(plugin),
                }
            }
        })
    }

    /// How long a message stays, in the text `key`; it has another form that names the button which
    /// takes the message from the panel. `vars` is an object.
    pub(super) fn stays(&self, plugin: &Plugin, key: &str, mut vars: serde_json::Value) -> String {
        let manifest = &plugin.manifest;
        let is_it = |action: &Action| action.does == Some(Ready::Clear);
        let action = manifest.actions.iter().find(|action| is_it(action));
        match action.filter(|_| self.button(manifest, is_it).is_some()) {
            Some(action) => {
                vars["button"] = self
                    .quoted(&title(plugin, &action.label, &self.lang))
                    .into();
                self.text_with(&format!("{key}_button"), vars)
            }
            None => self.text_with(key, vars),
        }
    }

    /// What the buttons do with a list: "B ticks off the first task." An action whose id the pages do
    /// not know has only its name.
    fn actions(&self, plugin: &Plugin) -> Option<String> {
        let manifest = &plugin.manifest;
        let own = manifest
            .actions
            .iter()
            .filter(|action| action.does.is_none());
        let does = own.filter_map(|action| {
            let button = self.button(manifest, |its| its.id == action.id)?;
            let label = self.quoted(&title(plugin, &action.label, &self.lang));
            let vars = json!({ "button": button, "label": label });
            let known = format!("inputs.list.does.{}", action.id);
            let is_known = text(&known, &Default::default(), &self.lang).is_some();
            let key = if is_known {
                &known
            } else {
                "inputs.list.does.any"
            };
            Some(self.text_with(key, vars))
        });
        let does: Vec<_> = does.collect();
        (!does.is_empty()).then(|| self.sentence(&self.list(does)))
    }

    /// When a message was sent: "Sent today at 07:40."
    pub(super) fn sent(&self, time: Timestamp) -> String {
        let time = self.state.setup.zone().to_datetime(time);
        let clock = time.strftime("%H:%M").to_string();
        if Some(time.date()) == self.today() {
            return self.text_with("inputs.text.sent_today", json!({ "time": clock }));
        }
        let date = formats(&self.lang, false).long_date(time.date());
        let vars = json!({ "date": date, "time": clock });
        self.text_with("inputs.text.sent_on", vars)
    }

    /// What goes with the plugin of this screen.
    pub(super) fn erased(&self, id: &str) -> Option<String> {
        if self.message(id).is_some() {
            return Some(self.text("inputs.text.lost"));
        }
        let (_, manifest) = self.state.setup.screen(id)?;
        let (open, done) = self.tasks(id, manifest.inputs.first()?)?;
        let counts = [("open", open.len()), ("done", done.len())].into_iter();
        let counts = counts.filter(|(_, count)| *count > 0).map(|(key, count)| {
            self.text_with(&format!("inputs.list.{key}"), json!({ "count": count }))
        });
        let what = formats(&self.lang, false).list_with_and(&counts.collect::<Vec<_>>());
        let vars = json!({ "what": what });
        (!what.is_empty()).then(|| self.text_with("inputs.list.lost", vars))
    }

    /// The label of a message, the one that is saved and that of the form, if they differ.
    pub(super) fn both_messages(&self, form: &Form) -> Option<(String, String, String)> {
        let id = form.get("id")?;
        let yours = form.get("input.text")?;
        let theirs = self.message(id).map(|note| note.text);
        let (screen, manifest) = self.state.setup.screen(id)?;
        let plugin = self.state.plugins.get(&screen.plugin)?;
        let label = title(plugin, &manifest.inputs.first()?.label, &self.lang);
        let theirs = theirs.unwrap_or_else(|| self.text("removed"));
        (theirs != yours).then(|| (label, theirs, yours.to_owned()))
    }

    /// What is wrong with a text that somebody has typed.
    pub(super) fn wrong_input(&self, field: &str, reason: &str) -> String {
        let count = if field == "input.text" {
            LONGEST_NOTE
        } else {
            LONGEST_TASK
        };
        match reason {
            "too_long" => self.text_with("wrong.too_long", json!({ "count": count })),
            "too_many" => self.text_with("inputs.wrong.full", json!({ "count": MOST_OPEN })),
            "no_letters" => self.text("inputs.wrong.no_letters"),
            _ => self.text("wrong.unknown"),
        }
    }
}

/// The open tasks of a form and those that are new in it, each with the name of its field.
fn rows(form: &Form) -> Vec<Value> {
    let lines = form.all("input.line").filter_map(|id| {
        let name = format!("input.text.{id}");
        let text = form.get(&name)?.to_owned();
        let seen = form.get(&format!("input.seen.{id}"))?.to_owned();
        Some(context! { id, seen, name => &name, text, field => &name })
    });
    let new = form.all("input.new").zip(1..);
    let new = new.filter(|(text, _)| !text.trim().is_empty());
    let new = new.map(|(text, number)| {
        context! { name => "input.new", text, field => format!("input.new.{number}") }
    });
    lines.chain(new).collect()
}

/// Those that were done when the form was made, with their texts.
fn still_done(form: &Form, done: &[Line]) -> Vec<Value> {
    let ids = form.all("input.line");
    let lines = ids.filter_map(|id| {
        let line = done.iter().find(|line| line.id.to_string() == id)?;
        let seen = form.get(&format!("input.seen.{id}"))?.to_owned();
        Some(context! { id, seen, text => &line.text, field => format!("input.text.{id}") })
    });
    lines.collect()
}
