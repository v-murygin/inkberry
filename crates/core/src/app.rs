//! The state machine: it takes the time and one event, and answers with effects.

use std::collections::BTreeMap;
use std::mem;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Map;
use crate::buttons::{Buttons, Press, meaning};
use crate::data::Shared;
use crate::i18n;
use crate::job::{JobError, PluginEvent};
use crate::manifest::{Action, Format, Manifest, Ready};
use crate::panel::Panel;
use crate::schedule::{Fetching, MINUTE, Step};
use crate::settings::{FIRST_LOOK, Screen, Settings, look};

/// If a refresh takes longer than this, a press of Next waits for more of them.
const SLOW: Duration = Duration::from_secs(5);
const NEXT_WAITS: Duration = Duration::from_secs(1);
/// The pause after a failed job, and after so many of them in a row.
const RETRY: Duration = MINUTE;
const PATIENCE: u32 = 3;
const LONG_RETRY: Duration = Duration::from_secs(30 * 60);
const WEATHER_MINUTES: u32 = 30;
pub const CALENDAR_MINUTES: u32 = 60;
/// How often to look whether the wall clock is set.
const CLOCK_CHECK: Duration = Duration::from_secs(5);
/// How long the last picture stays without a clock.
const NO_CLOCK: Duration = Duration::from_secs(3 * 60);
/// How long Home stays, and how long if a phone needs its code.
const HOME: Duration = MINUTE;
const HOME_FOR_CODE: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    /// Since the start of the program.
    pub steady: Duration,
    /// The wall clock, once it is set.
    pub wall: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub settings: Settings,
    /// By their ids.
    pub plugins: BTreeMap<String, Manifest>,
    pub panel: Panel,
}

/// What a picture is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// By its id.
    Screen(String),
    Home,
    Notice(Notice),
}

/// Why the panel shows no screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// No screen in the list, or none has anything to show yet.
    Start,
    NoClock,
    /// The data of no screen have arrived.
    NoData,
    /// No screen can be shown, at least one because it fails.
    Broken,
}

impl Page {
    /// The id of the screen, if it is one.
    pub fn screen(&self) -> Option<&str> {
        match self {
            Page::Screen(id) => Some(id),
            Page::Home | Page::Notice(_) => None,
        }
    }

    /// For the log.
    pub fn name(&self) -> &str {
        match self {
            Page::Screen(id) => id,
            Page::Home => "home",
            Page::Notice(_) => "notice",
        }
    }
}

/// A screen on Home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    /// Its id.
    pub screen: String,
    /// The one that opens it from Home.
    pub button: Option<String>,
    /// So many of the first button reach it from Home.
    pub presses: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Tick,
    Button {
        /// In the row, from 0.
        place: usize,
        down: bool,
    },
    Command(Command),
    Job(Result<Drawn, JobError>),
    /// The refresh of the panel is over.
    Shown {
        ok: bool,
    },
    /// The fetch has ended.
    Data {
        feed: Feed,
        ok: bool,
    },
    /// Settings, plugins or the panel have changed.
    Setup {
        setup: Box<Setup>,
        /// By the screen's id. With them all data is new as well: another sample.
        states: Option<BTreeMap<String, Map>>,
    },
    /// A phone has used the code on the panel.
    SignedIn,
    /// The address of the board has changed.
    Door,
    /// Someone wants these data fetched now. The panel need not refresh for it.
    Renew(Feed),
}

/// What a page can ask for without buttons.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Command {
    Next,
    /// A screen, by its id.
    Show(String),
    /// An action of the screen on the panel, by its id.
    Action(String),
    Refresh,
    Home,
    /// Go on with the list now.
    List,
    /// A phone needs the code. Not new: the one on the panel counts, Home only stays longer.
    Code {
        new: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// A hash of the picture; none if the screen has nothing to show.
    pub picture: Option<u64>,
    pub state: Map,
    /// The item that each action refers to, by the action's id.
    pub items: Map,
    /// The page that was drawn, from 0.
    pub page: usize,
    /// How many there are, at least 1.
    pub pages: usize,
}

/// Something to fetch.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feed {
    /// Of the place of this screen, by its id; none: of that of the panel.
    Weather(Option<String>),
    /// All of them together.
    Calendars,
    Source {
        /// The id of the screen, whose settings can be part of the address.
        screen: String,
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Never a second one before the first has ended.
    Run(Box<Job>),
    /// Show the picture of the last job.
    Show {
        fast: bool,
    },
    /// On while something is done that a press asked for.
    Light(bool),
    /// Comes on top of the light and leaves it as it was.
    Blink(Blink),
    Fetch(Feed),
    /// The state of a screen has changed.
    Save {
        /// Its id.
        screen: String,
        state: Map,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Blink {
    /// Two blinks.
    Refused,
    /// Three blinks.
    Failed,
}

/// A picture to make. The main loop adds the plugin's files and its data.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub page: Page,
    pub event: PluginEvent,
    /// The Unix epoch as long as the clock is not set.
    pub now: Timestamp,
    pub view: Option<String>,
    /// Of the pages that the screen has, from 0.
    pub page_number: usize,
    /// Complete, from `Manifest::settings_with`.
    pub settings: Map,
    pub state: Map,
    /// One label for each button; none if there is no line.
    pub line: Vec<Label>,
    /// Only for Home.
    pub tiles: Vec<Tile>,
    /// Whether Home or a notice needs another code than the last one.
    pub new_code: bool,
}

/// A button's name and what it does here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub button: String,
    pub meaning: Meaning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meaning {
    Next,
    Home,
    /// Counts from 1, the most important action first.
    Action(usize),
    /// By the screen's id.
    Screen(String),
    Refresh,
    Nothing,
}

/// Decides what the panel shows. It never reads a clock and never waits.
pub struct App {
    setup: Setup,
    /// That of the panel.
    zone: TimeZone,
    /// Whether there has been an event.
    started: bool,
    /// The time of the last event.
    now: Now,
    /// By the screen's id.
    memories: BTreeMap<String, Memory>,
    /// The same for Home and notices.
    own: Memory,
    /// Only those that screens in the list need.
    feeds: BTreeMap<Feed, Fetching>,
    buttons: Buttons,
    /// What the buttons that are down will do, by their places.
    pressed: BTreeMap<usize, Aims>,

    by_hand: Option<Choice>,
    /// Lies over the choice by hand and the list as long as it is open.
    home: Option<Home>,
    /// The next picture of Home or a notice needs another code.
    new_code: bool,
    /// When a notice may say that the clock is not set.
    clock_waits: Duration,
    /// Set until the choice by hand has given a picture or an error.
    attempt: Option<Attempt>,
    /// The list's own screen, and since when.
    listed: Option<String>,
    listed_since: Duration,

    /// The last press that came while the panel was drawing.
    remembered: Option<Aim>,
    /// A script's action that has not begun.
    action: Option<ScriptAction>,
    running: Option<Running>,
    /// Whether the panel is drawing, and if so whether for a press.
    drawing: Option<bool>,
    picture: Option<Picture>,
    /// The last screen on the panel, which returns after Home if the time of none is now.
    last: Option<String>,
    /// The hash of what the panel shows; none if that is not known.
    shown: Option<u64>,

    /// A press waits for its picture.
    asked: bool,
    /// A new setup waits for its picture.
    renewed: bool,
    /// The job waits for fetches that run, because someone asked for new data.
    refreshing: bool,
    /// Until then more presses of Next can come.
    next_waits: Duration,
    /// When the panel may refresh again without a press.
    rested: Duration,

    lit: bool,
    blinks: Vec<Blink>,
    effects: Vec<Effect>,
}

/// What is known about a screen.
#[derive(Default)]
struct Memory {
    state: Map,
    /// What was chosen by hand.
    spot: Spot,
    /// The step in which there is nothing to show.
    empty: Option<Step>,
    /// Failed jobs in a row, and when to try again.
    failures: u32,
    retry: Duration,
}

/// What of a screen is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Spot {
    /// None: the first one at this time of day.
    view: Option<String>,
    /// From 0.
    page_number: usize,
}

