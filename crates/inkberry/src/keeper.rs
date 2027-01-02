//! Owns the folder with settings, states and phones. It works on one thread, so everything is
//! written in the order in which it happened, and a slow card holds up nobody but the next change.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use inkberry_core::Map;
use inkberry_core::app::Setup;
use inkberry_core::change::{Change, Edit, Refusal};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::Description;
use inkberry_core::settings::{Document, Screen, Settings};

use crate::board::Shared;
use crate::fetch::calendars;
use crate::languages::LOCALES;
use crate::light::Signal;
use crate::others::{Fault, News, Seen, Staged, catalog, disk};
use crate::photos::Photos;
use crate::plugins::{self, Plugins};
use crate::problems::{Cause, Kind, Problem, Topic};
use crate::release::own_version;
use crate::run::{Asker, Message, Word, draws, screen_title};
use crate::store::{Store, Told};
use crate::themes;
use crate::web::auth::Phone;
use crate::web::live::lock;
use crate::web::site::{Answer, Saved};

/// The first change of a state is written at once, those of this time after it together: a memory
/// card wears out.
const GATHER: Duration = Duration::from_secs(10);
/// How long what could not be saved waits at most for the next try.
const AGAIN: Duration = Duration::from_secs(60);
/// The most bytes that the state of a screen may have as JSON.
const LARGEST_STATE: usize = 64 * 1024;

pub enum Order {
    State {
        screen: String,
        state: Map,
    },
    /// What has come of an entry. The answer is given after its state is written.
    Entered {
        answer: Answer<Result<bool, Refusal>>,
        result: Result<bool, Refusal>,
    },
    /// All of them or none. With a `Word` the answer does not wait to hear whether the panel draws.
    Edit(Vec<Edit>, Option<Word>, Answer<Result<Saved, Refusal>>),
    Phones(Vec<Phone>),
    /// The panel shows this from now on.
    Told(Told),
    /// Reads the folders of copied plugins again.
    Again(Answer<()>),
    /// Puts an offer in its place, if what is there now is what the page has `seen`.
    Install {
        staged: Arc<Staged>,
        offer: usize,
        seen: Seen,
        answer: Answer<Result<(), Fault>>,
    },
    Uninstall {
        plugin: String,
        answer: Answer<Result<(), Fault>>,
    },
    /// What is known of the list and of new versions.
    News(Arc<News>, Answer<()>),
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
    /// The states that the file has.
    pub written: BTreeMap<String, Map>,
    pub phones: Vec<Phone>,
    /// Whether something could not be saved the last time.
    pub is_behind: bool,
    /// When to look for what waits to be saved, on the clock of `Now::steady`.
    pub due: Option<Duration>,
    /// The screens whose last state was too large.
    pub oversized: BTreeSet<String>,
    /// Why the state that came last is not kept.
    pub refused: Option<String>,
    pub shared: Shared,
    pub light: Sender<Signal>,
    /// To the loop.
    pub sender: Sender<Message>,
}

impl Keeper {
    /// Until `Order::Stop`.
    pub fn run(mut self, orders: &Receiver<Order>) {
        loop {
            let now = self.shared.clock.now().steady;
            self.look(now);
            let order = match self.due {
                Some(due) => orders.recv_timeout(due.saturating_sub(now)),
                None => orders.recv().map_err(RecvTimeoutError::from),
            };
            let order = match order {
                Ok(order) => order,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => Order::Stop,
            };
            let is_last = matches!(order, Order::Stop);
            self.carry_out(order, self.shared.clock.now().steady);
            if is_last {
                return;
            }
        }
    }

    /// Saves what has waited long enough.
    fn look(&mut self, now: Duration) {
        if self.due.is_some_and(|due| due <= now) {
            self.due = None;
            self.begin(now);
        }
    }

    fn carry_out(&mut self, order: Order, now: Duration) {
        let refused = self.refused.take();
        match order {
            Order::State { screen, state } => {
                // One that was removed may still have been drawing.
                if has(&self.document.settings, &screen) && self.fits(&screen, &state) {
                    self.states.insert(screen, state);
                    if self.due.is_none() || self.is_behind {
                        self.begin(now);
                    }
                }
            }
            Order::Entered { answer, result } => {
                let saved = self.save(now);
                let saved = refused.map_or(saved, Err).map_err(Refusal::NotSaved);
                answer(result.and_then(|draws| saved.map(|()| draws)));
            }
            Order::Edit(edits, drawn, answer) => {
                let _ = self.save(now); // the problems say why not
                self.edit(edits, drawn, answer, now);
            }
            Order::Phones(phones) => {
                self.phones = phones;
                let saved = self.store.save_phones(&self.phones);
                let _ = self.note(saved, now);
            }
            Order::Told(told) => {
                if self.store.told().as_ref() != Some(&told) {
                    let _ = self.store.save_told(&told); // then it is shown once more
                }
            }
            Order::Again(answer) => {
                self.read_plugins();
                answer(());
            }
            Order::Install {
                staged,
                offer,
                seen,
                answer,
            } => answer(self.install(&staged, offer, &seen, now)),
            Order::Uninstall { plugin, answer } => answer(self.uninstall(plugin, now)),
            Order::News(news, answer) => {
                lock(&self.shared.state).news = news;
                self.note_withdrawn();
                answer(());
            }
            Order::SaveAgain => drop(self.catch_up(now)),
            Order::Stop => drop(self.save(now)),
        }
    }

    /// Whether a state is small enough to be kept. If not, the file keeps the one before.
    fn fits(&mut self, screen: &str, state: &Map) -> bool {
        let json = serde_json::to_vec(state).expect("a state is JSON already");
        let topic = || Topic::Screen(screen.to_owned());
        if json.len() <= LARGEST_STATE {
            if self.oversized.remove(screen) {
                self.shared.trouble(topic(), None);
            }
            return true;
        }
        let text = format!(
            "the state of `{screen}` is not saved: it has {} bytes, and {LARGEST_STATE} are the most",
            json.len()
        );
        self.shared.log.line(&text);
        let cause = Cause::new(Kind::Mistake, &*text);
        self.shared.trouble(topic(), Some(cause));
        self.oversized.insert(screen.to_owned());
        self.refused = Some(text);
        false
    }

