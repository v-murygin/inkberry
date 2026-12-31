//! Owns the folder with settings, states and phones. It works on one thread, so everything is
//! written in the order in which it happened, and a slow card holds up nobody but the next change.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use inkberry_core::Map;
use inkberry_core::app::Setup;
use inkberry_core::change::{Edit, Refusal};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::Description;
use inkberry_core::settings::{Document, Settings};

use crate::board::Shared;
use crate::languages::LOCALES;
use crate::light::Signal;
use crate::photos::Photos;
use crate::plugins::{self, Plugin};
use crate::problems::{Cause, Kind, Topic};
use crate::run::{Message, draws, screen_title};
use crate::store::Store;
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
            Order::Edit(edit, answer) => {
                let _ = self.save(now); // the problems say why not
                self.edit(*edit, answer, now);
            }
            Order::Phones(phones) => {
                self.phones = phones;
                let saved = self.store.save_phones(&self.phones);
                let _ = self.note(saved, now);
            }
            Order::Again(answer) => {
                self.read_plugins();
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

    fn edit(&mut self, edit: Edit, answer: Answer<Result<Saved, Refusal>>, now: Duration) {
        let old = lock(&self.shared.state).setup.clone();
        let langs: Vec<_> = LOCALES.iter().map(|(lang, _)| *lang).collect();
        let settings = match edit.apply(&old, &langs, &themes::names()) {
            Ok(settings) => settings,
            Err(refusal) => return answer(Err(refusal)),
        };
        let mut document = self.document.clone();
        document.replace(settings.clone());
        let saved = self.store.save_settings(&document);
        if let Err(error) = self.note(saved, now) {
            return answer(Err(Refusal::NotSaved(error)));
        }
        self.document = document;
        self.note_settings();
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
        let setup = Setup {
            settings,
            panel,
            ..old
        };
        let word = draws(move |draws| answer(Ok(Saved { screen: new, draws })));
        self.renew(setup, Some(word));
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    use inkberry_core::change::Change;
    use inkberry_core::panel::known;
    use serde_json::{Value, json};

    use super::*;
    use crate::board::{Clock, Log};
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
        let (plugins, _) = plugins::all(&folder.join("plugins"));
        let description = known().swap_remove(0);
        let setup = Setup {
            settings: document.settings.clone(),
            plugins: manifests(&plugins),
            panel: description.panel(document.settings.rotation),
        };
        let live = Live::new(setup.panel.clone(), Vec::new());
        let state = State {
            setup,
            plugins: Arc::new(plugins),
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
            taken_over: None,
            data: folder.clone(),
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
        let edit = Box::new(Edit { change, seen });
        give(keeper, Order::Edit(edit, answer_it), 0);
        answer.recv().unwrap()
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
        };
        let (sender, messages) = channel();
        keeper.sender = sender;
        let saved = edit(&mut keeper, add).unwrap();
        assert_eq!(saved.screen.as_deref(), Some("weather"));
        assert!(matches!(messages.try_recv(), Ok(Message::Setup { .. })));
        assert!(!photo("weather").exists());
        assert!(photo("two").exists());
    }
}