#[derive(Clone)]
struct Choice {
    screen: String,
    since: Duration,
}

#[derive(Clone, Copy)]
struct Home {
    for_code: bool,
    /// Since when it is on the panel.
    shown: Option<Duration>,
}

impl Home {
    fn end(&self) -> Option<Duration> {
        let stays = if self.for_code { HOME_FOR_CODE } else { HOME };
        self.shown.map(|shown| shown + stays)
    }
}

/// A choice by hand that may prove to have nothing to show.
struct Attempt {
    before: Option<Choice>,
    /// Home, if it was chosen there.
    home: Option<Home>,
    /// For Next, which then goes on: where it began.
    next_from: Option<Page>,
}

/// What a press will do, decided when the button goes down.
enum Aim {
    Next,
    /// A screen, by its id.
    Choose(String),
    BackToList,
    Refresh,
    Act(Act),
    Home {
        new_code: bool,
        for_code: bool,
    },
}

/// What a button does when it is pressed shortly and when it is held; none: nothing.
struct Aims {
    short: Option<Aim>,
    hold: Option<Aim>,
}

/// An action with what it refers to in the picture that the user saw.
struct Act {
    screen: String,
    action: Action,
    /// What to show then.
    spot: Spot,
    item: Option<Value>,
}

struct ScriptAction {
    screen: String,
    event: PluginEvent,
    /// Another press came later: only the state counts.
    old: bool,
}

struct Running {
    page: Page,
    spot: Spot,
    /// None for Home and notices.
    step: Option<Step>,
    /// Only on Home.
    tiles: Vec<Tile>,
    is_action: bool,
    /// Data have arrived for the first time since it started.
    outdated: bool,
    /// Started before the last press or setup: only the state counts.
    old: bool,
    /// Not even the state counts.
    forgotten: bool,
}

/// What is on the panel or being drawn there.
struct Picture {
    page: Page,
    spot: Spot,
    /// How many pages the screen has.
    pages: usize,
    /// None for Home and notices.
    step: Option<Step>,
    items: Map,
    /// Only on Home.
    tiles: Vec<Tile>,
    /// Something but time has changed since.
    outdated: bool,
}

impl Setup {
    /// The screens whose plugins exist.
    pub fn list(&self) -> impl Iterator<Item = (&Screen, &Manifest)> {
        let screens = self.settings.screens.iter();
        screens.filter_map(|screen| Some((screen, self.plugins.get(&screen.plugin)?)))
    }

    /// None if it is not in the list or its plugin does not exist.
    pub fn screen(&self, id: &str) -> Option<(&Screen, &Manifest)> {
        self.list().find(|(screen, _)| screen.id == id)
    }

    /// That of the panel, for the schedule. UTC if there is no place or its time zone is unknown.
    pub fn zone(&self) -> TimeZone {
        i18n::zone(&self.settings.locale().time_zone).unwrap_or(TimeZone::UTC)
    }

    /// That of all dates and times on the page of a screen, which may have a place of its own.
    pub fn zone_of(&self, screen: &Screen, manifest: &Manifest) -> TimeZone {
        let locale = self.settings.locale_of(screen, manifest);
        i18n::zone(&locale.time_zone).unwrap_or(TimeZone::UTC)
    }