    fn edit(
        &mut self,
        edits: Vec<Edit>,
        drawn: Option<Word>,
        answer: Answer<Result<Saved, Refusal>>,
        now: Duration,
    ) {
        let (setup, screen) = match self.change(edits, now) {
            Ok(done) => done,
            Err(refusal) => return answer(Err(refusal)),
        };
        match drawn {
            Some(word) => {
                self.renew(setup, Some(Asker::Program(word)));
                let draws = None;
                answer(Ok(Saved { screen, draws }));
            }
            None => {
                let asker = draws(move |draws| answer(Ok(Saved { screen, draws })));
                self.renew(setup, Some(asker));
            }
        }
    }

    /// Saves changed settings. Gives the setup with them, which nobody else has yet, and the id of a
    /// new screen.
    fn change(
        &mut self,
        edits: Vec<Edit>,
        now: Duration,
    ) -> Result<(Setup, Option<String>), Refusal> {
        let old = lock(&self.shared.state).setup.clone();
        let langs: Vec<_> = LOCALES.iter().map(|(lang, _)| *lang).collect();
        let mut new = old.clone();
        for edit in edits {
            new.settings = edit.apply(&new, &langs, &themes::names())?;
        }
        let settings = new.settings;
        let mut document = self.document.clone();
        document.replace(settings.clone());
        let saved = self.store.save_settings(&document);
        self.note(saved, now).map_err(Refusal::NotSaved)?;
        self.document = document;
        self.note_settings();
        // What stays goes with the next start.
        let _ = calendars::forget_files(&lock(&self.shared.state).data, &old.settings, &settings);
        if settings.language() != old.settings.language() {
            self.take_plugins();
            let state = &mut *lock(&self.shared.state);
            let list = catalog::kept(&state.data, own_version(), settings.language());
            Arc::make_mut(&mut state.news).list = list;
        }
        if !settings.light {
            let _ = self.light.send(Signal::Light(false)); // its thread lives as long as this
        }

        let mut ids = settings.screens.iter().map(|screen| &screen.id);
        let new = ids.find(|id| !has(&old.settings, id)).cloned();
        let screens = old.settings.screens.iter().chain(&settings.screens);
        let changed = screens.filter(|its| has(&old.settings, &its.id) != has(&settings, &its.id));
        // What is new begins with nothing, also if there was one of its name.
        changed.for_each(|screen| self.forget(&screen.id));
        let _ = self.save(now); // the problems say why not

        let panel = self.description.panel(settings.rotation);
        let panel = panel.with_margins(&settings.margins);
        let setup = Setup {
            settings,
            panel,
            plugins: lock(&self.shared.state).setup.plugins.clone(),
        };
        Ok((setup, new))
    }

    /// The pages have the plugin before the answer comes.
    fn install(
        &mut self,
        staged: &Staged,
        offer: usize,
        seen: &Seen,
        time: Duration,
    ) -> Result<(), Fault> {
        let offer = staged.offers.get(offer).ok_or(Fault::Expired)?;
        let plugin = offer.plugin.as_ref().map_err(Fault::clone)?;
        let id = &plugin.manifest.id;
        let now = Seen::now(&disk::sources(&self.plugins), id);
        if !offer.folder.exists() {
            // Pressed twice: these files are in their place already.
            let is_done = now == Seen::Hash(offer.source.sha256.clone());
            return is_done.then_some(()).ok_or(Fault::Expired);
        }
        if now != *seen {
            self.read_plugins(); // so that the page shows what is there now
            return Err(Fault::Changed);
        }
        // Others may have come since the check.
        match disk::has_room(&self.plugins, id, &offer.folder) {
            Ok(true) => {}
            Ok(false) => return Err(Fault::Full),
            Err(error) => return Err(disk::fault(&error)),
        }
        let there = disk::sources(&self.plugins).remove(id).flatten();
        if !there.is_some_and(|there| there.is_as_trusted(&offer.source)) {
            self.forget_secrets(id, time)?;
        }
        let done = disk::swap_in(&self.plugins, id, &offer.folder);
        self.end(id, &done);
        done.map_err(|error| disk::fault(&error))
    }

    /// They were meant for a plugin from elsewhere, and this one could send them to sites of its own.
    fn forget_secrets(&mut self, plugin: &str, now: Duration) -> Result<(), Fault> {
        let mut document = self.document.clone();
        let mut settings = document.settings.clone();
        let screens = settings.screens.iter_mut();
        let is_bare = |its: &Screen| its.secrets.is_empty() && its.trusted.is_empty();
        let its = screens.filter(|its| its.plugin == plugin && !is_bare(its));
        let forget = |screen: &mut Screen| {
            screen.secrets.clear();
            screen.trusted.clear();
        };
        if its.map(forget).count() == 0 {
            return Ok(());
        }
        document.replace(settings.clone());
        let saved = self.store.save_settings(&document);
        self.note(saved, now).map_err(Fault::Failed)?;
        self.document = document;
        lock(&self.shared.state).setup.settings = settings;
        Ok(())
    }

    fn uninstall(&mut self, plugin: String, now: Duration) -> Result<(), Fault> {
        // Only a name from this list can lead to a folder.
        if !disk::sources(&self.plugins).contains_key(&plugin) {
            self.read_plugins();
            return Err(Fault::Changed);
        }
        let plugins = lock(&self.shared.state).plugins.clone();
        // If one with this name is built in, the folder was refused and the screens are not its own.
        let is_built_in = plugins.get(&plugin).is_some_and(|its| its.is_ours);
        let mut screens = self.document.settings.screens.iter();
        if !is_built_in && screens.any(|screen| screen.plugin == plugin) {
            let change = Change::Uninstall {
                plugin: plugin.clone(),
            };
            let seen = change.seen(&self.document.settings);
            let (setup, _) = self
                .change(vec![Edit { change, seen }], now)
                .map_err(|refusal| match refusal {
                    Refusal::NotSaved(error) => Fault::Failed(error),
                    _ => Fault::Changed,
                })?;
            lock(&self.shared.state).setup = setup;
        }
        let done = disk::take_out(&self.plugins, &plugin);
        self.end(&plugin, &done);
        done.map_err(|error| disk::fault(&error))
    }

