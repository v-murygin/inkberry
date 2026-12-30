//! Owns the folder with settings, states and phones. It works on one thread, so everything is
//! written in the order in which it happened, and a slow card holds up nobody but the next change.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};

use inkberry_core::Map;
use inkberry_core::app::Setup;
use inkberry_core::change::{Edit, Refusal};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::Description;
use inkberry_core::settings::{Document, Settings};

use crate::board::Shared;
use crate::languages::LOCALES;
use crate::light::Signal;
use crate::plugins::{self, Plugin};
use crate::problems::{Cause, Kind, Topic};
use crate::run::{Message, draws, screen_title};
use crate::store::Store;
use crate::themes;
use crate::web::auth::Phone;
use crate::web::live::lock;
use crate::web::site::{Answer, Saved};

pub enum Order {
    State {
        screen: String,
        state: Map,
    },
    Edit(Box<Edit>, Answer<Result<Saved, Refusal>>),
    Phones(Vec<Phone>),
    /// Reads the folders of copied plugins again.
    Again(Answer<()>),
    /// Saves what could not be saved.
    SaveAgain,
    /// After what was ordered before.
    Stop,
}

pub(crate) struct Keeper {
    pub store: Store,
    /// Where the copied plugins are.
    pub plugins: PathBuf,
    pub description: Description,
    pub document: Document,
    pub states: BTreeMap<String, Map>,
    pub phones: Vec<Phone>,
    /// Whether states or phones have changed since they could last be saved.
    pub is_behind: bool,
    pub shared: Shared,
    pub light: Sender<Signal>,
    /// To the loop.
    pub sender: Sender<Message>,
}

impl Keeper {
    /// Until `Order::Stop`.
    pub fn run(mut self, orders: &Receiver<Order>) {
        let mut waiting = None;
        while let Some(order) = waiting.take().or_else(|| orders.recv().ok()) {
            match order {
                Order::State { screen, state } => {
                    // One that was removed may still have been drawing.
                    if has(&self.document.settings, &screen) {
                        self.states.insert(screen, state);
                    }
                    // All that wait are one write.
                    waiting = orders.try_recv().ok();
                    if !matches!(waiting, Some(Order::State { .. })) {
                        self.save_states();
                    }
                }
                Order::Edit(edit, answer) => self.edit(*edit, answer),
                Order::Phones(phones) => {
                    self.phones = phones;
                    let saved = self.store.save_phones(&self.phones);
                    let _ = self.note(saved);
                }
                Order::Again(answer) => {
                    self.read_plugins();
                    answer(());
                }
                Order::SaveAgain => self.catch_up(),
                Order::Stop => return,
            }
        }
    }

    fn edit(&mut self, edit: Edit, answer: Answer<Result<Saved, Refusal>>) {
        let old = lock(&self.shared.state).setup.clone();
        let langs: Vec<_> = LOCALES.iter().map(|(lang, _)| *lang).collect();
        let settings = match edit.apply(&old, &langs, &themes::names()) {
            Ok(settings) => settings,
            Err(refusal) => return answer(Err(refusal)),
        };
        let mut document = self.document.clone();
        document.replace(settings.clone());
        let saved = self.store.save_settings(&document);
        if let Err(error) = self.note(saved) {
            return answer(Err(Refusal::NotSaved(error)));
        }
        self.document = document;
        self.note_settings();
        if !settings.light {
            let _ = self.light.send(Signal::Light(false)); // its thread lives as long as this
        }

        let mut ids = settings.screens.iter().map(|screen| &screen.id);
        let new = ids.find(|id| !has(&old.settings, id)).cloned();
        // What is new begins with nothing, also if there was one of its name.
        let known = self.states.len();
        self.states
            .retain(|id, _| has(&old.settings, id) == has(&settings, id));
        if self.states.len() < known {
            self.save_states();
        }

        let panel = self.description.panel(settings.rotation);
        let setup = Setup {
            settings,
            panel,
            ..old
        };
        let word = draws(move |draws| answer(Ok(Saved { screen: new, draws })));
        self.renew(setup, Some(word));
    }

    fn read_plugins(&mut self) {
        let (plugins, refused) = plugins::all(&self.plugins);
        self.shared.note_refused(&refused);
        let setup = {
            let state = &mut *lock(&self.shared.state);
            state.setup.plugins = manifests(&plugins);
            state.plugins = Arc::new(plugins);
            state.refused = refused;
            state.setup.clone()
        };
        self.renew(setup, None);
    }

    /// Gives the setup to the pages first, then to the loop.
    fn renew(&self, setup: Setup, answer: Option<Box<dyn FnOnce(bool) + Send>>) {
        let plugins = {
            let state = &mut *lock(&self.shared.state);
            state.setup = setup.clone();
            state.plugins.clone()
        };
        let titles = titles(&setup, &plugins);
        lock(&self.shared.live).renew(setup.panel.clone(), titles);
        // The loop may have ended.
        let _ = self.sender.send(Message::Setup {
            setup: Box::new(setup),
            plugins: (*plugins).clone(),
            states: None,
            answer,
        });
    }

    fn save_states(&mut self) {
        let saved = self.store.save_states(&self.states);
        if self.note(saved).is_ok() {
            self.shared.trouble(Topic::States, None); // the damaged file is gone
        }
    }

    /// What is wrong with the file after it was written.
    fn note_settings(&self) {
        let problems = match self.store.settings() {
            Ok((_, problems)) => problems,
            Err(problem) => vec![problem],
        };
        self.shared.trouble(Topic::Settings, all(&problems));
    }

    fn note(&mut self, saved: Result<(), String>) -> Result<(), String> {
        match &saved {
            Ok(()) if self.is_behind => self.catch_up(),
            Ok(()) => {}
            Err(error) => {
                self.is_behind = true;
                self.fail(error);
            }
        }
        saved
    }

    /// Saves everything that is not settings: those are never kept without a file.
    fn catch_up(&mut self) {
        let states = self.store.save_states(&self.states);
        let saved = states.and_then(|()| self.store.save_phones(&self.phones));
        self.is_behind = saved.is_err();
        match saved {
            Ok(()) => self.shared.trouble(Topic::Saving, None),
            Err(error) => self.fail(&error),
        }
    }

    fn fail(&self, error: &str) {
        self.shared.log.line(error);
        self.shared
            .trouble(Topic::Saving, Some(Cause::new(Kind::Plain, error)));
    }
}

fn has(settings: &Settings, screen: &str) -> bool {
    settings.screens.iter().any(|its| its.id == screen)
}

/// None if there are none.
pub(crate) fn all(problems: &[String]) -> Option<Cause> {
    (!problems.is_empty()).then(|| Cause::new(Kind::Plain, problems.join("; ")))
}

pub(crate) fn manifests(plugins: &BTreeMap<String, Plugin>) -> BTreeMap<String, Manifest> {
    let plugins = plugins.iter();
    plugins
        .map(|(id, plugin)| (id.clone(), plugin.manifest.clone()))
        .collect()
}

/// The screens of the list with their names, for `Live`.
pub(crate) fn titles(setup: &Setup, plugins: &BTreeMap<String, Plugin>) -> Vec<(String, String)> {
    let screens = setup.settings.screens.iter().filter_map(|screen| {
        let title = screen_title(setup, screen, plugins.get(&screen.plugin)?);
        Some((screen.id.clone(), title))
    });
    screens.collect()
}