    /// The look of Home and notices: that of the first screen. `known` as for `look`.
    pub fn own_look<'a>(&'a self, known: &[&'a str]) -> &'a str {
        let first = self.list().next();
        first.map_or(FIRST_LOOK, |(screen, manifest)| {
            look(screen, manifest, known)
        })
    }

    /// How long the panel takes for a press.
    pub fn refresh_time(&self) -> Duration {
        let fast = self.panel.fast.filter(|_| self.settings.fast);
        fast.unwrap_or(self.panel.normal)
    }
}

/// What a screen needs, and every how many minutes. Without calendars in the settings there is
/// nothing to fetch for them.
pub fn feeds(settings: &Settings, screen: &Screen, manifest: &Manifest) -> Vec<(Feed, u32)> {
    let weather = manifest.uses.contains(&Shared::Weather);
    let weather = weather.then(|| (weather_of(screen), WEATHER_MINUTES));
    let calendars = manifest.uses.contains(&Shared::Calendars) && !settings.calendars.is_empty();
    let calendars = calendars.then_some((Feed::Calendars, CALENDAR_MINUTES));
    let sources = manifest.sources.iter().map(|source| {
        let feed = Feed::Source {
            screen: screen.id.clone(),
            name: source.name.clone(),
        };
        (feed, source.every_minutes)
    });
    let shared = weather.into_iter().chain(calendars);
    shared.chain(sources).collect()
}

/// The feed with the weather of a screen.
pub fn weather_of(screen: &Screen) -> Feed {
    Feed::Weather(screen.place.as_ref().map(|_| screen.id.clone()))
}

/// Whether a page with these feeds cannot be drawn because of what has failed: any of its own
/// sources, or weather and calendars together.
pub fn lacks_data(feeds: &[Feed], has_failed: impl Fn(&Feed) -> bool) -> bool {
    let is_own = |feed: &&Feed| matches!(feed, Feed::Source { .. });
    let (own, shared): (Vec<_>, Vec<_>) = feeds.iter().partition(is_own);
    own.into_iter().any(&has_failed) || !shared.is_empty() && shared.into_iter().all(has_failed)
}

/// Whether data that were fetched for one setup are right for another.
pub fn same_data(feed: &Feed, old: &Setup, new: &Setup) -> bool {
    match feed {
        Feed::Weather(None) => old.settings.place == new.settings.place,
        Feed::Weather(Some(screen)) => {
            let place = |setup: &Setup| setup.screen(screen).map(|(its, _)| its.place.clone());
            place(old) == place(new)
        }
        Feed::Calendars => {
            old.settings.calendars == new.settings.calendars && old.zone() == new.zone()
        }
        Feed::Source { screen, name } => {
            let both = old.screen(screen).zip(new.screen(screen));
            both.is_some_and(|((before, its), (screen, manifest))| {
                // The days of its events are those of a zone.
                let mut sources = manifest.sources.iter();
                let is_calendar =
                    sources.any(|its| its.name == *name && its.format == Format::Calendar);
                let is_same_zone = || old.zone_of(before, its) == new.zone_of(screen, manifest);
                before.plugin == screen.plugin
                    && (!is_calendar || is_same_zone())
                    && its.sources == manifest.sources
                    && its.settings_with(&before.settings)
                        == manifest.settings_with(&screen.settings)
            })
        }
    }
}

impl App {
    /// Takes the saved states by the screen's id. The first event starts it.
    pub fn new(setup: Setup, states: BTreeMap<String, Map>) -> App {
        let mut app = App {
            setup: setup.clone(),
            zone: setup.zone(),
            started: false,
            now: Now {
                steady: Duration::ZERO,
                wall: None,
            },
            memories: BTreeMap::new(),
            own: Memory::default(),
            feeds: BTreeMap::new(),
            buttons: Buttons::default(),
            pressed: BTreeMap::new(),
            by_hand: None,
            home: None,
            new_code: false,
            clock_waits: NO_CLOCK,
            attempt: None,
            listed: None,
            listed_since: Duration::ZERO,
            remembered: None,
            action: None,
            running: None,
            drawing: None,
            picture: None,
            last: None,
            shown: None,
            asked: false,
            renewed: false,
            refreshing: false,
            next_waits: Duration::ZERO,
            rested: Duration::ZERO,
            lit: false,
            blinks: Vec::new(),
            effects: Vec::new(),
        };
        app.renew(setup, Some(states));
        app
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// What is on the panel or being drawn there.
    pub fn on_panel(&self) -> Option<&Page> {
        self.picture.as_ref().map(|picture| &picture.page)
    }

    /// Which of its views is on the panel or being drawn there.
    pub fn view(&self) -> Option<&str> {
        self.picture.as_ref()?.spot.view.as_deref()
    }

    /// What each button does now, also if the line in the picture is off. Empty before the first
    /// picture.
    pub fn buttons(&self) -> Vec<Label> {
        let Some(picture) = &self.picture else {
            return Vec::new();
        };
        let screen = picture.page.screen();
        match screen.and_then(|id| self.setup.screen(id)) {
            Some((_, manifest)) => self.labels(manifest),
            None => self.own_labels(&picture.page, &picture.tiles),
        }
    }

    /// Whether the screen on the panel was chosen by hand, and until when, on the clock of
    /// `Now::steady`. `Some(None)`: until another choice.
    pub fn by_hand(&self) -> Option<Option<Duration>> {
        self.by_hand.as_ref().map(|choice| self.end_of(choice))
    }

    /// That of a screen in the list, by its id.
    pub fn state(&self, screen: &str) -> Option<&Map> {
        self.memories.get(screen).map(|memory| &memory.state)
    }

    /// Asks for a picture that does not go to the panel: a screen in its first view, as `setup`
    /// would show it. Changes nothing. None: `setup` has no such screen, or the clock is not set.
    pub fn draft(&self, setup: Setup, screen: &str, now: Now) -> Option<Job> {
        let state = self.state(screen);
        let state = state.filter(|_| same_plugin(&self.setup, &setup, screen));
        let states = state.map(|state| (screen.to_owned(), state.clone()));
        let mut other = App::new(setup, states.into_iter().collect());
        other.now = now;
        other.screen_job(screen, PluginEvent::Draw)
    }

    /// By its id.
    fn screen_on_panel(&self) -> Option<&str> {
        self.on_panel()?.screen()
    }

    /// Whether these data have arrived and still fit the setup.
    pub fn has_data(&self, feed: &Feed) -> bool {
        let fetching = self.feeds.get(feed);
        fetching.is_some_and(|fetching| !fetching.is_missing())
    }

    pub fn handle(&mut self, now: Now, event: Event) -> Vec<Effect> {
        self.started = true;
        self.now = now;
        self.end_empty_steps();
        while let Some(press) = self.buttons.tick(now.steady) {
            self.fire(press);
        }
        match event {
            Event::Tick => {}
            Event::Button { place, down: true } => self.button_down(place),
            Event::Button { place, down: false } => {
                if let Some(press) = self.buttons.change(place, false, now.steady, false) {
                    self.fire(press);
                }
            }
            Event::Command(Command::Code { new: false }) if self.has_code() => {
                if let Some(home) = &mut self.home {
                    home.for_code = true;
                }
            }
            Event::Command(command) => {
                let aim = self.command(command);
                self.press(aim);
            }
            Event::Job(result) => self.job_ended(result),
            Event::Shown { ok } => self.shown(ok),
            Event::Data { feed, ok } => self.data(&feed, ok),
            Event::Setup { setup, states } => self.renew(*setup, states),
            Event::SignedIn => {
                self.home.take_if(|home| home.for_code);
            }
            Event::Door => self.renew_address(),
            Event::Renew(feed) => {
                if let Some(fetching) = self.feeds.get_mut(&feed) {
                    fetching.ask();
                }
            }
        }
        if now.wall.is_some() {
            self.fetch();
            self.check_choice();
            self.check_list();
        }
        self.home
            .take_if(|home| home.end().is_some_and(|end| end <= now.steady));
        self.start();
        self.answer()
    }

    /// How long until the next `Tick`: the first at once, others no later than the next full minute,
    /// and without a wall clock only a few seconds.
    pub fn wait(&self, now: Now) -> Duration {
        let minute = |now: Now| now.wall.map(|wall| wall.as_second().div_euclid(60));
        if !self.started || minute(now) != minute(self.now) {
            return Duration::ZERO;
        }
        let longest = now.wall.map_or(CLOCK_CHECK, |wall| {
            let passed = wall.as_nanosecond().rem_euclid(MINUTE.as_nanos() as i128);
            MINUTE - Duration::from_nanos(passed as u64)
        });
        // Later than the last event, not than `now`: nothing that came in between may be missed.
        let next = self.deadlines().filter(|&at| at > self.now.steady).min();
        next.map_or(longest, |at| longest.min(at.saturating_sub(now.steady)))
    }

    fn deadlines(&self) -> impl Iterator<Item = Duration> {
        let every = MINUTE * self.setup.settings.change_every_minutes;
        let retries = self.memories.values().map(|memory| memory.retry);
        let fetches = self.feeds.values().map(Fetching::due);
        let choice = self.by_hand.as_ref().and_then(|choice| self.end_of(choice));
        let home = self.home.as_ref().and_then(Home::end);
        [
            self.next_waits,
            self.rested,
            self.listed_since + every,
            self.own.retry,
            self.clock_waits,
        ]
        .into_iter()
        .chain(retries)
        .chain(fetches)
        .chain(choice)
        .chain(home)
        .chain(self.buttons.due())
    }

    /// The effects of one event, with the light before the blinks.
    fn answer(&mut self) -> Vec<Effect> {
        let light = !self.pressed.is_empty()
            || self.remembered.is_some()
            || self.asked
            || self.drawing == Some(true);
        let changed = mem::replace(&mut self.lit, light) != light;
        let light = changed.then_some(Effect::Light(light));
        let blinks = self.blinks.drain(..).map(Effect::Blink);
        light
            .into_iter()
            .chain(blinks)
            .chain(self.effects.drain(..))
            .collect()
    }
}

/// Presses.
impl App {
    fn button_down(&mut self, place: usize) {
        let meaning = |press| meaning(press, &self.setup.settings, &self.setup.panel);
        let hold = meaning(Press::Hold(place));
        let holds = hold != Meaning::Nothing;
        let is_on_home = self.on_panel() == Some(&Page::Home);
        let short = match meaning(Press::Short(place)) {
            Meaning::Next => self.aim(Meaning::Next),
            _ if is_on_home => self.aim_at_tile(place),
            meaning => self.aim(meaning),
        };
        let aims = Aims {
            short,
            hold: self.aim(hold),
        };
        if aims.short.is_none() && aims.hold.is_none() {
            return self.press(None);
        }
        self.buttons.change(place, true, self.now.steady, holds);
        self.pressed.insert(place, aims);
    }