    /// After a folder was put in its place or taken out.
    fn end(&mut self, plugin: &str, done: &io::Result<()>) {
        if done.is_ok() {
            // All of this was about the one before.
            let news = &mut lock(&self.shared.state).news;
            let news = Arc::make_mut(news);
            news.newer.remove(plugin);
            news.older.remove(plugin);
            news.gone.remove(plugin);
            news.silent.remove(plugin);
            news.withdrawn.remove(plugin);
        }
        self.read_plugins();
        if let Err(error) = done {
            self.shared.log.line(&format!("`{plugin}`: {error}"));
        } else if let Err(error) = disk::clear(&self.plugins, plugin) {
            let text = format!("the old folder of `{plugin}` could not be deleted: {error}");
            self.shared.log.line(&text);
        }
    }

    /// Plugins that the makers of Inkberry advise against are a problem, and go on.
    fn note_withdrawn(&self) {
        let withdrawn: Vec<_> = {
            let state = &mut *lock(&self.shared.state);
            let is_copied = |id: &str| state.plugins.get(id).is_some_and(|its| !its.is_ours);
            let ids = state.news.withdrawn.keys();
            let topics: Vec<_> = ids
                .filter(|id| is_copied(id))
                .map(|id| Topic::Plugin(id.clone()))
                .collect();
            let is_so =
                |its: &Problem| its.cause.kind != Kind::Withdrawn || topics.contains(&its.topic);
            state.problems.retain(is_so);
            topics
        };
        for topic in withdrawn {
            let cause = Cause::new(Kind::Withdrawn, "withdrawn by the makers of Inkberry");
            self.shared.trouble(topic, Some(cause));
        }
    }

    /// Everything that a screen has beside its settings.
    fn forget(&mut self, screen: &str) {
        self.states.remove(screen);
        lock(&self.shared.state).states.remove(screen);
        if self.oversized.remove(screen) {
            self.shared.trouble(Topic::Screen(screen.to_owned()), None);
        }
        let data = lock(&self.shared.state).data.clone();
        // One with a name that no folder can have never had photos.
        if let Ok(photos) = Photos::new(&data, screen)
            && let Err(error) = photos.remove_all()
        {
            let text = format!("the photos of `{screen}` could not be removed: {error}");
            self.shared.log.line(&text);
        }
    }

    fn read_plugins(&mut self) {
        self.take_plugins();
        let setup = lock(&self.shared.state).setup.clone();
        self.renew(setup, None);
    }

    /// From the card to the pages, but not to the loop.
    fn take_plugins(&self) {
        let lang = self.document.settings.language();
        let (plugins, refused) = plugins::all(&self.plugins, lang);
        self.shared.note_refused(&refused);
        {
            let state = &mut *lock(&self.shared.state);
            state.setup.plugins = manifests(&plugins);
            state.plugins = Arc::new(plugins);
            state.refused = refused;
            state.sources = disk::sources(&self.plugins);
        }
        self.note_withdrawn();
    }