    fn fire(&mut self, press: Press) {
        let (Press::Short(place) | Press::Hold(place)) = press;
        if let Some(aims) = self.pressed.remove(&place) {
            self.press(match press {
                Press::Short(_) => aims.short,
                Press::Hold(_) => aims.hold,
            });
        }
    }

    fn command(&self, command: Command) -> Option<Aim> {
        match command {
            Command::Next => self.aim(Meaning::Next),
            Command::Refresh => self.aim(Meaning::Refresh),
            Command::Home => self.aim(Meaning::Home),
            Command::List => Some(Aim::BackToList).filter(|aim| self.is_possible(aim)),
            Command::Code { new: new_code } => Some(Aim::Home {
                new_code,
                for_code: true,
            }),
            Command::Show(screen) => Some(Aim::Choose(screen)).filter(|aim| self.is_possible(aim)),
            Command::Action(id) => {
                self.aim_at(|actions| actions.iter().find(|action| action.id == id))
            }
        }
    }

    /// None if it can do nothing now.
    fn aim(&self, meaning: Meaning) -> Option<Aim> {
        let aim = match meaning {
            Meaning::Next => Aim::Next,
            Meaning::Screen(id) => match &self.by_hand {
                Some(choice) if choice.screen == id => Aim::BackToList,
                _ => Aim::Choose(id),
            },
            Meaning::Refresh => Aim::Refresh,
            Meaning::Action(number) => return self.aim_at(|actions| actions.get(number - 1)),
            Meaning::Home => Aim::Home {
                new_code: true,
                for_code: false,
            },
            Meaning::Nothing => return None,
        };
        Some(aim).filter(|aim| self.is_possible(aim))
    }

    /// At the tile of a button on Home.
    fn aim_at_tile(&self, place: usize) -> Option<Aim> {
        let tiles = &self.picture.as_ref()?.tiles;
        let tile = tiles.get(place.checked_sub(1)?)?;
        tile.button.as_ref()?;
        Some(Aim::Choose(tile.screen.clone())).filter(|aim| self.is_possible(aim))
    }

    /// At an action of the picture on the panel.
    fn aim_at(&self, find: impl Fn(&[Action]) -> Option<&Action>) -> Option<Aim> {
        let picture = self.picture.as_ref()?;
        let screen = picture.page.screen()?;
        let (_, manifest) = self.setup.screen(screen)?;
        let action = find(&manifest.actions)?;
        if self.drawing.is_some() && !action.repeat {
            return None;
        }
        let Spot { view, page_number } = picture.spot.clone();
        let pages = picture.pages;
        let turned_to = |page_number| Spot {
            view: view.clone(),
            page_number,
        };
        let spot = match action.does {
            Some(Ready::SwitchView) => Spot {
                view: manifest.view_after(view.as_deref()).map(str::to_owned),
                page_number: 0,
            },
            Some(Ready::NextPage | Ready::PreviousPage) if pages < 2 => return None,
            Some(Ready::NextPage) => turned_to((page_number + 1) % pages),
            Some(Ready::PreviousPage) => turned_to((page_number + pages - 1) % pages),
            Some(Ready::Refresh) | None => picture.spot.clone(),
        };
        let aim = Aim::Act(Act {
            screen: screen.to_owned(),
            action: action.clone(),
            spot,
            item: picture.items.get(&action.id).cloned(),
        });
        Some(aim).filter(|aim| self.is_possible(aim))
    }

    fn is_possible(&self, aim: &Aim) -> bool {
        let is_acting = || {
            let running = self.running.as_ref();
            self.action.is_some() || running.is_some_and(|job| job.is_action)
        };
        // Home also explains a missing clock.
        (self.now.wall.is_some() || matches!(aim, Aim::Home { .. }))
            && match aim {
                Aim::Next => {
                    let here = self.here();
                    self.next_from(here.as_ref(), here.as_ref()).is_some()
                }
                Aim::Choose(screen) => self.setup.screen(screen).is_some(),
                Aim::BackToList | Aim::Home { .. } => true,
                Aim::Refresh => self.to_refresh().is_some(),
                Aim::Act(act) => {
                    let screen = self.setup.screen(&act.screen);
                    screen.is_some_and(|(_, manifest)| manifest.actions.contains(&act.action))
                        && (act.action.does.is_some() || !is_acting())
                }
            }
    }

    /// Carries out a press, now or when the panel is free.
    fn press(&mut self, aim: Option<Aim>) {
        let Some(aim) = aim.filter(|aim| self.is_possible(aim)) else {
            return self.blinks.push(Blink::Refused);
        };
        if self.drawing.is_some() && aim.can_be_remembered() {
            self.remembered = Some(aim);
            return;
        }
        self.remembered = None;
        if let Some(job) = &mut self.running {
            job.old = true;
        }
        if let Some(action) = &mut self.action {
            action.old = true;
        }
        self.next_waits = Duration::ZERO;
        self.refreshing = false;
        self.new_code = false;
        self.asked = true;
        match aim {
            Aim::Next => self.next(),
            Aim::Choose(screen) => {
                self.try_again(&screen);
                self.choose(screen, None);
            }
            Aim::BackToList => {
                self.home = None;
                self.end_choice();
            }
            Aim::Refresh => {
                self.home = None;
                if let Some(screen) = self.to_refresh().map(str::to_owned) {
                    self.refresh(&screen);
                }
            }
            Aim::Act(act) => {
                self.home = None;
                self.act(act);
            }
            Aim::Home { new_code, for_code } => {
                self.attempt = None;
                self.open_home(new_code, for_code);
            }
        }
    }

    /// If a notice is wanted, it gets the code instead.
    fn open_home(&mut self, new_code: bool, for_code: bool) {
        self.new_code = new_code;
        self.clock_waits = self.clock_waits.min(self.now.steady);
        self.home = self.notice().is_none().then_some(Home {
            for_code,
            shown: None,
        });
    }

    /// Whether a code is on the panel or on its way there.
    fn has_code(&self) -> bool {
        self.home.is_some() || matches!(self.on_panel(), Some(Page::Notice(_)))
    }

    fn next(&mut self) {
        let from = self.here();
        match self.next_from(from.as_ref(), from.as_ref()) {
            Some(Page::Screen(to)) => self.choose(to, from),
            Some(_) => {
                self.attempt = None;
                self.open_home(true, false);
            }
            None => {}
        }
        if self.setup.refresh_time() > SLOW {
            self.next_waits = self.now.steady + NEXT_WAITS;
        }
    }

    fn choose(&mut self, screen: String, next_from: Option<Page>) {
        let choice = Choice {
            screen,
            since: self.now.steady,
        };
        let before = (self.by_hand.replace(choice), self.home.take());
        let (before, home) = match self.attempt.take() {
            Some(attempt) => (attempt.before, attempt.home),
            None => before,
        };
        self.attempt = Some(Attempt {
            before,
            home,
            next_from,
        });
    }

    fn act(&mut self, act: Act) {
        self.try_again(&act.screen);
        self.attempt = None;
        self.by_hand = Some(Choice {
            screen: act.screen.clone(),
            since: self.now.steady,
        });
        if let Some(memory) = self.memories.get_mut(&act.screen) {
            memory.spot = act.spot;
        }
        match act.action.does {
            Some(Ready::SwitchView | Ready::NextPage | Ready::PreviousPage) => {}
            Some(Ready::Refresh) => self.refresh(&act.screen),
            None => {
                self.action = Some(ScriptAction {
                    screen: act.screen,
                    event: PluginEvent::Action {
                        id: act.action.id,
                        item: act.item,
                    },
                    old: false,
                });
            }
        }
    }

    fn refresh(&mut self, screen: &str) {
        self.try_again(screen);
        self.refreshing = true;
        for feed in self.feeds_of(screen) {
            if let Some(fetching) = self.feeds.get_mut(&feed) {
                fetching.ask();
            }
        }
    }

    /// Ends the rest of a screen, whatever its reason. A screen that can do without the data that
    /// failed does not wait for them again.
    fn try_again(&mut self, screen: &str) {
        if let Some(memory) = self.memories.get_mut(screen) {
            memory.empty = None;
            memory.retry = Duration::ZERO;
        }
        if !self.lacks_data(screen) {
            return;
        }
        for feed in self.feeds_of(screen) {
            if let Some(fetching) = self.feeds.get_mut(&feed)
                && fetching.is_missing()
            {
                fetching.ask();
            }
        }
    }
}

impl Aim {
    /// Whether a later press may take its place while the panel draws. Of the actions that cannot
    /// be repeated only those come here whose button went down before the panel started.
    fn can_be_remembered(&self) -> bool {
        !matches!(self, Aim::Act(act) if !act.action.repeat)
    }
}

/// What to show.
impl App {
    /// What should be on the panel; none: the picture stays.
    fn page(&self) -> Option<Page> {
        if let Some(notice) = self.notice() {
            return Some(Page::Notice(notice));
        }
        self.now.wall?;
        if self.home.is_some() {
            return Some(Page::Home);
        }
        self.wanted().map(|id| Page::Screen(id.to_owned()))
    }

    /// The reason if no screen can be drawn.
    fn notice(&self) -> Option<Notice> {
        let screens = &self.setup.settings.screens;
        if screens.is_empty() {
            return Some(Notice::Start);
        }
        if self.now.wall.is_none() {
            return (self.clock_waits <= self.now.steady).then_some(Notice::NoClock);
        }
        if screens.iter().any(|screen| !self.rests(&screen.id)) {
            return None;
        }
        let fails = |id: &str| {
            let memory = self.memories.get(id);
            self.setup.screen(id).is_none()
                || memory.is_some_and(|memory| memory.failures >= PATIENCE)
        };
        Some(if screens.iter().any(|screen| fails(&screen.id)) {
            Notice::Broken
        } else if screens.iter().any(|screen| self.lacks_data(&screen.id)) {
            Notice::NoData
        } else {
            Notice::Start
        })
    }

    /// The screen that should be on the panel when Home is closed; none: the picture stays.
    fn wanted(&self) -> Option<&str> {
        let by_hand = self.by_hand.as_ref().map(|choice| choice.screen.as_str());
        by_hand
            .or(self.listed.as_deref())
            .or_else(|| self.out_of_hours())
    }

    /// What to draw although the time of no screen is now.
    fn out_of_hours(&self) -> Option<&str> {
        let today = self.today();
        let is_left_out = |id: &str| is_left_out(&self.setup, id, today);
        let on_panel = self.picture.as_ref().zip(self.screen_on_panel());
        if let Some((picture, screen)) = on_panel {
            if !picture.outdated && !self.asked && !self.renewed {
                return None;
            }
            if self.asked || !is_left_out(screen) {
                return Some(screen).filter(|id| !self.rests(id));
            }
        }
        let others = || {
            let all = self
                .last
                .as_deref()
                .into_iter()
                .chain(self.list_after(None));
            all.filter(|id| !self.rests(id))
        };
        let next = others().find(|id| !is_left_out(id));
        // A screen stays then, and so does what was there before a restart, but not Home or a notice.
        let has_to_go = self.picture.is_some() && on_panel.is_none();
        next.or_else(|| others().next().filter(|_| has_to_go))
    }

    /// Where Next begins.
    fn here(&self) -> Option<Page> {
        if self.home.is_some() {
            return Some(Page::Home);
        }
        let by_hand = self.by_hand.as_ref().map(|choice| &*choice.screen);
        let here = by_hand.or(self.screen_on_panel());
        let here = here.or_else(|| self.wanted());
        here.map(|id| Page::Screen(id.to_owned()))
    }

    /// The screen that Refresh concerns, even if it rests.
    fn to_refresh(&self) -> Option<&str> {
        let first = || self.list_after(None).next();
        self.wanted().or(self.screen_on_panel()).or_else(first)
    }

    /// The whole list, beginning after a screen and ending with it.
    fn list_after(&self, id: Option<&str>) -> impl Iterator<Item = &str> {
        let ids: Vec<_> = self.setup.list().map(|(screen, _)| &*screen.id).collect();
        let place = ids.iter().position(|other| Some(*other) == id);
        let start = place.map_or(0, |place| place + 1);
        let count = ids.len();
        (0..count).map(move |index| ids[(start + index) % count])
    }

    /// A panel with one button has no other way to Home than after the last screen.
    fn has_home_in_list(&self) -> bool {
        self.setup.panel.buttons.len() == 1
    }

    /// Where Next leads: to the next screen that does not rest, before the place where the way
    /// began.
    fn next_from(&self, here: Option<&Page>, began: Option<&Page>) -> Option<Page> {
        let has_home = self.has_home_in_list() || here == Some(&Page::Home);
        let screens = self.setup.list().map(|(screen, _)| &screen.id);
        let mut stops: Vec<_> = screens
            .map(|id| Page::Screen(id.clone()))
            .chain(has_home.then_some(Page::Home))
            .collect();
        let here = stops.iter().position(|stop| Some(stop) == here);
        stops.rotate_left(here.map_or(0, |here| here + 1));
        stops
            .into_iter()
            .take_while(|stop| Some(stop) != began)
            .find(|stop| stop.screen().is_none_or(|id| !self.rests(id)))
    }

    /// Whether the list and Next pass over this screen for now. One without a plugin rests too,
    /// until a new setup.
    pub fn rests(&self, screen: &str) -> bool {
        let known = self.setup.screen(screen).zip(self.memories.get(screen));
        let Some((_, memory)) = known else {
            return true;
        };
        memory.empty.is_some()
            || memory.failures >= PATIENCE && self.now.steady < memory.retry
            || self.lacks_data(screen)
    }

    /// Lets screens with nothing to show try again in their next step.
    fn end_empty_steps(&mut self) {
        let mut memories = mem::take(&mut self.memories);
        for (id, memory) in &mut memories {
            memory.empty.take_if(|step| Some(*step) != self.step(id));
        }
        self.memories = memories;
    }

    fn is_due(&self, screen: &str) -> bool {
        let Some(((screen, _), wall)) = self.setup.screen(screen).zip(self.now.wall) else {
            return false;
        };
        screen.is_due(self.zone.to_datetime(wall))
    }