    /// Gives the setup to the pages first, then to the loop.
    fn renew(&self, setup: Setup, answer: Option<Asker>) {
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

    /// Saves what has changed, and from then on gathers what comes.
    fn begin(&mut self, now: Duration) {
        let has_news = self.is_behind || self.states != self.written;
        if has_news && self.save(now).is_ok() {
            self.due = Some(now + GATHER);
        }
    }

    /// Saves the states if the file has others, and after a failure everything. The error is that of
    /// the states.
    fn save(&mut self, now: Duration) -> Result<(), String> {
        if self.is_behind {
            return self.catch_up(now);
        }
        if self.states == self.written {
            return Ok(());
        }
        let saved = self.write_states();
        self.note(saved, now)
    }

    fn write_states(&mut self) -> Result<(), String> {
        self.store.save_states(&self.states)?;
        self.written.clone_from(&self.states);
        self.shared.trouble(Topic::States, None); // the damaged file is gone
        Ok(())
    }

    /// What is wrong with the file after it was written.
    fn note_settings(&self) {
        let problems = match self.store.settings() {
            Ok((_, problems)) => problems,
            Err(problem) => vec![problem],
        };
        self.shared.trouble(Topic::Settings, all(&problems));
    }

    fn note(&mut self, saved: Result<(), String>, now: Duration) -> Result<(), String> {
        match &saved {
            Ok(()) if self.is_behind => drop(self.catch_up(now)),
            Ok(()) => {}
            Err(error) => self.fail(error, now),
        }
        saved
    }

    /// Saves everything that is not settings: those are never kept without a file. The error is that
    /// of the states.
    fn catch_up(&mut self, now: Duration) -> Result<(), String> {
        let states = self.write_states();
        let phones = || self.store.save_phones(&self.phones);
        match states.clone().and_then(|()| phones()) {
            Ok(()) => {
                self.is_behind = false;
                self.due = None;
                self.shared.trouble(Topic::Saving, None);
            }
            Err(error) => self.fail(&error, now),
        }
        states
    }

    fn fail(&mut self, error: &str, now: Duration) {
        self.is_behind = true;
        self.due = Some(now + AGAIN);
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

pub(crate) fn manifests(plugins: &Plugins) -> BTreeMap<String, Arc<Manifest>> {
    let plugins = plugins.iter();
    plugins
        .map(|(id, plugin)| (id.clone(), plugin.manifest.clone()))
        .collect()
}

/// The screens of the list with their names, for `Live`.
pub(crate) fn titles(setup: &Setup, plugins: &Plugins) -> Vec<(String, String)> {
    let screens = setup.settings.screens.iter().filter_map(|screen| {
        let title = screen_title(setup, screen, plugins.get(&screen.plugin)?);
        Some((screen.id.clone(), title))
    });
    screens.collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    use inkberry_core::panel::known;
    use inkberry_core::settings::{Fingerprint, Secret};
    use serde_json::{Value, json};

    use super::*;
    use crate::board::{Clock, Log};
    use crate::new::create;
    use crate::others::disk::Aside;
    use crate::others::{Follow, From, Host, Newer, Offer, Place, Repo, Source, Why};
    use crate::web::live::Live;
    use crate::web::site::State;

    const LIST: &str = r#"
        lang = "en"
        [[screens]]
        id = "one"
        plugin = "weather"
        [[screens]]
        id = "two"
        plugin = "weather"
    "#;

    /// A keeper whose loop has ended, and the empty folder of one test.
    fn keeper(test: &str) -> (Keeper, PathBuf) {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("keeper-{test}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        let store = Store::open(&folder).unwrap();
        let document = Document::parse(LIST, &themes::names()).unwrap();
        store.save_settings(&document).unwrap();
        let (plugins, _) = plugins::all(&folder.join("plugins"), "en");
        let description = known()[0].clone();
        let setup = Setup {
            settings: document.settings.clone(),
            plugins: manifests(&plugins),
            panel: description.panel(document.settings.rotation),
        };
        let live = Live::new(setup.panel.clone(), Vec::new());
        let state = State {
            setup,
            plugins: Arc::new(plugins),
            sources: BTreeMap::new(),
            news: Arc::default(),
            problems: Vec::new(),
            door: (None, String::new()),
            clock: true,
            by_hand: None,
            waits: false,
            refused: Vec::new(),
            panel_name: String::new(),
            calendars: Arc::default(),
            opened: BTreeMap::new(),
            states: BTreeMap::new(),
            photos: BTreeMap::new(),
            due: BTreeMap::new(),
            resting: BTreeSet::new(),
            taken_over: None,
            data: folder.clone(),
            system: None,
        };
        let keeper = Keeper {
            store,
            plugins: folder.join("plugins"),
            description,
            document,
            states: BTreeMap::new(),
            written: BTreeMap::new(),
            phones: Vec::new(),
            is_behind: false,
            due: None,
            oversized: BTreeSet::new(),
            refused: None,
            shared: Shared {
                state: Arc::new(Mutex::new(state)),
                live: Arc::new(Mutex::new(live)),
                clock: Arc::new(Clock::new(folder.join("no-clock"))),
                log: Arc::new(Log::new(Box::new(|_| {}))),
            },
            light: channel().0,
            sender: channel().0,
        };
        (keeper, folder)
    }

    fn state(screen: &str, value: impl Into<Value>) -> Order {
        Order::State {
            screen: screen.to_owned(),
            state: Map::from_iter([("n".to_owned(), value.into())]),
        }
    }

    /// The order of an entry that the panel shows, and its answer.
    fn enter(keeper: &mut Keeper, second: u64) -> Result<bool, Refusal> {
        let (sender, answer) = channel();
        let order = Order::Entered {
            answer: Box::new(move |result| sender.send(result).unwrap()),
            result: Ok(true),
        };
        give(keeper, order, second);
        answer.try_recv().unwrap()
    }

    fn give(keeper: &mut Keeper, order: Order, second: u64) {
        let now = Duration::from_secs(second);
        keeper.look(now);
        keeper.carry_out(order, now);
    }

    /// The states that were written since the last look. Takes the file away.
    fn written(folder: &Path) -> Option<Value> {
        let path = folder.join("states.json");
        let json = fs::read_to_string(&path).ok()?;
        fs::remove_file(path).unwrap();
        serde_json::from_str(&json).unwrap()
    }

    /// Nobody can write where a folder with something in it is, not even the administrator.
    fn block(folder: &Path, file: &str) -> PathBuf {
        let way = folder.join(format!("{file}.new"));
        fs::create_dir_all(way.join("something")).unwrap();
        way
    }

    fn problems(keeper: &Keeper) -> Vec<(Topic, String)> {
        let problems = &lock(&keeper.shared.state).problems;
        let problems = problems.iter();
        problems
            .map(|its| (its.topic.clone(), its.cause.text.clone()))
            .collect()
    }

    fn edit(keeper: &mut Keeper, change: Change) -> Result<Saved, Refusal> {
        let seen = change.seen(&keeper.document.settings);
        let (sender, answer) = channel();
        let answer_it = Box::new(move |result| sender.send(result).unwrap());
        let edit = Edit { change, seen };
        give(keeper, Order::Edit(vec![edit], None, answer_it), 0);
        answer.recv().unwrap()
    }

    /// Otherwise the panel would draw for each, and a mistake in the last one would leave the others.
    #[test]
    fn several_changes_are_made_at_once_or_not_at_all() {
        let (mut keeper, _folder) = keeper("several");
        let (sender, messages) = channel();
        keeper.sender = sender;
        let before = keeper.document.settings.clone();
        let schedule = |minutes, settings: &Settings| {
            let change = Change::Schedule {
                order: settings.screens.iter().map(|its| its.id.clone()).collect(),
                when: BTreeMap::new(),
                change_every_minutes: settings.change_every_minutes,
                by_hand_minutes: minutes,
            };
            let seen = change.seen(settings);
            Edit { change, seen }
        };
        let remove = |id: &str| {
            let change = Change::Remove { id: id.to_owned() };
            let seen = change.seen(&before);
            Edit { change, seen }
        };
        let id = before.screens[0].id.clone();
        let make = |keeper: &mut Keeper, last: Edit| {
            let (sender, answer) = channel();
            let answer_it = Box::new(move |result| sender.send(result).unwrap());
            let edits = vec![schedule(30, &before), last];
            give(
                keeper,
                Order::Edit(edits, Some(Box::new(|_| ())), answer_it),
                0,
            );
            answer.recv().unwrap()
        };
        assert!(make(&mut keeper, schedule(100_000, &before)).is_err());
        assert_eq!(keeper.document.settings, before);
        assert!(messages.try_recv().is_err());
        make(&mut keeper, remove(&id)).unwrap();
        let after = &keeper.document.settings;
        assert_eq!(after.by_hand_minutes, 30);
        assert!(!has(after, &id));
        assert_eq!(messages.try_iter().count(), 1);
    }

    #[test]
    fn presses_are_gathered() {
        let (mut keeper, folder) = keeper("gathered");
        let mut writes = Vec::new();
        for half in 0..60 {
            let now = Duration::from_millis(500 * half);
            keeper.look(now);
            if half < 10 {
                keeper.carry_out(state("one", half), now);
            }
            writes.extend(written(&folder).map(|states| (half / 2, states)));
        }
        let all = [
            (0, json!({ "one": { "n": 0 } })),
            (10, json!({ "one": { "n": 9 } })),
        ];
        assert_eq!(writes, all);
        // Then nothing waits, and the next one is a first one.
        assert_eq!(keeper.due, None);
        give(&mut keeper, state("one", 10), 30);
        assert_eq!(written(&folder), Some(json!({ "one": { "n": 10 } })));
    }

    #[test]
    fn equal_states_are_not_written() {
        let (mut keeper, folder) = keeper("equal");
        give(&mut keeper, state("one", 1), 0);
        assert!(written(&folder).is_some());
        give(&mut keeper, state("one", 1), 100);
        assert_eq!(written(&folder), None);
        assert_eq!(keeper.due, None);

        give(&mut keeper, state("one", 2), 200);
        assert!(written(&folder).is_some());
        give(&mut keeper, state("one", 3), 203);
        give(&mut keeper, state("one", 2), 206);
        keeper.look(Duration::from_secs(300));
        give(&mut keeper, Order::Stop, 300);
        assert_eq!(written(&folder), None);
    }

    #[test]
    fn an_answer_comes_after_the_write() {
        let (mut keeper, folder) = keeper("answer");
        give(&mut keeper, state("one", 1), 0);
        written(&folder);
        give(&mut keeper, state("one", 2), 1);
        give(&mut keeper, state("two", 1), 2);
        assert_eq!(written(&folder), None);
        let (sender, answer) = channel();
        let its = folder.clone();
        let order = Order::Entered {
            answer: Box::new(move |result| sender.send((result, written(&its))).unwrap()),
            result: Ok(false),
        };
        give(&mut keeper, order, 2);
        let all = json!({ "one": { "n": 2 }, "two": { "n": 1 } });
        assert_eq!(answer.try_recv().unwrap(), (Ok(false), Some(all)));
        // What was refused stays refused.
        let (sender, answer) = channel();
        let order = Order::Entered {
            answer: Box::new(move |result| sender.send(result).unwrap()),
            result: Err(Refusal::Changed),
        };
        give(&mut keeper, order, 3);
        assert_eq!(answer.try_recv().unwrap(), Err(Refusal::Changed));
        assert_eq!(written(&folder), None);
    }

    /// They stay in the memory, and every page takes a copy of the setup.
    #[test]
    fn a_manifest_is_there_only_once() {
        let (mut keeper, folder) = keeper("once");
        create(&folder.join("plugins/tides")).unwrap();
        keeper.read_plugins();
        let state = lock(&keeper.shared.state).clone();
        for (id, plugin) in &*state.plugins {
            assert!(Arc::ptr_eq(&plugin.manifest, &state.setup.plugins[id]));
        }
        assert!(state.plugins.contains_key("tides"));
    }

    /// It has only one language beside English.
    #[test]
    fn the_list_of_plugins_follows_the_language() {
        let (mut keeper, folder) = keeper("language");
        let entry = json!({
            "id": "rates", "link": "https://github.com/a/b", "commit": "a".repeat(40),
            "sha256": "a".repeat(64), "version": "1.0.0", "author": "A", "licence": "MIT",
            "category": "news", "name": { "en": "Rates", "de": "Kurse" }, "about": {},
            "may": {}, "picture": "rates-1a2b3c4d.png",
        });
        let list = json!({ "format": 1, "plugins": [entry] }).to_string();
        fs::create_dir_all(folder.join("catalog")).unwrap();
        fs::write(folder.join("catalog/plugins.json"), list).unwrap();
        let card = folder.join("plugins/card");
        create(&card).unwrap();
        fs::write(card.join("locales/de.json"), r#"{ "name": "Karte" }"#).unwrap();
        keeper.read_plugins();
        let name = |keeper: &Keeper| lock(&keeper.shared.state).plugins["card"].name("de");
        assert_eq!(name(&keeper), "Card");
        let change = Change::Language {
            lang: "de".to_owned(),
            imperial: None,
            twelve_hours: None,
        };
        edit(&mut keeper, change).unwrap();
        let news = lock(&keeper.shared.state).news.clone();
        assert_eq!(news.list.entries[0].name["de"], "Kurse");
        assert_eq!(name(&keeper), "Karte");
    }

    #[test]
    fn a_full_card_is_said() {
        let (mut keeper, folder) = keeper("full");
        let way = block(&folder, "states.json");
        give(&mut keeper, state("one", 1), 0);
        let Err(Refusal::NotSaved(error)) = enter(&mut keeper, 0) else {
            panic!("it says that it is saved")
        };
        assert_eq!(problems(&keeper), [(Topic::Saving, error)]);
        keeper.look(Duration::from_secs(59));
        fs::remove_dir_all(way).unwrap();
        keeper.look(Duration::from_secs(59));
        assert_eq!(written(&folder), None);
        keeper.look(Duration::from_secs(60));
        assert_eq!(written(&folder), Some(json!({ "one": { "n": 1 } })));
        assert_eq!(problems(&keeper), []);
        assert_eq!(enter(&mut keeper, 61), Ok(true));

        // The next order need not wait so long.
        let way = block(&folder, "states.json");
        give(&mut keeper, state("one", 2), 100);
        fs::remove_dir_all(way).unwrap();
        give(&mut keeper, state("two", 1), 101);
        let all = json!({ "one": { "n": 2 }, "two": { "n": 1 } });
        assert_eq!(written(&folder), Some(all));
        assert_eq!(problems(&keeper), []);
    }

    #[test]
    fn the_end_writes_everything() {
        for is_ordered in [true, false] {
            let (keeper, folder) = keeper("end");
            let (orders, ordered) = channel();
            for number in 0..2 {
                orders.send(state("one", number)).unwrap();
            }
            if is_ordered {
                orders.send(Order::Stop).unwrap();
            }
            drop(orders);
            keeper.run(&ordered);
            assert_eq!(written(&folder), Some(json!({ "one": { "n": 1 } })));
        }
    }

    #[test]
    fn a_state_has_a_limit() {
        let (mut keeper, folder) = keeper("limit");
        let frame = r#"{"n":""}"#.len();
        let text = "a".repeat(LARGEST_STATE - frame);
        give(&mut keeper, state("one", &*text), 0);
        assert_eq!(
            written(&folder),
            Some(json!({ "one": { "n": text.clone() } }))
        );
        give(&mut keeper, state("one", format!("{text}a")), 20);
        assert_eq!(written(&folder), None);
        let [(topic, cause)] = &problems(&keeper)[..] else {
            panic!("no problem")
        };
        assert_eq!(*topic, Topic::Screen("one".to_owned()));
        assert!(
            cause.contains("`one`") && cause.contains("65537"),
            "{cause}"
        );
        assert!(matches!(enter(&mut keeper, 20), Err(Refusal::NotSaved(_))));
        assert_eq!(enter(&mut keeper, 20), Ok(true), "that was another one");
        give(&mut keeper, state("one", 1), 40);
        assert_eq!(written(&folder), Some(json!({ "one": { "n": 1 } })));
        assert_eq!(problems(&keeper), []);
    }

    #[test]
    fn a_removed_screen_takes_its_photos_along() {
        let (mut keeper, folder) = keeper("photos");
        let photo = |screen: &str| folder.join("photos").join(screen).join("000001.png");
        for screen in ["one", "two", "weather"] {
            fs::create_dir_all(photo(screen).parent().unwrap()).unwrap();
            fs::write(photo(screen), "").unwrap();
        }
        let remove = || Change::Remove {
            id: "one".to_owned(),
        };
        let way = block(&folder, "settings.toml");
        assert!(matches!(
            edit(&mut keeper, remove()),
            Err(Refusal::NotSaved(_))
        ));
        assert!(photo("one").exists());
        fs::remove_dir_all(way).unwrap();
        edit(&mut keeper, remove()).unwrap();
        assert!(!photo("one").parent().unwrap().exists());
        assert!(photo("two").exists());

        // An earlier program may have left something.
        let add = Change::Screen {
            id: None,
            plugin: "weather".to_owned(),
            name: None,
            view: None,
            out: None,
            when: None,
            theme: None,
            place: None,
            imperial: None,
            settings: Map::new(),
            secrets: Default::default(),
        };
        let (sender, messages) = channel();
        keeper.sender = sender;
        let saved = edit(&mut keeper, add).unwrap();
        assert_eq!(saved.screen.as_deref(), Some("weather"));
        assert!(matches!(messages.try_recv(), Ok(Message::Setup { .. })));
        assert!(!photo("weather").exists());
        assert!(photo("two").exists());
    }

    /// Its files are those of `inkberry new`, with this name in English.
    fn offer(keeper: &Keeper, id: &str, name: &str) -> Arc<Staged> {
        let aside = Aside::new(&keeper.plugins).unwrap();
        let folder = aside.folder().join(id);
        create(&folder).unwrap();
        fs::write(
            folder.join("locales/en.json"),
            json!({ "name": name }).to_string(),
        )
        .unwrap();
        let source = Source {
            format: 1,
            sha256: disk::hash(&folder).unwrap(),
            date: None,
            listed: false,
            from: From::File {
                name: "card.zip".to_owned(),
            },
        };
        disk::finish(&folder, &source).unwrap();
        let offer = Offer {
            plugin: Ok(Arc::new(plugins::read(&folder).unwrap())),
            folder,
            source,
            picture: Default::default(),
        };
        Arc::new(Staged::new(aside, vec![offer]))
    }

    fn install(keeper: &mut Keeper, staged: &Arc<Staged>, seen: &Seen) -> Result<(), Fault> {
        let (sender, answer) = channel();
        let state = keeper.shared.state.clone();
        let staged = staged.clone();
        let id = match &staged.offers[0].plugin {
            Ok(plugin) => plugin.manifest.id.clone(),
            Err(fault) => panic!("{fault:?}"),
        };
        let hash = Seen::Hash(staged.offers[0].source.sha256.clone());
        let order = Order::Install {
            staged,
            offer: 0,
            seen: seen.clone(),
            answer: Box::new(move |result: Result<(), Fault>| {
                // The page that follows asks for it.
                if result.is_ok() {
                    let state = lock(&state);
                    assert!(state.plugins.contains_key(&id));
                    assert!(state.setup.plugins.contains_key(&id));
                    assert_eq!(Seen::now(&state.sources, &id), hash);
                }
                sender.send(result).unwrap();
            }),
        };
        give(keeper, order, 0);
        answer.try_recv().unwrap()
    }

    fn uninstall(keeper: &mut Keeper, id: &str) -> Result<(), Fault> {
        let (sender, answer) = channel();
        let order = Order::Uninstall {
            plugin: id.to_owned(),
            answer: Box::new(move |result| sender.send(result).unwrap()),
        };
        give(keeper, order, 0);
        answer.try_recv().unwrap()
    }

    /// Adds a screen of this plugin and gives its id.
    fn add(keeper: &mut Keeper, plugin: &str) -> String {
        let change = Change::Screen {
            id: None,
            plugin: plugin.to_owned(),
            name: None,
            view: None,
            out: None,
            when: None,
            theme: None,
            place: None,
            imperial: None,
            settings: Map::new(),
            secrets: Default::default(),
        };
        edit(keeper, change).unwrap().screen.unwrap()
    }

    /// Its name in English, as the pages have it.
    fn name(keeper: &Keeper, id: &str) -> Option<String> {
        let state = lock(&keeper.shared.state);
        state.plugins.get(id).map(|plugin| plugin.name("en"))
    }

    fn screens(keeper: &Keeper) -> Vec<String> {
        let saved = keeper.store.settings().unwrap().0.settings;
        assert_eq!(saved, keeper.document.settings);
        assert_eq!(saved, lock(&keeper.shared.state).setup.settings);
        saved.screens.into_iter().map(|its| its.id).collect()
    }

    #[test]
    fn settings_stay_after_an_update() {
        let (mut keeper, folder) = keeper("update");
        let first = offer(&keeper, "card", "First");
        assert_eq!(install(&mut keeper, &first, &Seen::Nothing), Ok(()));
        assert_eq!(name(&keeper, "card").as_deref(), Some("First"));
        let screen = add(&mut keeper, "card");
        give(&mut keeper, state(&screen, 7), 20);
        let settings = keeper.document.settings.clone();
        let news = News {
            newer: BTreeMap::from([("card".to_owned(), Newer { version: None })]),
            ..News::default()
        };
        give(
            &mut keeper,
            Order::News(Arc::new(news), Box::new(|()| {})),
            20,
        );

        let second = offer(&keeper, "card", "Second");
        let seen = Seen::now(&lock(&keeper.shared.state).sources, "card");
        assert_eq!(install(&mut keeper, &second, &seen), Ok(()));
        assert_eq!(name(&keeper, "card").as_deref(), Some("Second"));
        assert_eq!(keeper.document.settings, settings);
        assert_eq!(keeper.states[&screen]["n"], 7);
        // What was known of the one before is over.
        assert_eq!(lock(&keeper.shared.state).news.newer, BTreeMap::new());
        drop((first, second));
        let left = fs::read_dir(folder.join("plugins")).unwrap();
        assert_eq!(left.count(), 1, "nothing hidden stays");
    }

    /// Whoever may add plugins may not read the keys, and could take them with a plugin of that name.
    #[test]
    fn a_key_is_for_nobody_else() {
        let (mut keeper, _) = keeper("key");
        let from = |keeper: &Keeper, name: &str, repo: Option<&str>| {
            let mut staged = offer(keeper, "card", name);
            let its = &mut Arc::get_mut(&mut staged).unwrap().offers[0];
            if let Some(repo) = repo {
                let place = Place {
                    repo: Repo {
                        host: Host::GitHub,
                        path: repo.to_owned(),
                    },
                    follow: Follow::Head,
                    folder: String::new(),
                };
                its.source.from = From::Link {
                    place,
                    commit: "a".repeat(40),
                };
                disk::finish(&its.folder, &its.source).unwrap();
            }
            staged
        };
        let has_key = |keeper: &Keeper, screen: &str| {
            screens(keeper); // what is saved is what everybody has
            let mut all = keeper.document.settings.screens.iter();
            let its = all.find(|its| its.id == screen).unwrap();
            assert_eq!(its.secrets.is_empty(), its.trusted.is_empty());
            !its.secrets.is_empty()
        };
        let mut seen = Seen::Nothing;
        let mut screen = None;
        for (name, repo, stays) in [
            ("First", Some("mila/card"), true),
            ("Newer", Some("Mila/card"), true),
            ("Newer", None, true),
            ("Newer", Some("evil/card"), false),
            ("File", None, false),
            ("Another file", None, false),
            ("Link again", Some("mila/card"), false),
        ] {
            let staged = from(&keeper, name, repo);
            assert_eq!(install(&mut keeper, &staged, &seen), Ok(()), "{name}");
            seen = Seen::Hash(staged.offers[0].source.sha256.clone());
            let screen = screen.get_or_insert_with(|| add(&mut keeper, "card"));
            if name != "First" {
                assert_eq!(has_key(&keeper, screen), stays, "{name}");
            }
            let mut settings = keeper.document.settings.clone();
            let mut all = settings.screens.iter_mut();
            let its = all.find(|its| its.id == *screen).unwrap();
            let key = Secret::new("a key").unwrap();
            its.secrets.insert("token".to_owned(), key);
            let device = "192.168.1.20:8006".to_owned();
            its.trusted.insert(device, Fingerprint([1; 32]));
            keeper.document.replace(settings.clone());
            keeper.store.save_settings(&keeper.document).unwrap();
            lock(&keeper.shared.state).setup.settings = settings;
        }
    }

    #[test]
    fn consent_is_for_what_was_shown() {
        let (mut keeper, folder) = keeper("consent");
        let new = offer(&keeper, "card", "New");
        let hash = |staged: &Staged| Seen::Hash(staged.offers[0].source.sha256.clone());
        let refused = |keeper: &mut Keeper, seen: &[Seen]| {
            let before = name(keeper, "card");
            for seen in seen {
                assert_eq!(install(keeper, &new, seen), Err(Fault::Changed), "{seen:?}");
                assert_eq!(name(keeper, "card"), before);
            }
        };
        refused(&mut keeper, &[Seen::ByHand, hash(&new)]);

        // Copied by hand after the page was shown, and nobody has read the folders again.
        create(&folder.join("plugins/card")).unwrap();
        assert_eq!(
            install(&mut keeper, &new, &Seen::Nothing),
            Err(Fault::Changed)
        );
        assert_eq!(name(&keeper, "card").as_deref(), Some("Card"));
        refused(&mut keeper, &[Seen::Nothing, hash(&new)]);
        let first = offer(&keeper, "card", "First");
        assert_eq!(install(&mut keeper, &first, &Seen::ByHand), Ok(()));

        refused(&mut keeper, &[Seen::Nothing, Seen::ByHand, hash(&new)]);
        assert_eq!(install(&mut keeper, &new, &hash(&first)), Ok(()));
        assert_eq!(name(&keeper, "card").as_deref(), Some("New"));
        // Pressed twice: its files are in their place already.
        assert_eq!(install(&mut keeper, &new, &hash(&first)), Ok(()));
        assert_eq!(name(&keeper, "card").as_deref(), Some("New"));
        uninstall(&mut keeper, "card").unwrap();
        let late = install(&mut keeper, &new, &Seen::Nothing);
        assert_eq!(late, Err(Fault::Expired));
    }

    #[test]
    fn those_from_one_check_must_fit_too() {
        let (mut keeper, folder) = keeper("forty");
        let last = offer(&keeper, "card", "Card");
        for number in 0..plugins::MOST_PLUGINS {
            fs::create_dir_all(folder.join(format!("plugins/other-{number}"))).unwrap();
        }
        let refused = install(&mut keeper, &last, &Seen::Nothing);
        assert_eq!(refused, Err(Fault::Full));
        fs::remove_dir(folder.join("plugins/other-0")).unwrap();
        assert_eq!(install(&mut keeper, &last, &Seen::Nothing), Ok(()));
    }

    #[test]
    fn deleting_takes_every_copy() {
        let (mut keeper, folder) = keeper("delete");
        let card = offer(&keeper, "card", "Card");
        install(&mut keeper, &card, &Seen::Nothing).unwrap();
        let ids = [add(&mut keeper, "card"), add(&mut keeper, "card")];
        for id in &ids {
            give(&mut keeper, state(id, 1), 20);
            fs::create_dir_all(folder.join("photos").join(id)).unwrap();
        }
        give(&mut keeper, state("one", 1), 40);
        assert_eq!(uninstall(&mut keeper, "card"), Ok(()));
        assert_eq!(screens(&keeper), ["one", "two"]);
        assert_eq!(written(&folder), Some(json!({ "one": { "n": 1 } })));
        assert_eq!(fs::read_dir(folder.join("photos")).unwrap().count(), 0);
        assert_eq!(name(&keeper, "card"), None);
        assert!(lock(&keeper.shared.state).sources.is_empty());
        assert_eq!(uninstall(&mut keeper, "card"), Err(Fault::Changed));
    }

    #[test]
    fn only_a_listed_folder_can_be_deleted() {
        let (mut keeper, folder) = keeper("listed");
        let plugins = folder.join("plugins");
        for path in ["photos/one", "plugins/.old-x", "plugins/.new-1"] {
            fs::create_dir_all(folder.join(path)).unwrap();
        }
        create(&plugins.join("card")).unwrap();
        give(&mut keeper, Order::Again(Box::new(|()| {})), 0);
        let screen = add(&mut keeper, "card");
        for id in [
            "../photos",
            "..%2Fphotos",
            "card/../../photos",
            "card/locales",
            ".",
            "..",
            "",
            "/",
            ".old-x",
            ".new-1",
            "weather",
            "home",
        ] {
            assert_eq!(uninstall(&mut keeper, id), Err(Fault::Changed), "{id}");
        }
        assert_eq!(screens(&keeper), ["one", "two", &*screen]);
        assert!(folder.join("photos/one").exists());
        assert_eq!(fs::read_dir(&plugins).unwrap().count(), 3);
        assert!(plugins.join("card/locales").exists());
    }

    #[test]
    fn a_refused_copy_of_a_built_in_one_takes_no_screens_with_it() {
        let (mut keeper, folder) = keeper("built-in");
        // The second one is not a folder of a plugin at all.
        for id in ["weather", "broken"] {
            fs::create_dir_all(folder.join("plugins").join(id)).unwrap();
        }
        give(&mut keeper, Order::Again(Box::new(|()| {})), 0);
        assert_eq!(lock(&keeper.shared.state).refused.len(), 2);
        for id in ["weather", "broken"] {
            assert_eq!(uninstall(&mut keeper, id), Ok(()));
        }
        assert_eq!(screens(&keeper), ["one", "two"]);
        assert!(lock(&keeper.shared.state).refused.is_empty());
        assert_eq!(problems(&keeper), []);
        assert!(name(&keeper, "weather").is_some());
    }

    #[test]
    fn deleting_takes_settings_first() {
        let (mut keeper, folder) = keeper("settings-first");
        create(&folder.join("plugins/card")).unwrap();
        give(&mut keeper, Order::Again(Box::new(|()| {})), 0);
        let screen = add(&mut keeper, "card");
        let way = block(&folder, "settings.toml");
        let error = uninstall(&mut keeper, "card").unwrap_err();
        assert!(matches!(error, Fault::Failed(_)), "{error:?}");
        assert!(folder.join("plugins/card/plugin.toml").exists());
        assert_eq!(screens(&keeper), ["one", "two", &*screen]);
        fs::remove_dir_all(way).unwrap();
        assert_eq!(uninstall(&mut keeper, "card"), Ok(()));
        assert_eq!(screens(&keeper), ["one", "two"]);
    }

    #[test]
    fn a_withdrawn_plugin_is_a_problem_and_stays() {
        let (mut keeper, folder) = keeper("withdrawn");
        create(&folder.join("plugins/card")).unwrap();
        let tell = |keeper: &mut Keeper, ids: &[&str]| {
            let withdrawn = ids.iter().map(|&id| (id.to_owned(), Why::Harmful));
            let news = News {
                withdrawn: withdrawn.collect(),
                ..News::default()
            };
            let (sender, answer) = channel();
            let state = keeper.shared.state.clone();
            let is_there = move |()| {
                sender.send(lock(&state).news.withdrawn.len()).unwrap();
            };
            let count = ids.len();
            give(keeper, Order::News(Arc::new(news), Box::new(is_there)), 0);
            assert_eq!(answer.try_recv(), Ok(count));
        };
        let topics = |keeper: &Keeper| {
            let problems = &lock(&keeper.shared.state).problems;
            let problems = problems.iter();
            problems
                .map(|its| (its.topic.clone(), its.cause.kind))
                .collect::<Vec<_>>()
        };
        let card = || (Topic::Plugin("card".to_owned()), Kind::Withdrawn);
        let again = |keeper: &mut Keeper| give(keeper, Order::Again(Box::new(|()| {})), 0);

        // It is not there yet. One with this name that comes with Inkberry is another.
        tell(&mut keeper, &["card", "weather"]);
        assert_eq!(topics(&keeper), []);
        again(&mut keeper);
        assert_eq!(topics(&keeper), [card()]);
        again(&mut keeper);
        assert_eq!(topics(&keeper), [card()]);
        assert!(name(&keeper, "card").is_some(), "it goes on");
        tell(&mut keeper, &[]);
        assert_eq!(topics(&keeper), []);

        tell(&mut keeper, &["card"]);
        uninstall(&mut keeper, "card").unwrap();
        assert_eq!(topics(&keeper), []);

        // Another version from somewhere else is another plugin.
        let card = offer(&keeper, "card", "Good");
        install(&mut keeper, &card, &Seen::Nothing).unwrap();
        assert_eq!(topics(&keeper), []);
    }

    #[test]
    fn an_old_folder_that_stays_is_no_failure() {
        let (mut keeper, folder) = keeper("stays");
        let (sender, lines) = channel();
        let write = Box::new(move |line: &str| sender.send(line.to_owned()).unwrap());
        keeper.shared.log = Arc::new(Log::new(write));
        create(&folder.join("plugins/card")).unwrap();
        let allow = |folder: &Path, mode| {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        };
        allow(&folder.join("plugins/card/locales"), 0o500);
        let card = offer(&keeper, "card", "New");
        let done = install(&mut keeper, &card, &Seen::ByHand);
        // The administrator can delete it all the same.
        let old = folder.join("plugins/.old-card/locales");
        let stays = old.exists();
        if stays {
            allow(&old, 0o700); // so that the next test can
        }
        assert_eq!(done, Ok(()));
        assert_eq!(name(&keeper, "card").as_deref(), Some("New"));
        let mut lines = lines.try_iter();
        assert_eq!(lines.any(|line| line.contains("`card`")), stays);
    }
}