    /// That of the panel; none as long as the clock is not set.
    fn today(&self) -> Option<Date> {
        self.now.wall.map(|wall| self.zone.to_datetime(wall).date())
    }

    /// Ends the choice by hand when its time is over or its screen rests.
    fn check_choice(&mut self) {
        while let Some(choice) = self.by_hand.clone() {
            let rests = self.rests(&choice.screen);
            let is_over = self
                .end_of(&choice)
                .is_some_and(|end| end <= self.now.steady);
            match self.attempt.take() {
                Some(attempt) if rests => self.nothing_to_show(choice, attempt),
                _ if rests || is_over => self.end_choice(),
                attempt => {
                    self.attempt = attempt;
                    return;
                }
            }
        }
    }

    /// Next goes on; any other choice, and Next at the end of its way, is refused.
    fn nothing_to_show(&mut self, choice: Choice, attempt: Attempt) {
        let here = Page::Screen(choice.screen);
        let began = attempt.next_from.as_ref();
        match began.and_then(|began| self.next_from(Some(&here), Some(began))) {
            Some(Page::Screen(screen)) => {
                let since = choice.since;
                self.by_hand = Some(Choice { screen, since });
                self.attempt = Some(attempt);
            }
            Some(_) => {
                self.by_hand = attempt.before;
                self.open_home(true, false);
            }
            None => {
                self.by_hand = attempt.before;
                self.home = attempt.home;
                self.begin_home(); // its picture may be an older one that is still there
                self.asked = false;
                self.blinks.push(Blink::Refused);
            }
        }
    }

    fn end_choice(&mut self) {
        self.attempt = None;
        let choice = self.by_hand.take();
        if let Some(memory) = choice.and_then(|choice| self.memories.get_mut(&choice.screen)) {
            memory.spot = Spot::default();
        }
    }

    /// None if it stays until another choice.
    fn end_of(&self, choice: &Choice) -> Option<Duration> {
        let minutes = self.setup.settings.by_hand_minutes;
        (minutes > 0).then(|| choice.since + MINUTE * minutes)
    }

    /// Finds the list's own screen, which stands still during a choice by hand.
    fn check_list(&mut self) {
        if self.by_hand.is_some() {
            return;
        }
        let can_show = |id: &&str| self.is_due(id) && !self.rests(id);
        let every = MINUTE * self.setup.settings.change_every_minutes;
        let next = if every.is_zero() {
            self.list_after(None).find(can_show)
        } else {
            let listed = self.listed.as_deref();
            let is_over = self.now.steady >= self.listed_since + every;
            let stays = listed.filter(|_| !is_over).filter(can_show);
            stays.or_else(|| self.list_after(listed).find(can_show))
        };
        let next = next.map(str::to_owned);
        if next != self.listed || self.now.steady >= self.listed_since + every {
            self.listed = next;
            self.listed_since = self.now.steady;
        }
    }
}

/// Jobs, the panel and data.
impl App {
    /// Starts the next job if there is something to draw and it may be drawn now.
    fn start(&mut self) {
        if self.running.is_some() || self.drawing.is_some() || self.start_action() {
            return;
        }
        let page = self.page();
        let came_to_nothing = match &page {
            Some(page @ Page::Notice(_)) => !self.new_code && self.is_shown(page),
            Some(_) => false,
            None => true,
        };
        if came_to_nothing && mem::take(&mut self.asked) {
            self.blinks.push(Blink::Refused);
        }
        let Some(page) = page else {
            return;
        };
        let waits = page.screen().is_some_and(|screen| {
            self.refreshing && self.fetches(screen).any(Fetching::is_on_its_way)
                || self.awaits_data(screen)
        });
        if waits || !self.may_draw(&page) {
            return;
        }
        self.refreshing = false;
        self.run(page, PluginEvent::Draw, false);
    }

    fn start_action(&mut self) -> bool {
        let Some(action) = self.action.take() else {
            return false;
        };
        if self.lacks_data(&action.screen) {
            // A new setup has made its data old, and there are no others.
            self.blinks.push(Blink::Refused);
            return false;
        }
        if self.awaits_data(&action.screen) {
            self.action = Some(action);
            return false;
        }
        self.run(Page::Screen(action.screen), action.event, action.old);
        true
    }

    /// Whether the panel shows the page as it should be.
    fn is_shown(&self, page: &Page) -> bool {
        let (spot, step) = match page.screen() {
            Some(id) => (self.spot(id), self.step(id)),
            None => (Some(Spot::default()), None),
        };
        self.picture.as_ref().is_some_and(|picture| {
            picture.page == *page
                && Some(&picture.spot) == spot.as_ref()
                && picture.step == step
                && !picture.outdated
        })
    }

    /// Whether the panel does not show the page as it should be, and the time for it has come.
    fn may_draw(&self, page: &Page) -> bool {
        let now = self.now.steady;
        if self.asked || self.renewed {
            return self.next_waits <= now;
        }
        // The interval is for changes that come by the schedule, from screen to screen, and for
        // refreshes that have failed.
        let at_once = self.on_panel().is_some_and(|before| {
            before != page && (before.screen().is_none() || page.screen().is_none())
        });
        let retry = match page.screen() {
            Some(id) => self.memories.get(id).map(|memory| memory.retry),
            None => Some(self.own.retry),
        };
        !self.is_shown(page) && (at_once || self.rested <= now) && retry <= Some(now)
    }

    fn run(&mut self, page: Page, event: PluginEvent, old: bool) {
        let job = match page.screen() {
            Some(id) => self.screen_job(id, event),
            None => Some(self.own_job(page)),
        };
        let Some(job) = job else {
            return;
        };
        self.running = Some(Running {
            page: job.page.clone(),
            spot: Spot {
                view: job.view.clone(),
                page_number: job.page_number,
            },
            step: job.page.screen().and_then(|id| self.step(id)),
            tiles: job.tiles.clone(),
            is_action: matches!(job.event, PluginEvent::Action { .. }),
            outdated: false,
            old,
            forgotten: false,
        });
        self.effects.push(Effect::Run(Box::new(job)));
    }

    fn screen_job(&self, id: &str, event: PluginEvent) -> Option<Job> {
        let (screen, manifest) = self.setup.screen(id)?;
        let Spot { view, page_number } = self.spot(id)?;
        Some(Job {
            page: Page::Screen(id.to_owned()),
            now: self.now.wall?,
            view,
            page_number,
            settings: manifest.settings_with(&screen.settings),
            state: self.memories.get(id)?.state.clone(),
            line: self.line(self.labels(manifest)),
            tiles: Vec::new(),
            new_code: false,
            event,
        })
    }

    /// Of Home or a notice.
    fn own_job(&mut self, page: Page) -> Job {
        let tiles = match page {
            Page::Home => self.tiles(),
            _ => Vec::new(),
        };
        Job {
            now: self.now.wall.unwrap_or_default(),
            view: None,
            page_number: 0,
            settings: Map::new(),
            state: Map::new(),
            line: self.line(self.own_labels(&page, &tiles)),
            tiles,
            new_code: mem::take(&mut self.new_code),
            event: PluginEvent::Draw,
            page,
        }
    }

    /// The screens that Next reaches from Home.
    fn tiles(&self) -> Vec<Tile> {
        let buttons = &self.setup.panel.buttons;
        let ids = self.setup.list().map(|(screen, _)| &screen.id);
        let tiles = ids.filter(|id| !self.rests(id)).zip(1..);
        let tiles = tiles.map(|(id, number)| Tile {
            screen: id.clone(),
            button: buttons.get(number).cloned(),
            presses: if buttons.is_empty() { 0 } else { number },
        });
        tiles.collect()
    }

    /// Nothing if the user wants no line.
    fn line(&self, labels: Vec<Label>) -> Vec<Label> {
        match self.setup.settings.labels {
            true => labels,
            false => Vec::new(),
        }
    }

    /// What short presses do while a screen of this plugin is on the panel.
    fn labels(&self, manifest: &Manifest) -> Vec<Label> {
        let is_alone = self.setup.list().count() < 2 && !self.has_home_in_list();
        self.labels_with(|_, meaning| match meaning {
            Meaning::Next if is_alone => Meaning::Nothing,
            Meaning::Action(number) if number > manifest.actions.len() => Meaning::Nothing,
            meaning => meaning,
        })
    }

    /// The same for Home and notices.
    fn own_labels(&self, page: &Page, tiles: &[Tile]) -> Vec<Label> {
        let can_go_on = self.aim(Meaning::Next).is_some();
        let on_tile = |tile: &Tile| Meaning::Screen(tile.screen.clone());
        self.labels_with(|place, meaning| match meaning {
            Meaning::Next if can_go_on => Meaning::Next,
            Meaning::Next => Meaning::Nothing,
            _ if *page == Page::Home => tiles.get(place - 1).map_or(Meaning::Nothing, on_tile),
            meaning if self.aim(meaning.clone()).is_none() => Meaning::Nothing,
            meaning => meaning,
        })
    }

    /// One for each button. `on_page` says what a meaning becomes for the button at this place.
    fn labels_with(&self, on_page: impl Fn(usize, Meaning) -> Meaning) -> Vec<Label> {
        let Setup {
            settings, panel, ..
        } = &self.setup;
        let labels = panel.buttons.iter().enumerate();
        let labels = labels.map(|(place, button)| Label {
            button: button.clone(),
            meaning: on_page(place, meaning(Press::Short(place), settings, panel)),
        });
        labels.collect()
    }

    fn job_ended(&mut self, result: Result<Drawn, JobError>) {
        let Some(job) = self.running.take() else {
            return;
        };
        match result {
            Ok(mut drawn) => {
                if let Some(screen) = job.page.screen()
                    && !job.forgotten
                {
                    self.keep_state(screen, mem::take(&mut drawn.state));
                }
                if job.old {
                    return;
                }
                if drawn.picture.is_none() && job.page.screen().is_none() {
                    // Home and notices always have something to show.
                    return self.failed(&job.page);
                }
                self.drawn(job, drawn);
            }
            Err(_) if !job.old => self.failed(&job.page),
            Err(_) if job.is_action => self.blinks.push(Blink::Failed),
            Err(_) => {}
        }
    }

    fn keep_state(&mut self, screen: &str, state: Map) {
        let Some(memory) = self.memories.get_mut(screen) else {
            return;
        };
        if memory.state == state {
            return;
        }
        memory.state = state.clone();
        self.effects.push(Effect::Save {
            screen: screen.to_owned(),
            state,
        });
        if let Some(picture) = &mut self.picture
            && picture.page.screen() == Some(screen)
        {
            picture.outdated = true;
        }
    }

    fn drawn(&mut self, job: Running, drawn: Drawn) {
        let picture = drawn.picture;
        if let Some(memory) = self.memory(&job.page) {
            memory.failures = 0;
            memory.retry = Duration::ZERO;
            memory.empty = job.step.filter(|_| picture.is_none());
        }
        if picture.is_none() {
            return;
        }
        if let Some(screen) = job.page.screen() {
            // Every other screen has left the panel.
            for (id, memory) in &mut self.memories {
                if id == screen {
                    memory.spot.page_number = drawn.page;
                } else {
                    memory.spot = Spot::default();
                }
            }
            self.last = Some(screen.to_owned());
        }
        self.picture = Some(Picture {
            page: job.page,
            spot: Spot {
                page_number: drawn.page,
                ..job.spot
            },
            pages: drawn.pages,
            step: job.step,
            items: drawn.items,
            tiles: job.tiles,
            outdated: job.outdated,
        });
        self.attempt = None;
        self.renewed = false;
        let asked = mem::take(&mut self.asked);
        if self.shown != picture {
            self.shown = picture;
            self.drawing = Some(asked);
            let fast = asked && self.setup.settings.fast && self.setup.panel.fast.is_some();
            self.effects.push(Effect::Show { fast });
        } else {
            self.begin_home();
        }
    }

    /// Lets the time of Home begin if it is on the panel now.
    fn begin_home(&mut self) {
        if self.on_panel() == Some(&Page::Home)
            && let Some(home) = &mut self.home
        {
            home.shown.get_or_insert(self.now.steady);
        }
    }

    fn memory(&mut self, page: &Page) -> Option<&mut Memory> {
        match page.screen() {
            Some(id) => self.memories.get_mut(id),
            None => Some(&mut self.own),
        }
    }

    fn failed(&mut self, page: &Page) {
        if *page == Page::Home {
            self.home = None;
        }
        let now = self.now.steady;
        if let Some(memory) = self.memory(page) {
            memory.failures += 1;
            let is_patient = memory.failures < PATIENCE;
            let pause = if is_patient { RETRY } else { LONG_RETRY };
            memory.retry = now + pause;
        }
        if let Some(picture) = &mut self.picture
            && picture.page == *page
        {
            picture.outdated = true;
        }
        self.attempt = None;
        self.asked = false;
        self.renewed = false;
        self.blinks.push(Blink::Failed);
    }

    fn shown(&mut self, ok: bool) {
        if self.drawing.take().is_none() {
            return;
        }
        self.rested = self.now.steady + self.setup.panel.min_interval;
        self.begin_home();
        if !ok {
            self.shown = None;
            if let Some(picture) = &mut self.picture {
                picture.outdated = true;
            }
            self.blinks.push(Blink::Failed);
        }
        if let Some(aim) = self.remembered.take() {
            self.press(Some(aim));
            // It has waited long enough.
            self.next_waits = Duration::ZERO;
        }
    }

    fn fetch(&mut self) {
        for (feed, fetching) in &mut self.feeds {
            if fetching.begin(self.now.steady) {
                self.effects.push(Effect::Fetch(feed.clone()));
            }
        }
    }

    fn data(&mut self, feed: &Feed, ok: bool) {
        let fetching = self.feeds.get_mut(feed);
        let Some(fetching) = fetching.filter(|fetching| fetching.is_running()) else {
            return;
        };
        let is_first = ok && fetching.is_missing();
        fetching.end(ok, self.now.steady);
        if ok {
            let needs = |screen: &str| self.feeds_of(screen).contains(feed);
            let ids: Vec<_> = self
                .memories
                .keys()
                .filter(|id| needs(id))
                .cloned()
                .collect();
            let is_concerned = |page: &Page| {
                let mut ids = ids.iter().map(String::as_str);
                is_first && ids.any(|id| page.screen() == Some(id))
            };
            if let Some(job) = &mut self.running {
                job.outdated |= is_concerned(&job.page);
            }
            if let Some(picture) = &mut self.picture {
                picture.outdated |= is_concerned(&picture.page);
            }
            for id in ids {
                self.memories.entry(id).or_default().empty = None;
            }
        }
    }

    fn feeds_of(&self, screen: &str) -> Vec<Feed> {
        let needed = self.setup.screen(screen);
        let needed = needed.map_or(Vec::new(), |(screen, manifest)| {
            feeds(&self.setup.settings, screen, manifest)
        });
        needed.into_iter().map(|(feed, _)| feed).collect()
    }

    fn fetches(&self, screen: &str) -> impl Iterator<Item = &Fetching> {
        let feeds = self.feeds_of(screen).into_iter();
        feeds.filter_map(|feed| self.feeds.get(&feed))
    }

    fn awaits_data(&self, screen: &str) -> bool {
        self.fetches(screen).any(Fetching::is_open)
    }

    fn lacks_data(&self, screen: &str) -> bool {
        lacks_data(&self.feeds_of(screen), |feed| {
            self.feeds.get(feed).is_some_and(Fetching::has_failed)
        })
    }

    /// What to show of a screen, with the name of its view.
    fn spot(&self, screen: &str) -> Option<Spot> {
        let (its, manifest) = self.setup.screen(screen)?;
        let Spot { view, page_number } = &self.memories.get(screen)?.spot;
        let chosen = view.as_ref().filter(|view| manifest.views.contains(view));
        let zone = self.setup.zone_of(its, manifest);
        let local = zone.to_datetime(self.now.wall?).time();
        let chosen = chosen.map(String::as_str);
        let view = chosen.or(manifest.first_view(its, local));
        Some(Spot {
            view: view.map(str::to_owned),
            page_number: *page_number,
        })
    }

    fn step(&self, screen: &str) -> Option<Step> {
        let (screen, manifest) = self.setup.screen(screen)?;
        let zone = self.setup.zone_of(screen, manifest);
        Some(Step::at(self.now.wall?, &zone, manifest.update_minutes))
    }
}

/// Changes from outside.
impl App {
    fn renew(&mut self, setup: Setup, states: Option<BTreeMap<String, Map>>) {
        let old = mem::replace(&mut self.setup, setup);
        self.zone = self.setup.zone();
        self.renew_feeds(&old, states.is_some());
        self.renew_memories(&old, states);

        if old.panel.buttons != self.setup.panel.buttons {
            self.buttons = Buttons::default();
            self.pressed.clear();
        }
        let today = self.today();
        let new = &self.setup;
        let gone = |screen: &str| new.screen(screen).is_none() || !same_plugin(&old, new, screen);
        self.last.take_if(|last| gone(last));
        self.picture
            .take_if(|picture| picture.page.screen().is_some_and(gone));
        let action = self.action.take_if(|action| gone(&action.screen));
        // Only a new wish counts: a screen that was left out before may have been opened by hand.
        let is_new = |id: &str| is_left_out(new, id, today) && !is_left_out(&old, id, today);
        if let Some(action) = &mut self.action {
            action.old |= is_new(&action.screen);
        }
        let ends = |choice: &mut Choice| gone(&choice.screen) || is_new(&choice.screen);
        if let Some(attempt) = &mut self.attempt {
            attempt.before.take_if(ends);
        }
        if self.by_hand.as_mut().is_some_and(ends) {
            self.end_choice();
        }
        if action.is_some() {
            self.blinks.push(Blink::Refused);
        }
        let (before, now) = (&old.settings, &self.setup.settings);
        self.renewed |= match self.on_panel() {
            // It speaks every language until one is chosen.
            Some(Page::Notice(Notice::Start)) if before.lang.is_none() => {
                !same_look(&old, &self.setup)
            }
            Some(Page::Home | Page::Notice(_)) => {
                !same_look(&old, &self.setup) || before.language() != now.language()
            }
            Some(Page::Screen(_)) | None => true,
        };
    }

    /// Home and notices are drawn again with the new address.
    fn renew_address(&mut self) {
        let is_own = |page: &Page| page.screen().is_none();
        if let Some(job) = &mut self.running {
            job.old |= is_own(&job.page);
        }
        self.renewed |= self.on_panel().is_some_and(is_own);
    }

    /// Keeps the data that are the same for the new setup.
    fn renew_feeds(&mut self, old: &Setup, forget: bool) {
        let mut kept = BTreeMap::new();
        for (screen, manifest) in self.setup.list() {
            for (feed, minutes) in feeds(&self.setup.settings, screen, manifest) {
                let is_same = !forget && same_data(&feed, old, &self.setup);
                let before = self.feeds.get(&feed).filter(|_| is_same);
                let mut fetching = before.cloned().unwrap_or(Fetching::every(minutes));
                fetching.start_anew();
                kept.insert(feed, fetching);
            }
        }
        self.feeds = kept;
    }

    /// Keeps state, view and page of the screens that stay, and ends all rests.
    fn renew_memories(&mut self, old: &Setup, mut states: Option<BTreeMap<String, Map>>) {
        let mut before = mem::take(&mut self.memories);
        for Screen { id, .. } in &self.setup.settings.screens {
            let kept = before.remove(id);
            let kept = kept.filter(|_| same_plugin(old, &self.setup, id));
            let kept = kept.unwrap_or_default();
            let state = match &mut states {
                Some(states) => states.remove(id).unwrap_or_default(),
                None => kept.state,
            };
            let memory = Memory {
                state,
                spot: kept.spot,
                ..Memory::default()
            };
            self.memories.insert(id.clone(), memory);
        }
        if let Some(job) = &mut self.running {
            job.old = true;
            let screen = job.page.screen();
            let is_same = screen.is_some_and(|screen| same_plugin(old, &self.setup, screen));
            job.forgotten |= states.is_some() || !is_same;
        }
    }
}

/// Whether the schedule passes over a screen on this day because the user wants that.
fn is_left_out(setup: &Setup, screen: &str, today: Option<Date>) -> bool {
    let known = setup.screen(screen).zip(today);
    known.is_some_and(|((screen, _), today)| screen.is_left_out(today))
}

/// Whether a screen is in both, with the same plugin.
fn same_plugin(old: &Setup, new: &Setup, screen: &str) -> bool {
    let plugin = |setup: &Setup| {
        let mut screens = setup.settings.screens.iter();
        let screen = screens.find(|other| other.id == screen);
        screen.map(|screen| screen.plugin.clone())
    };
    let plugin_before = plugin(old);
    plugin_before.is_some() && plugin_before == plugin(new)
}

/// Whether Home and notices look the same, apart from their language. Nothing else of the settings
/// is worth a refresh.
fn same_look(old: &Setup, new: &Setup) -> bool {
    let (before, now) = (&old.settings, &new.settings);
    first_looks(old) == first_looks(new)
        && before.rotation == now.rotation
        && before.labels == now.labels
        && old.panel == new.panel
}

/// What `Setup::own_look` depends on.
fn first_looks(setup: &Setup) -> Option<(Option<&String>, Option<&Vec<String>>)> {
    let first = setup.list().next();
    first.map(|(screen, manifest)| (screen.theme.as_ref(), manifest.looks.as_ref()))
}
