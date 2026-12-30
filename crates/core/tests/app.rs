//! Lists of events and the effects that `App` answers with.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use inkberry_core::Map;
use inkberry_core::app::{
    App, Blink, Command, Drawn, Effect, Event, Feed, Job, Label, Meaning, Notice, Now, Page, Setup,
    feeds, same_data,
};
use inkberry_core::data::Place;
use inkberry_core::image::Palette;
use inkberry_core::job::{JobError, PluginEvent};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::Panel;
use inkberry_core::settings::{Calendar, Hours, Link, Role, Screen, Settings};
use jiff::Timestamp;
use jiff::civil::{Date, time};
use jiff::tz::TimeZone;
use serde_json::{Value, json};

/// A Tuesday, 08:15 in Berlin. The next full hour is 2700 s later.
const START: &str = "2026-12-29T07:15:00Z";

const SETTINGS: &str = r#"
[place]
name = "Berlin"
latitude = 52.52
longitude = 13.41
time_zone = "Europe/Berlin"

[buttons]
D = { screen = "w" }
"#;

const ACTIONS: &str = r#"
script = "main.js"
views = ["days", "hours"]

[[action]]
id = "switch"
label = "Switch"
does = "switch-view"
repeat = true

[[action]]
id = "done"
label = "Done"
repeat = false
"#;

const SOURCE: &str = r#"
[[settings]]
key = "text"
type = "text"
default = "none"

[[sources]]
name = "rates"
url = "https://example.com"
format = "json"
every = "10m"
"#;

const PAGES: &str = r#"
[[action]]
id = "next-page"
label = "Next"
does = "next-page"
repeat = true

[[action]]
id = "previous-page"
label = "Previous"
does = "previous-page"
repeat = false
"#;

const TODAY: &str = r#"
uses = ["weather", "calendars"]
views = ["today", "tomorrow"]
later = { view = "tomorrow", from = "18:00" }

[[action]]
id = "switch"
label = "Switch"
does = "switch-view"
repeat = true
"#;

fn plugin(id: &str, more: &str) -> (String, Manifest) {
    let first = format!("id = \"{id}\"\napi = 0\nname = \"{id}\"\nupdate = \"1h\"\n");
    let manifest = Manifest::parse(&(first + more)).unwrap();
    (id.to_owned(), manifest)
}

fn screen(id: &str, plugin: &str) -> Screen {
    Screen {
        id: id.to_owned(),
        plugin: plugin.to_owned(),
        ..Screen::default()
    }
}

fn panel(buttons: usize) -> Panel {
    let names = ["A", "B", "C", "D", "E"];
    Panel {
        width: 800,
        height: 480,
        palette: Palette::Spectra6,
        buttons: names[..buttons]
            .iter()
            .map(|name| name.to_string())
            .collect(),
        normal: seconds(19.0),
        fast: Some(seconds(9.5)),
        min_interval: seconds(180.0),
        light: true,
    }
}

/// The screens `a`, `b`, `c` and `w`, each of a plugin with its name, on a panel with four buttons.
fn setup() -> Setup {
    let mut settings = Settings::parse(SETTINGS, &[]).unwrap();
    settings.screens = ["a", "b", "c", "w"].map(|id| screen(id, id)).into();
    let plugins = [
        plugin("a", ""),
        plugin("b", ""),
        plugin("c", ""),
        plugin("w", ACTIONS),
    ];
    Setup {
        settings,
        plugins: plugins.into(),
        panel: panel(4),
    }
}

fn setup_with(change: impl FnOnce(&mut Setup)) -> Setup {
    let mut setup = setup();
    change(&mut setup);
    setup
}

/// `w` is the first screen, so that nothing has to be pressed to see it.
fn w_first() -> Setup {
    setup_with(|setup| setup.settings.screens.rotate_right(1))
}

fn hours(from: i8, to: i8) -> Option<Hours> {
    Some(Hours {
        days: Vec::new(),
        from: time(from, 0, 0, 0),
        to: time(to, 0, 0, 0),
    })
}

/// The screens `a` to `e`, whose plugins have no actions.
fn five(buttons: usize) -> Setup {
    setup_with(|setup| {
        setup.plugins.extend([plugin("d", ""), plugin("e", "")]);
        setup.settings.screens = ["a", "b", "c", "d", "e"].map(|id| screen(id, id)).into();
        setup.settings.buttons.clear();
        setup.panel = panel(buttons);
    })
}

/// The first screens of the list above.
fn only(count: usize) -> Setup {
    let mut setup = five(4);
    setup.settings.screens.truncate(count);
    setup
}

/// The time of no screen is near.
fn at_night() -> Setup {
    setup_with(|setup| {
        for screen in &mut setup.settings.screens {
            screen.when = hours(1, 2);
        }
    })
}

fn object(value: Value) -> Map {
    serde_json::from_value(value).unwrap()
}

fn screen_of(job: &Job) -> &str {
    match &job.page {
        Page::Screen(id) => id,
        other => panic!("no screen: {other:?}"),
    }
}

fn seconds(at: f64) -> Duration {
    Duration::from_millis((at * 1000.0).round() as u64)
}

/// Plays everything around `App`: jobs, the panel, fetches and the clock.
struct World {
    app: App,
    now: Now,
    /// What is on its way to `App`.
    coming: Vec<(Duration, Event)>,
    /// The effects since the last look, as text with their time.
    log: Vec<String>,
    jobs: Vec<Job>,
    /// The last picture that was sent to the panel.
    on_panel: Option<Page>,
    working: bool,
    drawing: bool,
    light: bool,

    job_time: f64,
    /// A part of every picture.
    number: u64,
    /// Counts the codes for signing in.
    code: u64,
    /// Screens with nothing to show.
    empty: BTreeSet<&'static str>,
    /// Screens whose jobs fail.
    failing: BTreeSet<&'static str>,
    /// The state and the items that jobs of a screen give; otherwise the state stays.
    gives: BTreeMap<&'static str, (Value, Value)>,
    /// How many pages every screen has.
    pages: usize,
    offline: bool,
    /// What cannot be fetched although the rest can.
    dead: BTreeSet<Feed>,
    /// How long a fetch takes, if not half a second.
    slow: BTreeMap<Feed, f64>,
    panel_broken: bool,
}

impl World {
    fn new(setup: Setup) -> World {
        World::at(setup, Some(START.parse().unwrap()))
    }

    fn at(setup: Setup, wall: Option<Timestamp>) -> World {
        World {
            app: App::new(setup, BTreeMap::new()),
            now: Now {
                steady: Duration::ZERO,
                wall,
            },
            coming: Vec::new(),
            log: Vec::new(),
            jobs: Vec::new(),
            on_panel: None,
            working: false,
            drawing: false,
            light: false,
            job_time: 0.2,
            number: 0,
            code: 0,
            empty: BTreeSet::new(),
            failing: BTreeSet::new(),
            gives: BTreeMap::new(),
            pages: 1,
            offline: false,
            dead: BTreeSet::new(),
            slow: BTreeMap::new(),
            panel_broken: false,
        }
    }

    /// Lets time pass, with everything that happens by itself.
    fn until(&mut self, end: f64) {
        self.pass(seconds(end));
    }

    fn pass(&mut self, end: Duration) {
        loop {
            let wait = self.app.wait(self.now);
            assert!(wait <= seconds(60.0), "{wait:?}");
            let tick = self.now.steady + wait;
            let first = (0..self.coming.len()).min_by_key(|&index| self.coming[index].0);
            let reply = first.filter(|&index| self.coming[index].0 <= tick);
            let next = reply.map_or(tick, |index| self.coming[index].0);
            if next > end {
                return self.go(end);
            }
            self.go(next);
            let event = reply.map_or(Event::Tick, |index| self.coming.remove(index).1);
            self.send(event);
        }
    }

    fn go(&mut self, to: Duration) {
        let passed = to - self.now.steady;
        self.now.steady = to;
        self.now.wall = self.now.wall.map(|wall| wall + passed);
    }

    fn send(&mut self, event: Event) {
        match event {
            Event::Job(_) => self.working = false,
            Event::Shown { .. } => self.drawing = false,
            _ => {}
        }
        for effect in self.app.handle(self.now, event) {
            let at = self.now.steady.as_millis() as f64 / 1000.0;
            self.log.push(format!("{at} {}", describe(&effect)));
            self.carry_out(effect);
        }
    }

    fn carry_out(&mut self, effect: Effect) {
        let (after, reply) = match effect {
            Effect::Run(job) => {
                assert!(!self.working && !self.drawing, "{job:?}");
                self.working = true;
                if let Page::Notice(_) = job.page {
                    self.check_notice();
                }
                self.code += job.new_code as u64;
                let result = self.work(&job);
                self.jobs.push(*job);
                (seconds(self.job_time), Event::Job(result))
            }
            Effect::Show { fast } => {
                assert!(!self.working && !self.drawing);
                self.drawing = true;
                self.on_panel = Some(self.last_job().page.clone());
                let panel = &self.app.setup().panel;
                let time = if fast {
                    panel.fast.unwrap()
                } else {
                    panel.normal
                };
                let ok = !self.panel_broken;
                (time, Event::Shown { ok })
            }
            Effect::Fetch(feed) => {
                let ok = !self.offline && !self.dead.contains(&feed);
                let time = self.slow.get(&feed).copied().unwrap_or(0.5);
                (seconds(time), Event::Data { feed, ok })
            }
            Effect::Light(on) => {
                assert_ne!(on, self.light);
                self.light = on;
                return;
            }
            Effect::Blink(_) | Effect::Save { .. } => return,
        };
        self.coming.push((self.now.steady + after, reply));
    }

    /// A notice may not hide a screen that can be drawn.
    fn check_notice(&self) {
        let mut screens = self.app.setup().settings.screens.iter();
        let nothing = screens.all(|screen| self.app.rests(&screen.id));
        assert!(self.now.wall.is_none() || nothing);
    }

    fn work(&self, job: &Job) -> Result<Drawn, JobError> {
        let id = job.page.name();
        if self.failing.contains(id) {
            return Err(JobError::Crashed);
        }
        let page = job.page_number.min(self.pages - 1);
        let mut hasher = DefaultHasher::new();
        (name(&job.page), &job.view, page, self.number, self.code).hash(&mut hasher);
        let (state, items) = match self.gives.get(id) {
            Some((state, items)) => (object(state.clone()), object(items.clone())),
            None => (job.state.clone(), Map::new()),
        };
        Ok(Drawn {
            picture: (!self.empty.contains(id)).then(|| hasher.finish()),
            state,
            items,
            page,
            pages: self.pages,
        })
    }

    /// Lets time pass and compares all effects since the last look.
    #[track_caller]
    fn expect(&mut self, end: f64, effects: &[&str]) {
        self.until(end);
        assert_eq!(std::mem::take(&mut self.log), effects);
    }

    /// The same for the jobs alone.
    #[track_caller]
    fn expect_runs(&mut self, end: f64, runs: &[&str]) {
        self.until(end);
        let mut log = std::mem::take(&mut self.log);
        log.retain(|line| line.contains(" run "));
        assert_eq!(log, runs);
    }

    /// Lets time pass without a look at what happens.
    fn skip(&mut self, end: f64) {
        self.until(end);
        self.log.clear();
    }

    fn button(&mut self, name: char, down: bool, at: f64) {
        self.until(at);
        let place = "ABCDE".find(name).unwrap();
        self.send(Event::Button { place, down });
    }

    fn hold(&mut self, name: char, at: f64) {
        self.button(name, true, at);
        self.button(name, false, at + 1.0);
    }

    fn event(&mut self, event: Event, at: f64) {
        self.until(at);
        self.send(event);
    }

    fn press(&mut self, name: char, at: f64) {
        self.button(name, true, at);
        self.button(name, false, at + 0.2);
    }

    fn command(&mut self, command: Command, at: f64) {
        self.until(at);
        self.send(Event::Command(command));
    }

    fn change(&mut self, at: f64, setup: Setup, states: Option<Value>) {
        self.until(at);
        // The main loop drops what was fetched for the old setup.
        self.coming
            .retain(|(_, event)| !matches!(event, Event::Data { .. }));
        self.send(Event::Setup {
            setup: Box::new(setup),
            states: states.map(|states| serde_json::from_value(states).unwrap()),
        });
    }

    /// Someone sets the wall clock.
    fn jump(&mut self, hours: i64) {
        let hours = jiff::SignedDuration::from_hours(hours);
        self.now.wall = self.now.wall.map(|wall| wall + hours);
    }

    fn last_job(&self) -> &Job {
        self.jobs.last().unwrap()
    }
}

fn name(page: &Page) -> &str {
    match page {
        Page::Screen(id) => id,
        Page::Home => "home",
        Page::Notice(Notice::Start) => "start",
        Page::Notice(Notice::NoClock) => "no-clock",
        Page::Notice(Notice::NoData) => "no-data",
        Page::Notice(Notice::Broken) => "broken",
    }
}

fn describe(effect: &Effect) -> String {
    match effect {
        Effect::Run(job) => {
            let view = job.view.as_ref().map(|view| format!(":{view}"));
            let event = match &job.event {
                PluginEvent::Draw => String::new(),
                PluginEvent::Action { id, item: None } => format!(" {id}"),
                PluginEvent::Action {
                    id,
                    item: Some(item),
                } => format!(" {id} {item}"),
            };
            let code = if job.new_code { " new" } else { "" };
            let view = view.unwrap_or_default();
            let number = match job.page_number {
                0 => String::new(),
                number => format!(" page {number}"),
            };
            format!("run {}{view}{number}{event}{code}", name(&job.page))
        }
        Effect::Show { fast: true } => "show fast".to_owned(),
        Effect::Show { fast: false } => "show".to_owned(),
        Effect::Light(true) => "light".to_owned(),
        Effect::Light(false) => "dark".to_owned(),
        Effect::Blink(Blink::Refused) => "refused".to_owned(),
        Effect::Blink(Blink::Failed) => "failed".to_owned(),
        Effect::Fetch(Feed::Weather(None)) => "fetch weather".to_owned(),
        Effect::Fetch(Feed::Weather(Some(screen))) => format!("fetch weather of {screen}"),
        Effect::Fetch(Feed::Calendars) => "fetch calendars".to_owned(),
        Effect::Fetch(Feed::Source { screen, name }) => format!("fetch {screen}.{name}"),
        Effect::Save { screen, state } => {
            format!("save {screen} {}", Value::Object(state.clone()))
        }
    }
}

// Screens

#[test]
fn the_first_screen_whose_time_is_now() {
    let mut world = World::new(setup());
    world.expect(60.0, &["0 run a", "0.2 show"]);

    let mut world = World::new(setup_with(|setup| {
        setup.settings.screens[0].when = hours(6, 8)
    }));
    world.expect(60.0, &["0 run b", "0.2 show"]);
}

#[test]
fn the_list_follows_the_hours() {
    let mut world = World::new(setup_with(|setup| {
        setup.settings.screens[0].when = hours(6, 9)
    }));
    let day = ["0 run a", "0.2 show", "2700 run b", "2700.2 show"];
    world.expect(3000.0, &day);
    world.skip(78299.0);
    world.expect(78330.0, &["78300 run a", "78300.2 show"]);
}

#[test]
fn outside_all_hours_the_picture_stays() {
    let only_a = setup_with(|setup| {
        setup.settings.screens.truncate(1);
        setup.settings.screens[0].when = hours(6, 9);
    });
    let mut world = World::new(only_a.clone());
    world.expect(10000.0, &["0 run a", "0.2 show"]);

    let mut world = World::at(only_a, Some("2026-12-29T09:00:00Z".parse().unwrap()));
    world.expect(10000.0, &["0 run a", "0.2 show"]);

    // It does not stay if it never got there, or if someone asks for a new one.
    let mut world = World::new(at_night());
    world.panel_broken = true;
    world.until(20.0);
    world.panel_broken = false;
    world.command(Command::Refresh, 1000.0);
    world.expect_runs(3000.0, &["0 run a", "199.2 run a", "1000 run a"]);
}

/// The day of `START`.
fn today() -> Option<Date> {
    "2026-12-29".parse().ok()
}

fn resting(ids: &[&str]) -> Setup {
    setup_with(|setup| {
        let mut screens = setup.settings.screens.iter_mut();
        for screen in screens.by_ref().filter(|screen| ids.contains(&&*screen.id)) {
            screen.rests_on = today();
        }
    })
}

fn out(ids: &[&str]) -> Setup {
    let mut setup = resting(ids);
    for screen in &mut setup.settings.screens {
        screen.out = screen.rests_on.take().is_some();
    }
    setup
}

/// 00:00 in Berlin, by the steady clock.
const MIDNIGHT: f64 = 56700.0;

#[test]
fn a_plugin_rests_until_midnight() {
    // On the panel, by the list.
    let mut world = World::new(setup());
    world.skip(299.0);
    world.change(300.0, resting(&["a"]), None);
    world.expect(400.0, &["300 run b", "300.2 show"]);
    world.skip(MIDNIGHT - 0.5);
    let back = ["56700 run a", "56700.2 show"];
    world.expect(MIDNIGHT + 60.0, &back);

    // By hand.
    let mut world = World::new(setup());
    world.command(Command::Show("b".to_owned()), 200.0);
    world.skip(299.0);
    world.change(300.0, resting(&["b"]), None);
    world.expect(1000.0, &["300 run a", "300.2 show"]);

    // It is back at once if someone wants that.
    let mut world = World::new(resting(&["a"]));
    world.skip(299.0);
    world.change(300.0, setup(), None);
    world.expect(400.0, &["300 run a", "300.2 show"]);

    // After a restart.
    let mut world = World::new(resting(&["a"]));
    world.expect(60.0, &["0 run b", "0.2 show"]);
}

#[test]
fn a_plugin_is_taken_out() {
    let mut world = World::new(setup());
    world.skip(299.0);
    world.change(300.0, out(&["a"]), None);
    world.expect(400.0, &["300 run b", "300.2 show"]);
    world.until(MIDNIGHT + 60.0);
    assert!(world.jobs.iter().skip(1).all(|job| screen_of(job) == "b"));
    world.skip(MIDNIGHT + 99.0);
    world.change(MIDNIGHT + 100.0, setup(), None);
    let back = ["56800 run a", "56800.2 show"];
    world.expect(MIDNIGHT + 200.0, &back);

    let by_hand = |world: &mut World| {
        world.command(Command::Show("a".to_owned()), 200.0);
        world.skip(299.0);
    };
    let mut world = World::new(setup());
    by_hand(&mut world);
    world.change(300.0, out(&["a"]), None);
    world.expect(400.0, &["300 run b", "300.2 show"]);

    // Its hours count again when it is back.
    let with_hours = |mut setup: Setup| {
        setup.settings.screens[0].when = hours(6, 9);
        setup
    };
    let mut world = World::new(with_hours(out(&["a"])));
    world.skip(299.0);
    world.change(300.0, with_hours(setup()), None);
    let runs = ["300 run a", "2700 run b"];
    world.expect_runs(3000.0, &runs);
}

#[test]
fn who_is_left_out_can_be_opened() {
    for left_out in [resting, out] {
        let open = || {
            let mut world = World::new(left_out(&["b", "w"]));
            world.skip(99.0);
            world
        };
        let mut world = open();
        world.press('A', 100.0);
        world.expect_runs(110.0, &["101.2 run b"]);
        let mut world = open();
        world.press('D', 100.0);
        world.expect_runs(110.0, &["100.2 run w:days"]);
        world.press('D', 200.0);
        world.expect_runs(299.0, &["200.2 run a"]);
        let mut world = open();
        world.command(Command::Home, 100.0);
        world.until(110.0);
        let tiles: Vec<_> = world.last_job().tiles.iter().map(|t| &*t.screen).collect();
        assert_eq!(tiles, ["a", "b", "c", "w"]);

        // It stays while other things are saved, and goes when its time is over.
        let mut world = open();
        world.command(Command::Show("b".to_owned()), 100.0);
        world.skip(299.0);
        let mut other = left_out(&["b", "w"]);
        other.settings.lang = Some("ru".to_owned());
        world.change(300.0, other.clone(), None);
        world.expect_runs(400.0, &["300 run b"]);
        world.expect_runs(800.0, &["700 run a"]);

        // One more that is left out does not concern it.
        let mut world = open();
        world.command(Command::Show("b".to_owned()), 100.0);
        world.skip(299.0);
        world.change(300.0, left_out(&["b", "c", "w"]), None);
        world.expect_runs(400.0, &["300 run b"]);
    }
}

#[test]
fn next_does_not_return_to_one_left_out_on_the_way() {
    for left_out in [resting, out] {
        let mut world = World::new(setup());
        world.empty.extend(["a", "c", "w"]);
        world.command(Command::Show("b".to_owned()), 100.0);
        world.skip(199.0);
        world.press('A', 200.0);
        world.skip(201.3);
        world.change(201.3, left_out(&["b"]), None);
        world.until(300.0);
        let shown_again = world.log.iter().any(|line| line.ends_with("run b"));
        assert!(!shown_again, "{:?}", world.log);
    }
}

#[test]
fn without_anyone_left_the_picture_stays() {
    let all = ["a", "b", "c", "w"];
    for left_out in [resting, out] {
        let mut world = World::new(setup());
        world.skip(299.0);
        world.change(300.0, left_out(&all), None);
        world.expect(MIDNIGHT - 1.0, &[]);
        assert_eq!(world.app.on_panel(), Some(&Page::Screen("a".to_owned())));
        // Someone wants to see it anew.
        world.now.steady = seconds(MIDNIGHT - 1.0);
        world.command(Command::Refresh, MIDNIGHT - 0.9);
        world.expect_runs(MIDNIGHT - 0.5, &["56699.1 run a"]);

        // After a restart nothing is drawn.
        let mut world = World::new(left_out(&all));
        world.expect(1000.0, &[]);
        world.command(Command::Show("c".to_owned()), 1100.0);
        world.expect_runs(3000.0, &["1100 run c"]);

        // Home does not stay for that.
        world.command(Command::Home, 3100.0);
        world.expect_runs(3300.0, &["3100 run home new", "3169.7 run c"]);
    }

    // Midnight brings them back.
    let mut world = World::new(resting(&all));
    world.expect(MIDNIGHT + 60.0, &["56700 run a", "56700.2 show"]);
}

#[test]
fn who_is_left_out_takes_no_turn() {
    for left_out in [resting, out] {
        let turns = |mut setup: Setup| {
            setup.settings.change_every_minutes = 30;
            setup
        };
        let mut world = World::new(turns(left_out(&["b"])));
        world.expect_runs(1900.0, &["0 run a", "1800 run c"]);
        world.change(2000.0, turns(left_out(&["b", "c"])), None);
        world.expect_runs(
            3900.0,
            &["2000 run w:days", "2700 run w:days", "3800 run a"],
        );
    }
}

#[test]
fn midnight_is_the_panels() {
    // It is 08:15 in Berlin; midnight comes to Tokyo eight hours earlier.
    let weather = |rests_on| {
        let mut setup = with_weather("a");
        setup.settings.screens[0].place = Some(tokyo());
        setup.settings.screens[0].rests_on = rests_on;
        setup
    };
    let mut world = World::new(weather(today()));
    world.until(MIDNIGHT + 10.0);
    let ids: Vec<_> = world.jobs.iter().map(screen_of).collect();
    let (last, before) = ids.split_last().unwrap();
    assert_eq!(*last, "a");
    assert!(before.iter().all(|id| *id == "b"), "{before:?}");
}

#[test]
fn an_action_of_a_plugin_that_was_just_left_out() {
    let mut world = World::new(w_first());
    world.gives.insert("w", (json!({ "n": 1 }), json!({})));
    world.job_time = 2.0;
    world.skip(99.0);
    world.command(Command::Refresh, 100.0);
    world.command(Command::Action("done".to_owned()), 101.0);
    let mut left = w_first();
    left.settings.screens[0].out = true;
    world.change(101.5, left, None);
    // What was done counts, but its picture does not come any more.
    let runs = ["100 run w:days", "102 run w:days done", "104 run a"];
    world.expect_runs(200.0, &runs);
}

#[test]
fn the_same_plugin_twice_is_two_screens() {
    let mut world = World::new(setup_with(|setup| {
        let settings = "[[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"none\"\n\
            [[settings]]\nkey = \"large\"\ntype = \"bool\"\ndefault = false";
        setup.plugins.extend([plugin("card", settings)]);
        setup.settings.screens = vec![screen("a", "card"), screen("b", "card")];
        setup.settings.screens[0].settings = object(json!({ "text": "one" }));
    }));
    world.gives.insert("a", (json!({ "n": 1 }), json!({})));
    world.command(Command::Show("b".to_owned()), 100.0);
    world.command(Command::Show("a".to_owned()), 200.0);
    world.until(300.0);

    let jobs = world.jobs.iter();
    let seen: Vec<_> = jobs
        .map(|job| (screen_of(job), job.settings.clone(), job.state.clone()))
        .collect();
    let one = object(json!({ "text": "one", "large": false }));
    let none = object(json!({ "text": "none", "large": false }));
    let changed = object(json!({ "n": 1 }));
    let expected = [
        ("a", one.clone(), Map::new()),
        ("b", none, Map::new()),
        ("a", one, changed),
    ];
    assert_eq!(seen, expected);
}

#[test]
fn change_every_goes_round_the_due_screens() {
    let every = |minutes| {
        setup_with(|setup| {
            setup.settings.change_every_minutes = minutes;
            setup.settings.screens[1].when = hours(1, 2);
        })
    };
    let mut world = World::new(every(30));
    world.expect(
        5500.0,
        &[
            "0 run a",
            "0.2 show",
            "1800 run c",
            "1800.2 show",
            "2700 run c",
            "3600 run w:days",
            "3600.2 show",
            "5400 run a",
            "5400.2 show",
        ],
    );

    let mut world = World::new(every(30));
    world.press('A', 100.0);
    let runs = ["0 run a", "101.2 run b", "700.2 run a", "1800 run c"];
    world.expect_runs(1900.0, &runs);

    let mut world = World::new(every(5));
    world.failing.insert("c");
    let runs = [
        "0 run a",
        "300 run c",
        "360.2 run c",
        "420.4 run c",
        "420.6 run w:days",
        "720.6 run a",
        "1020.6 run w:days",
    ];
    world.expect_runs(1100.0, &runs);

    let mut world = World::new(every(0));
    world.expect_runs(6000.0, &["0 run a", "2700 run a"]);

    // The list stands still during a choice by hand, and goes on after it.
    let mut world = World::new(every(30));
    world.press('A', 1700.0);
    let runs = [
        "0 run a",
        "1701.2 run b",
        "2300.2 run c",
        "2700 run c",
        "4100.2 run w:days",
    ];
    world.expect_runs(4200.0, &runs);
}

#[test]
fn a_choice_by_hand_beats_the_list_for_ten_minutes() {
    let mut world = World::new(setup_with(|setup| {
        let until = time(8, 20, 0, 0);
        setup.settings.screens[0].when = hours(6, 0).map(|hours| Hours { to: until, ..hours });
    }));
    world.skip(99.0);
    world.press('A', 100.0);
    world.press('A', 100.5);
    world.expect(
        1000.0,
        &[
            "100 light",
            "101.7 run c",
            "101.9 show fast",
            "111.4 dark",
            "700.7 run b",
            "700.9 show",
        ],
    );
}

#[test]
fn the_ten_minutes_can_be_changed() {
    let by_hand = |minutes| {
        let mut world = World::new(setup_with(|setup| {
            setup.settings.by_hand_minutes = minutes;
        }));
        world.press('A', 100.0);
        world
    };
    by_hand(5).expect_runs(1000.0, &["0 run a", "101.2 run b", "400.2 run a"]);

    let mut world = by_hand(0);
    world.until(101.0);
    world.jobs.clear();
    world.until(86400.0);
    assert_eq!(world.jobs.len(), 25);
    assert!(world.jobs.iter().all(|job| screen_of(job) == "b"));
}

#[test]
fn a_screen_with_nothing_to_show_is_skipped() {
    let mut world = World::new(setup());
    world.empty.insert("a");
    world.expect(1000.0, &["0 run a", "0.2 run b", "0.4 show"]);
    world.empty.clear();
    world.expect(3000.0, &["2700 run a", "2700.2 show"]);

    // New data end the rest as well.
    let mut world = World::new(with_weather("a"));
    world.empty.insert("a");
    world.skip(1000.0);
    world.empty.clear();
    world.expect_runs(2000.0, &["1800.5 run a"]);

    // Its rest is over for good, even if the clock is set back and the same hour comes again.
    let mut world = World::new(setup_with(|setup| {
        setup.settings.by_hand_minutes = 60;
    }));
    world.empty.insert("a");
    world.command(Command::Show("c".to_owned()), 100.0);
    world.skip(200.0);
    world.empty.clear();
    world.jump(-1);
    world.expect_runs(3701.0, &["289.7 run c", "2700 run c", "3700 run a"]);
}

#[test]
fn next_walks_the_whole_list() {
    let mut world = World::new(setup_with(|setup| {
        setup.settings.screens[1].when = hours(1, 2)
    }));
    world.empty.insert("c");
    for at in [100.0, 160.0, 220.0, 280.0] {
        world.press('A', at);
    }
    let runs = [
        "0 run a",
        "101.2 run b",
        "161.2 run c",
        "161.4 run w:days",
        "221.2 run a",
        "281.2 run b",
    ];
    world.expect_runs(300.0, &runs);
}

#[test]
fn next_ends_when_nothing_is_left() {
    let mut world = World::new(setup());
    world.empty.extend(["b", "c", "w"]);
    world.skip(99.0);
    world.press('A', 100.0);
    world.expect(
        109.0,
        &[
            "100 light",
            "101.2 run b",
            "101.4 run c",
            "101.6 run w:days",
            "101.8 dark",
            "101.8 refused",
        ],
    );
    world.press('A', 110.0);
    world.expect(1000.0, &["110 light", "110.2 dark", "110.2 refused"]);
}

#[test]
fn a_chosen_screen_with_nothing_to_show_is_refused() {
    let mut world = World::new(setup());
    world.empty.insert("w");
    world.press('A', 100.0);
    world.skip(199.0);
    world.press('D', 200.0);
    let refused = [
        "200 light",
        "200.2 run w:days",
        "200.4 dark",
        "200.4 refused",
    ];
    world.expect(299.0, &refused);
    world.command(Command::Show("w".to_owned()), 300.0);
    world.expect(
        1000.0,
        &[
            "300 light",
            "300 run w:days",
            "300.2 dark",
            "300.2 refused",
            "700.2 run a",
            "700.4 show",
        ],
    );

    // The choice of a press that came to nothing does not return.
    let mut world = World::new(setup());
    world.empty.insert("w");
    world.skip(99.0);
    world.press('A', 100.0);
    world.press('D', 100.5);
    let refused = [
        "100 light",
        "100.7 run w:days",
        "100.9 dark",
        "100.9 refused",
    ];
    world.expect(1000.0, &refused);
}

// When the panel refreshes

#[test]
fn an_unchanged_picture_never_touches_the_panel() {
    let mut world = World::new(setup());
    world.expect(3000.0, &["0 run a", "0.2 show", "2700 run a"]);

    let mut world = World::new(w_first());
    world.skip(99.0);
    world.press('D', 100.0);
    world.expect(200.0, &["100 light", "100.2 run w:days", "100.4 dark"]);
}

#[test]
fn a_changed_picture_is_shown_at_the_full_hour() {
    let mut world = World::new(setup());
    world.skip(2000.0);
    world.number = 1;
    world.expect(3000.0, &["2700 run a", "2700.2 show"]);

    let mut world = World::new(setup_with(|setup| {
        setup.plugins.get_mut("a").unwrap().update_minutes = 30;
    }));
    world.skip(100.0);
    world.number = 1;
    world.expect(3000.0, &["900 run a", "900.2 show", "2700 run a"]);

    // 01:30 in the night when 02:00 comes twice.
    let october = "2026-10-24T23:30:00Z".parse().unwrap();
    let mut world = World::at(setup(), Some(october));
    let runs = ["0 run a", "1800 run a", "5400 run a", "9000 run a"];
    world.expect_runs(10000.0, &runs);

    let mut world = World::new(setup_with(|setup| {
        setup.plugins.get_mut("a").unwrap().update_minutes = 24 * 60;
    }));
    let midnight = 56700.0;
    world.expect_runs(midnight + 1.0, &["0 run a", "56700 run a"]);
}

#[test]
fn the_interval_holds_for_schedules_not_for_presses() {
    let ends_soon = || {
        World::new(setup_with(|setup| {
            let until = time(8, 16, 0, 0);
            setup.settings.screens[0].when = hours(6, 0).map(|hours| Hours { to: until, ..hours });
        }))
    };
    ends_soon().expect_runs(1000.0, &["0 run a", "199.2 run b"]);

    let mut world = ends_soon();
    world.press('A', 100.0);
    world.expect_runs(1000.0, &["0 run a", "101.2 run b"]);
}

#[test]
fn presses_are_fast_and_schedules_normal() {
    let slow = setup_with(|setup| setup.settings.fast = false);
    let without = setup_with(|setup| setup.panel.fast = None);
    for (setup, shown) in [
        (setup(), "101.4 show fast"),
        (slow, "101.4 show"),
        (without, "101.4 show"),
    ] {
        let mut world = World::new(setup);
        world.press('A', 100.0);
        world.until(200.0);
        assert_eq!(world.log[1], "0.2 show");
        assert_eq!(world.log[4], shown);
    }
}

// Buttons

#[test]
fn a_press_lights_the_led_at_once() {
    let mut world = World::new(setup());
    world.skip(99.0);
    world.press('A', 100.0);
    world.expect(
        200.0,
        &["100 light", "101.2 run b", "101.4 show fast", "110.9 dark"],
    );
}

#[test]
fn three_quick_presses_are_one_refresh() {
    let mut world = World::new(setup());
    world.skip(99.0);
    for at in [100.0, 100.5, 101.0] {
        world.press('A', at);
    }
    world.expect(
        200.0,
        &[
            "100 light",
            "102.2 run w:days",
            "102.4 show fast",
            "111.9 dark",
        ],
    );

    let mut world = World::new(setup_with(|setup| {
        setup.panel.fast = Some(seconds(5.0));
    }));
    world.press('A', 100.0);
    world.expect_runs(200.0, &["0 run a", "100.2 run b"]);
}

#[test]
fn one_press_waits_a_second() {
    let mut world = World::new(setup());
    world.press('A', 100.0);
    world.expect_runs(200.0, &["0 run a", "101.2 run b"]);

    let mut world = World::new(setup());
    world.press('A', 100.0);
    world.press('D', 100.5);
    world.expect_runs(200.0, &["0 run a", "100.7 run w:days"]);
}

#[test]
fn an_unused_button_blinks_twice() {
    let nothing = setup_with(|setup| {
        setup.settings.buttons.insert("B".to_owned(), Role::Nothing);
    });
    for setup in [setup(), nothing] {
        let mut world = World::new(setup);
        world.skip(99.0);
        world.press('B', 100.0);
        world.expect(200.0, &["100 refused"]);
    }

    // The first one could still be held.
    let mut world = World::new(only(1));
    world.skip(99.0);
    world.press('A', 100.0);
    world.expect(200.0, &["100 light", "100.2 dark", "100.2 refused"]);
}

#[test]
fn yours_opens_and_returns() {
    let mut world = World::new(setup());
    world.skip(99.0);
    world.press('D', 100.0);
    world.press('D', 200.0);
    world.expect(
        299.0,
        &[
            "100 light",
            "100.2 run w:days",
            "100.4 show fast",
            "109.9 dark",
            "200 light",
            "200.2 run a",
            "200.4 show fast",
            "209.9 dark",
        ],
    );
    for at in [300.0, 300.5, 301.0] {
        world.press('A', at);
    }
    world.press('D', 400.0);
    world.expect_runs(500.0, &["302.2 run w:days", "400.2 run a"]);
}

#[test]
fn the_users_choice_beats_the_plugin() {
    let mut world = World::new(setup_with(|setup| {
        setup.settings.buttons.insert("B".to_owned(), Role::Refresh);
    }));
    world.press('D', 100.0);
    world.skip(199.0);
    world.press('B', 200.0);
    world.expect(300.0, &["200 light", "200.2 run w:days", "200.4 dark"]);
}

#[test]
fn no_plugin_can_trap_the_user() {
    let mut world = World::new(setup());
    world.failing.insert("w");
    world.skip(99.0);
    world.press('D', 100.0);
    world.press('A', 110.0);
    world.expect(
        200.0,
        &[
            "100 light",
            "100.2 run w:days",
            "100.4 dark",
            "100.4 failed",
            "110 light",
            "111.2 run a",
            "111.4 dark",
        ],
    );
}

#[test]
fn each_number_of_buttons_works() {
    let next = ["200 light", "201.2 run cal"];
    let yours = ["200 light", "200.2 run cal"];
    let switch = ["200 light", "200.2 run w:hours"];
    let done = ["200 light", "200.2 run w:days done"];
    let refused = ["200 refused"];
    let rows: [&[&[&str]]; 6] = [
        &[],
        &[&next],
        &[&next, &switch],
        &[&next, &switch, &yours],
        &[&next, &switch, &done, &yours],
        // The plugin has no third action.
        &[&next, &switch, &done, &refused, &yours],
    ];
    for (buttons, shorts) in rows.into_iter().enumerate() {
        let on_w = || {
            let mut world = World::new(setup_with(|setup| {
                setup.settings.buttons.clear();
                setup.plugins.extend([plugin("calendar", "")]);
                setup.settings.screens.push(screen("cal", "calendar"));
                setup.panel = panel(buttons);
            }));
            world.command(Command::Show("w".to_owned()), 100.0);
            world.skip(199.0);
            assert_eq!(world.last_job().line.len(), buttons);
            world
        };
        for (place, expected) in shorts.iter().enumerate() {
            let mut world = on_w();
            world.press("ABCDE".as_bytes()[place] as char, 200.0);
            world.until(201.3);
            world.log.truncate(2);
            assert_eq!(world.log, *expected, "{buttons} buttons, {place}");
        }
        let mut world = on_w();
        world.button('A', true, 200.0);
        let held: &[&str] = match buttons {
            0 => &["200 refused"],
            1 => &["200 light", "200.8 run w:hours"],
            _ => &["200 light", "200.8 run home new"],
        };
        world.expect(200.9, held);
    }
}

#[test]
fn pages_can_do_without_buttons() {
    let mut world = World::new(setup_with(|setup| setup.panel = panel(0)));
    world.skip(99.0);
    world.command(Command::Next, 100.0);
    world.command(Command::Show("c".to_owned()), 200.0);
    world.command(Command::Show("w".to_owned()), 300.0);
    world.command(Command::Action("switch".to_owned()), 400.0);
    world.command(Command::Refresh, 500.0);
    let runs = [
        "101 run b",
        "200 run c",
        "300 run w:days",
        "400 run w:hours",
        "500 run w:hours",
    ];
    world.expect_runs(599.0, &runs);
    world.command(Command::Show("x".to_owned()), 600.0);
    world.command(Command::Action("x".to_owned()), 700.0);
    world.expect(800.0, &["600 refused", "700 refused"]);
}

#[test]
fn labels_say_what_buttons_do() {
    let line = |meanings: [Meaning; 4]| -> Vec<Label> {
        let labels = ["A", "B", "C", "D"].into_iter().zip(meanings);
        labels
            .map(|(button, meaning)| Label {
                button: button.to_owned(),
                meaning,
            })
            .collect()
    };
    let w = || Meaning::Screen("w".to_owned());

    let mut world = World::new(setup());
    world.until(10.0);
    let on_a = line([Meaning::Next, Meaning::Nothing, Meaning::Nothing, w()]);
    assert_eq!(world.last_job().line, on_a);
    world.press('D', 100.0);
    world.until(110.0);
    let on_w = line([Meaning::Next, Meaning::Action(1), Meaning::Action(2), w()]);
    assert_eq!(world.last_job().line, on_w);

    let mut world = World::new(setup_with(|setup| setup.settings.screens.truncate(1)));
    world.until(10.0);
    let nothing = line([const { Meaning::Nothing }; 4]);
    assert_eq!(world.last_job().line, nothing);

    let mut world = World::new(setup_with(|setup| setup.settings.labels = false));
    world.until(10.0);
    assert_eq!(world.last_job().line, []);
}

#[test]
fn buttons_without_a_line() {
    let without = || setup_with(|setup| setup.settings.labels = false);
    let (mut with, mut without) = (World::new(setup()), World::new(without()));
    assert_eq!(without.app.buttons(), []);
    for (command, at) in [
        (None, 10.0),
        (Some(Command::Show("w".to_owned())), 100.0),
        (Some(Command::Home), 200.0),
    ] {
        for world in [&mut with, &mut without] {
            if let Some(command) = &command {
                world.command(command.clone(), at);
            }
            world.until(at + 50.0);
        }
        assert_eq!(without.last_job().line, []);
        assert_eq!(with.app.buttons(), with.last_job().line, "{command:?}");
        assert_eq!(without.app.buttons(), with.app.buttons(), "{command:?}");
        assert_eq!(with.app.view(), with.last_job().view.as_deref());
    }
}

// Presses at odd moments

#[test]
fn while_drawing_the_last_press_wins() {
    for (presses, run) in [
        ("AAA", "110.9 run c"),
        ("AD", "110.9 run w:days"),
        ("DA", "110.9 run c"),
    ] {
        let mut world = World::new(setup());
        world.press('A', 100.0);
        world.skip(102.0);
        for (index, button) in presses.chars().enumerate() {
            world.press(button, 103.0 + index as f64);
        }
        world.expect(200.0, &[run, "111.1 show fast", "120.6 dark"]);
    }

    let mut world = World::new(setup());
    world.press('A', 100.0);
    world.skip(102.0);
    world.command(Command::Refresh, 103.0);
    world.expect(200.0, &["110.9 run b", "111.1 dark"]);
}

#[test]
fn an_action_that_cannot_repeat_is_refused_while_drawing() {
    let while_drawing = |presses: &[(char, f64)], expected: &[&str]| {
        let mut world = World::new(setup());
        world.press('D', 100.0);
        world.skip(101.0);
        for &(button, at) in presses {
            world.press(button, at);
        }
        world.expect(200.0, expected);
    };
    while_drawing(&[('C', 102.0)], &["102 refused", "109.9 dark"]);
    let switched = ["109.9 run w:hours", "110.1 show fast", "119.6 dark"];
    while_drawing(&[('B', 102.0)], &switched);
    while_drawing(&[('B', 102.0), ('B', 103.0)], &switched);
}

#[test]
fn an_action_pressed_just_before_the_panel_starts_is_not_lost() {
    let mut world = World::new(w_first());
    world.skip(2699.0);
    world.number = 1;
    world.button('C', true, 2700.1);
    world.button('C', false, 2700.3);
    world.expect(
        2800.0,
        &[
            "2700 run w:days",
            "2700.1 light",
            "2700.2 show",
            "2719.2 run w:days done",
            "2719.4 dark",
        ],
    );

    // It runs once, whatever is pressed before or after its release.
    for (other, release, runs) in [
        (2701.0, 2700.3, ["2719.2 run w:days done", "2719.4 run a"]),
        (2701.0, 2702.0, ["2719.2 run w:days done", ""]),
    ] {
        let mut world = World::new(w_first());
        world.skip(2699.0);
        world.number = 1;
        world.button('C', true, 2700.1);
        if release < other {
            world.button('C', false, release);
        }
        world.press('A', other);
        if release > other {
            world.button('C', false, release);
        }
        world.skip(2719.0);
        let runs: Vec<_> = runs.into_iter().filter(|run| !run.is_empty()).collect();
        world.expect_runs(2800.0, &runs);
    }
}

#[test]
fn an_action_concerns_what_was_on_the_panel() {
    let on_w = || {
        let mut world = World::new(w_first());
        world.gives.insert("w", (json!({}), json!({ "done": 7 })));
        world.skip(2600.0);
        world
            .gives
            .insert("w", (json!({ "n": 1 }), json!({ "done": 8 })));
        world
    };
    let mut world = on_w();
    world.number = 1;
    world.job_time = 2.0;
    world.press('C', 2700.5);
    world.expect(
        2800.0,
        &[
            "2700 run w:days",
            "2700.5 light",
            "2702 save w {\"n\":1}",
            "2702 run w:days done 7",
            "2704 show fast",
            "2713.5 dark",
        ],
    );
    assert_eq!(world.last_job().state, object(json!({ "n": 1 })));

    let mut world = on_w();
    world.press('C', 2800.0);
    let runs = ["2700 run w:days", "2800.2 run w:days done 8"];
    world.expect_runs(2900.0, &runs);
}

#[test]
fn one_press_is_one_action() {
    let on_w = || {
        let mut world = World::new(setup());
        world.press('D', 100.0);
        world.skip(199.0);
        world.job_time = 2.0;
        world.number = 1;
        world.gives.insert("w", (json!({ "n": 1 }), json!({})));
        world
    };
    let mut world = on_w();
    world.press('C', 200.0);
    world.press('C', 200.5);
    world.expect(
        300.0,
        &[
            "200 light",
            "200.2 run w:days done",
            "200.5 refused",
            "202.2 save w {\"n\":1}",
            "202.2 show fast",
            "211.7 dark",
        ],
    );

    let mut world = on_w();
    world.press('C', 200.0);
    world.press('A', 200.7);
    world.expect(
        299.0,
        &[
            "200 light",
            "200.2 run w:days done",
            "202.2 save w {\"n\":1}",
            "202.2 run a",
            "204.2 show fast",
            "213.7 dark",
        ],
    );
    world.press('D', 300.0);
    world.until(310.0);
    assert_eq!(world.last_job().state, object(json!({ "n": 1 })));

    // The action's picture does not count as the one that Refresh asked for.
    let mut world = on_w();
    world.press('B', 200.0);
    world.press('C', 200.5);
    world.command(Command::Refresh, 201.0);
    let runs = [
        "200.2 run w:hours",
        "202.2 run w:days done",
        "204.2 run w:days",
    ];
    world.expect_runs(300.0, &runs);

    // What the action has changed is drawn although the later press is refused.
    let mut world = on_w();
    world.empty.insert("c");
    world.press('C', 200.0);
    world.command(Command::Show("c".to_owned()), 201.0);
    world.expect(
        500.0,
        &[
            "200 light",
            "200.2 run w:days done",
            "202.2 save w {\"n\":1}",
            "202.2 run c",
            "204.2 dark",
            "204.2 refused",
            "289.9 run w:days",
            "291.9 show",
        ],
    );
}

#[test]
fn an_action_ends_the_wait_of_next() {
    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.skip(199.0);
    world.press('A', 200.0);
    world.press('B', 200.5);
    world.expect_runs(300.0, &["200.7 run w:hours"]);
}

#[test]
fn an_action_that_leaves_nothing_to_show_leads_to_the_list() {
    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.skip(199.0);
    world.empty.insert("w");
    world.job_time = 2.0;
    world.command(Command::Show("c".to_owned()), 200.0);
    world.press('C', 200.5);
    world.expect(
        300.0,
        &[
            "200 light",
            "200 run c",
            "202 run w:days done",
            "204 run a",
            "206 show fast",
            "215.5 dark",
        ],
    );
}

#[test]
fn a_press_tries_a_resting_screen_once() {
    let resting = |fails: bool| {
        // The others can be drawn, but it is not their time.
        let mut setup = at_night();
        setup.settings.screens[3].when = None;
        let mut world = World::new(setup);
        world.skip(2000.0);
        let screens = if fails {
            &mut world.failing
        } else {
            &mut world.empty
        };
        screens.insert("w");
        world.skip(2899.0);
        world
    };
    for (command, run) in [
        (Command::Refresh, "2900 run w:days"),
        (Command::Action("switch".to_owned()), "2900 run w:hours"),
    ] {
        let mut world = resting(false);
        world.command(command.clone(), 2900.0);
        let still_empty = ["2900 light", run, "2900.2 dark", "2900.2 refused"];
        world.expect(3500.0, &still_empty);

        let mut world = resting(true);
        world.command(command, 2900.0);
        let still_failing = ["2900 light", run, "2900.2 dark", "2900.2 failed"];
        world.expect(3500.0, &still_failing);
    }
}

#[test]
fn a_failed_action_is_not_sent_again() {
    let mut world = World::new(setup());
    world.gives.insert("w", (json!({ "n": 1 }), json!({})));
    world.press('D', 100.0);
    // The panel has rested by then.
    world.skip(299.0);
    world.failing.insert("w");
    world.press('C', 300.0);
    world.expect(
        360.0,
        &[
            "300 light",
            "300.2 run w:days done",
            "300.4 dark",
            "300.4 failed",
        ],
    );
    world.failing.clear();
    world.expect(400.0, &["360.4 run w:days"]);
    assert_eq!(world.last_job().state, object(json!({ "n": 1 })));

    // It is reported although another screen has been chosen since.
    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.skip(199.0);
    world.failing.insert("w");
    world.job_time = 2.0;
    world.press('C', 200.0);
    world.press('A', 200.7);
    world.expect(
        203.0,
        &[
            "200 light",
            "200.2 run w:days done",
            "202.2 failed",
            "202.2 run a",
        ],
    );
}

// Views, data, failures, time

#[test]
fn switching_the_view() {
    let mut world = World::new(w_first());
    for at in [100.0, 200.0, 300.0] {
        world.press('B', at);
    }
    let runs = [
        "0 run w:days",
        "100.2 run w:hours",
        "200.2 run w:days",
        "300.2 run w:hours",
        "900.2 run w:days",
    ];
    world.expect_runs(1000.0, &runs);

    // The view is forgotten when the screen leaves the panel.
    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.press('B', 200.0);
    world.press('D', 300.0);
    world.press('D', 400.0);
    let runs = [
        "0 run a",
        "100.2 run w:days",
        "200.2 run w:hours",
        "300.2 run a",
        "400.2 run w:days",
    ];
    world.expect_runs(500.0, &runs);

    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.press('B', 200.0);
    world.press('A', 300.0);
    world.skip(399.0);
    world.press('D', 400.0);
    world.expect_runs(500.0, &["400.2 run w:days"]);
}

#[test]
fn a_view_of_its_own_comes_first() {
    let with_view = |view: &str| {
        let mut setup = w_first();
        setup.settings.screens[0].view = Some(view.to_owned());
        setup
    };
    let mut world = World::new(with_view("hours"));
    world.press('B', 100.0);
    let runs = [
        "0 run w:hours",
        "100.2 run w:days",
        "700.2 run w:hours", // the choice by hand is over
    ];
    world.expect_runs(800.0, &runs);
    let draft = world.app.draft(with_view("hours"), "w", world.now);
    assert_eq!(draft.unwrap().view.as_deref(), Some("hours"));

    World::new(with_view("weeks")).expect_runs(100.0, &["0 run w:days"]);
}

/// `c` is the first screen and has three pages.
fn with_pages(more: &str) -> World {
    let mut world = World::new(setup_with(|setup| {
        setup
            .plugins
            .extend([plugin("c", &format!("{more}{PAGES}"))]);
        setup.settings.screens.rotate_left(2);
    }));
    world.pages = 3;
    world
}

#[test]
fn pages_go_round() {
    let mut world = with_pages("");
    for at in [100.0, 200.0, 300.0, 400.0] {
        world.press('B', at);
    }
    let runs = [
        "0 run c",
        "100.2 run c page 1",
        "200.2 run c page 2",
        "300.2 run c",
        "400.2 run c page 1",
    ];
    world.expect_runs(500.0, &runs);

    let mut world = with_pages("");
    world.press('C', 100.0);
    world.expect_runs(200.0, &["0 run c", "100.2 run c page 2"]);
}

#[test]
fn a_single_page_has_no_next() {
    let mut world = with_pages("");
    world.pages = 1;
    world.skip(99.0);
    world.command(Command::Action("next-page".to_owned()), 100.0);
    world.command(Command::Action("previous-page".to_owned()), 101.0);
    world.expect(200.0, &["100 refused", "101 refused"]);
}

#[test]
fn the_job_decides_the_page() {
    let mut world = with_pages("");
    world.press('C', 100.0);
    world.skip(199.0);
    world.pages = 2;
    world.command(Command::Refresh, 200.0);
    world.expect_runs(299.0, &["200 run c page 2"]);
    world.press('B', 300.0);
    world.expect_runs(400.0, &["300.2 run c"]);
}

#[test]
fn the_page_goes_back_with_the_view() {
    let mut world = with_pages("");
    world.press('B', 100.0);
    let runs = ["0 run c", "100.2 run c page 1", "700.2 run c"];
    world.expect_runs(800.0, &runs);

    let mut world = with_pages("");
    world.press('B', 100.0);
    world.press('A', 200.0);
    world.skip(299.0);
    world.command(Command::Show("c".to_owned()), 300.0);
    world.expect_runs(400.0, &["300 run c"]);

    let views = &ACTIONS[..ACTIONS.rfind("[[action]]").unwrap()];
    let mut world = with_pages(views);
    world.command(Command::Action("next-page".to_owned()), 100.0);
    world.command(Command::Action("switch".to_owned()), 200.0);
    let runs = ["0 run c:days", "100 run c:days page 1", "200 run c:hours"];
    world.expect_runs(300.0, &runs);
}

#[test]
fn a_page_is_turned_while_the_panel_draws() {
    let mut world = with_pages("");
    for at in [1.0, 2.0, 3.0] {
        world.press('B', at);
    }
    world.expect_runs(100.0, &["0 run c", "19.2 run c page 1"]);
}

#[test]
fn the_evening_view_comes_by_itself() {
    let mut world = World::at(with_t(""), Some("2026-12-29T16:00:00Z".parse().unwrap()));
    world.skip(3599.0);
    let hour = 3600.0;
    world.expect_runs(hour + 60.0, &["3600 run t:tomorrow"]);
    world.skip(7.0 * hour - 1.0);
    world.expect_runs(7.0 * hour + 60.0, &["25200 run t:today"]);

    // Between two steps as well.
    let mut setup = with_t("");
    let at_half_past = TODAY.replace("18:00", "18:30");
    setup.plugins.extend([plugin("t", &at_half_past)]);
    let mut world = World::at(setup, Some("2026-12-29T16:00:00Z".parse().unwrap()));
    world.skip(hour - 1.0);
    let runs = ["3600 run t:today", "5400 run t:tomorrow"];
    world.expect_runs(2.0 * hour - 1.0, &runs);
}

#[test]
fn a_chosen_view_outlasts_the_hour() {
    // It is 17:00.
    let mut world = World::at(with_t(""), Some("2026-12-29T16:00:00Z".parse().unwrap()));
    world.skip(3299.0);
    world.command(Command::Action("switch".to_owned()), 3300.0);
    let runs = ["3300 run t:tomorrow", "3600 run t:tomorrow"];
    world.expect_runs(7199.0, &runs);
    world.command(Command::Action("switch".to_owned()), 7300.0);
    let runs = [
        "7200 run t:tomorrow",
        "7300 run t:today",
        "7900 run t:tomorrow",
    ];
    world.expect_runs(8000.0, &runs);
}

/// The plugin of one screen shows the weather.
fn with_weather(id: &str) -> Setup {
    setup_with(|setup| {
        let actions = if id == "w" { ACTIONS } else { "" };
        let uses = format!("uses = [\"weather\"]\n{actions}");
        setup.plugins.extend([plugin(id, &uses)]);
    })
}

#[test]
fn data_come_before_the_first_picture() {
    let mut world = World::new(with_weather("a"));
    world.expect(60.0, &["0 fetch weather", "0.5 run a", "0.7 show"]);

    let mut world = World::new(with_weather("a"));
    world.offline = true;
    world.expect(
        3600.0,
        &[
            "0 fetch weather",
            "0.5 run b",
            "0.7 show",
            "60.5 fetch weather",
            "181 fetch weather",
            "421.5 fetch weather",
            "902 fetch weather",
            "1862.5 fetch weather",
            "2700 run b",
        ],
    );
    world.expect(5000.0, &["3663 fetch weather"]);
    world.offline = false;
    let arrived = ["5463.5 fetch weather", "5464 run a", "5464.2 show"];
    world.expect(5500.0, &arrived);
}

#[test]
fn a_press_does_not_wait_for_a_pause() {
    let failed_an_hour_ago = || {
        let mut world = World::new(with_weather("w"));
        world.offline = true;
        world.skip(3990.0);
        world
    };
    let mut world = failed_an_hour_ago();
    world.offline = false;
    world.press('D', 4000.0);
    world.expect(
        4100.0,
        &[
            "4000 light",
            "4000.2 fetch weather",
            "4000.7 run w:days",
            "4000.9 show fast",
            "4010.4 dark",
        ],
    );

    let mut world = failed_an_hour_ago();
    world.press('D', 4000.0);
    world.expect(
        4050.0,
        &[
            "4000 light",
            "4000.2 fetch weather",
            "4000.7 dark",
            "4000.7 refused",
        ],
    );
}

fn calendar(name: &str, link: &str) -> Calendar {
    Calendar {
        name: name.to_owned(),
        link: Link::new(link).unwrap(),
    }
}

#[test]
fn all_calendars_are_one_feed() {
    let mut setup = setup();
    let (id, manifest) = plugin("a", "uses = [\"calendars\"]");
    setup.plugins.insert(id, manifest);
    let of_a = |setup: &Setup| {
        let (screen, manifest) = setup.screen("a").unwrap();
        feeds(&setup.settings, screen, manifest)
    };
    assert_eq!(of_a(&setup), []); // nobody has a calendar yet

    setup.settings.calendars = vec![calendar("Work", "https://a.example/1")];
    assert_eq!(of_a(&setup), [(Feed::Calendars, 60)]);

    let same = |change: fn(&mut Settings)| {
        let mut other = setup.clone();
        change(&mut other.settings);
        same_data(&Feed::Calendars, &setup, &other)
    };
    assert!(same(|settings| settings.fast = false));
    assert!(same(|settings| {
        settings.place.as_mut().unwrap().name = "Home".to_owned();
    }));
    assert!(!same(|settings| {
        settings.calendars[0] = calendar("Work", "https://a.example/2");
    }));
    assert!(!same(|settings| {
        settings.place.as_mut().unwrap().time_zone = "Asia/Tokyo".to_owned();
    }));
}

/// The days of its events depend on where they are seen.
#[test]
fn a_calendar_of_a_plugin_belongs_to_a_zone() {
    let mut setup = setup();
    let source = |name: &str, format: &str| {
        format!(
            "[[sources]]\nname = \"{name}\"\nurl = \"https://a.example\"\nformat = \"{format}\"\nevery = \"6h\"\n"
        )
    };
    let sources = source("trips", "calendar") + &source("rates", "json");
    let (id, manifest) = plugin("a", &sources);
    setup.plugins.insert(id, manifest);
    let same = |old: &Setup, new: &Setup| {
        ["trips", "rates"].map(|name| {
            let (screen, name) = ("a".to_owned(), name.to_owned());
            same_data(&Feed::Source { screen, name }, old, new)
        })
    };
    let mut elsewhere = setup.clone();
    elsewhere.settings.place = Some(tokyo());
    assert_eq!(same(&setup, &elsewhere), [false, true]);
    let mut own = setup.clone();
    own.settings.screens[0].place = Some(tokyo());
    assert_eq!(same(&setup, &own), [false, true]);
    assert_eq!(same(&own, &elsewhere), [true, true]);
}

fn tokyo() -> Place {
    Place {
        name: "Tokyo".to_owned(),
        latitude: 35.69,
        longitude: 139.69,
        time_zone: "Asia/Tokyo".to_owned(),
    }
}

#[test]
fn a_place_of_its_own_has_its_own_weather() {
    let setup = || {
        setup_with(|setup| {
            setup.plugins.extend([plugin("w", "uses = [\"weather\"]")]);
            setup.settings.screens = vec![screen("here", "w"), screen("there", "w")];
            setup.settings.screens[1].place = Some(tokyo());
        })
    };
    let fetches = |change: fn(&mut Settings)| {
        let mut world = World::new(setup());
        world.skip(299.0);
        let mut other = setup();
        change(&mut other.settings);
        world.change(300.0, other, None);
        world.until(400.0);
        world.log.retain(|line| line.contains(" fetch "));
        world.log
    };
    let mut world = World::new(setup());
    world.until(10.0);
    world.log.retain(|line| line.contains(" fetch "));
    assert_eq!(world.log, ["0 fetch weather", "0 fetch weather of there"]);

    assert_eq!(fetches(|settings| settings.fast = false), [""; 0]);
    let there = fetches(|settings| settings.screens[1].place.as_mut().unwrap().latitude = 1.0);
    assert_eq!(there, ["300 fetch weather of there"]);
    let here = fetches(|settings| settings.place.as_mut().unwrap().latitude = 1.0);
    assert_eq!(here, ["300 fetch weather"]);
}

#[test]
fn a_place_of_its_own_has_its_own_time() {
    let there = |uses: &str| {
        setup_with(|setup| {
            let daily = format!("uses = {uses}\n{}", &TODAY[TODAY.find("views").unwrap()..]);
            let (id, mut manifest) = plugin("t", &daily);
            manifest.update_minutes = 24 * 60;
            setup.plugins.insert(id, manifest);
            setup.settings.screens = vec![screen("t", "t")];
            setup.settings.screens[0].place = Some(tokyo());
        })
    };
    // It is 08:15 in Berlin and 16:15 in Tokyo, where 18:00 and midnight come earlier.
    let mut world = World::new(there("[\"weather\"]"));
    let runs = [
        "0.5 run t:today",
        "6300 run t:tomorrow",
        "27900 run t:today",
    ];
    world.expect_runs(56700.0, &runs);

    // An appointment at ten stays at ten.
    let mut world = World::new(there("[\"weather\", \"calendars\"]"));
    let runs = [
        "0.5 run t:today",
        "35100 run t:tomorrow",
        "56700 run t:today",
    ];
    world.expect_runs(56701.0, &runs);

    // The panel need not have a place.
    let mut setup = there("[\"weather\"]");
    setup.settings.place = None;
    let mut world = World::new(setup);
    world.until(10.0);
    assert_eq!(world.log[0], "0 fetch weather of t");
    world.expect_runs(7000.0, &["0.5 run t:today", "6300 run t:tomorrow"]);
}

#[test]
fn data_can_be_renewed() {
    let mut world = World::new(with_weather("a"));
    world.slow.insert(Feed::Weather(None), 5.0);
    world.skip(99.0);
    let renew = |feed| Event::Renew(feed);
    world.event(renew(Feed::Weather(None)), 100.0);
    world.event(renew(Feed::Weather(None)), 101.0);
    world.event(renew(Feed::Calendars), 102.0); // nobody needs it
    world.expect(1800.0, &["100 fetch weather"]);
}

/// `t` is the first screen: weather, one calendar and an evening view.
fn with_t(more: &str) -> Setup {
    setup_with(|setup| {
        let today = format!("{TODAY}{more}");
        setup.plugins.extend([plugin("t", &today)]);
        setup.settings.screens.insert(0, screen("t", "t"));
        setup.settings.calendars = vec![calendar("Work", "https://a.example/1")];
    })
}

/// `a` shows calendars, of which there is one.
fn with_calendars() -> Setup {
    setup_with(|setup| {
        let calendars = "uses = [\"calendars\"]";
        setup.plugins.extend([plugin("a", calendars)]);
        setup.settings.calendars = vec![calendar("Work", "https://a.example/1")];
    })
}

#[test]
fn calendars_are_fetched_every_hour() {
    let fetches = |setup: Setup| {
        let mut world = World::new(setup);
        world.until(3700.0);
        world.log.retain(|line| line.contains("fetch calendars"));
        world.log
    };
    let hourly = ["0 fetch calendars", "3600 fetch calendars"];
    assert_eq!(fetches(with_calendars()), hourly);
    let mut both = with_calendars();
    both.plugins.extend([plugin("b", "uses = [\"calendars\"]")]);
    assert_eq!(fetches(both), hourly);

    let mut none = with_t("");
    none.settings.calendars.clear();
    assert!(fetches(none.clone()).is_empty());
    let mut world = World::new(none);
    let weather_only = ["0 fetch weather", "0.5 run t:today", "0.7 show"];
    world.expect(60.0, &weather_only);
}

#[test]
fn other_calendars_are_fetched_at_once() {
    let changed = |change: fn(&mut Settings), effects: &[&str]| {
        let mut world = World::new(with_calendars());
        world.skip(299.0);
        let mut setup = with_calendars();
        change(&mut setup.settings);
        world.change(300.0, setup, None);
        world.expect(400.0, effects);
    };
    let fetched = ["300 fetch calendars", "300.5 run a"];
    changed(
        |settings| settings.calendars[0] = calendar("Work", "https://a.example/2"),
        &fetched,
    );
    changed(
        |settings| settings.place.as_mut().unwrap().time_zone = "Asia/Tokyo".to_owned(),
        &fetched,
    );
    changed(
        |settings| settings.place.as_mut().unwrap().name = "Home".to_owned(),
        &["300 run a"],
    );
}

#[test]
fn a_screen_rests_only_when_all_its_data_failed() {
    let fetches = ["0 fetch weather", "0 fetch calendars"];
    for (dead, slow) in [
        (Feed::Calendars, Feed::Weather(None)),
        (Feed::Weather(None), Feed::Calendars),
    ] {
        for (first, last) in [(&dead, &slow), (&slow, &dead)] {
            let mut world = World::new(with_t(""));
            world.dead.insert(dead.clone());
            world.slow.insert(first.clone(), 1.0);
            world.slow.insert(last.clone(), 2.0);
            world.expect(
                50.0,
                &[&fetches[..], &["2 run t:today", "2.2 show"]].concat(),
            );
        }
    }

    let mut world = World::new(with_t(""));
    world.offline = true;
    world.expect(50.0, &[&fetches[..], &["0.5 run a", "0.7 show"]].concat());
    world.skip(1000.0);
    world.offline = false;
    world.dead.insert(Feed::Weather(None));
    world.slow.insert(Feed::Weather(None), 1.0);
    let arrived = [
        "1862.5 fetch weather",
        "1862.5 fetch calendars",
        "1863 run t:today",
        "1863.2 show",
    ];
    world.expect(2000.0, &arrived);

    let mut world = World::new(with_t(SOURCE));
    world.dead.insert(Feed::Source {
        screen: "t".to_owned(),
        name: "rates".to_owned(),
    });
    world.expect_runs(50.0, &["0.5 run a"]);
}

#[test]
fn a_press_does_not_wait_for_data_that_failed() {
    let mut setup = with_t("");
    let done = &ACTIONS[ACTIONS.rfind("[[action]]").unwrap()..];
    let scripted = format!("script = \"main.js\"{TODAY}{done}");
    setup.plugins.extend([plugin("t", &scripted)]);
    let mut world = World::new(setup);
    world.dead.insert(Feed::Calendars);
    world.command(Command::Show("a".to_owned()), 100.0);
    world.skip(199.0);
    world.command(Command::Show("t".to_owned()), 200.0);
    world.command(Command::Action("done".to_owned()), 250.0);
    world.expect_runs(300.0, &["200 run t:today", "250 run t:today done"]);
}

#[test]
fn first_data_do_not_wait() {
    let mut world = World::new(with_t(""));
    world.dead.insert(Feed::Calendars);
    world.skip(400.0);
    // Until it is fetched again.
    world.dead.clear();
    let first = ["421.5 fetch calendars", "422 run t:today"];
    world.expect(1000.0, &first);
    world.expect_runs(6200.0, &["2700 run t:today"]);

    // Not even if a job without them runs at that moment, but the panel has to rest.
    let mut world = World::new(with_t(""));
    world.slow.insert(Feed::Calendars, 31.0);
    world.job_time = 2.0;
    world.expect_runs(1000.0, &["30 run t:today", "231 run t:today"]);
}

#[test]
fn a_slow_fetch_does_not_hold_up_the_day() {
    let mut world = World::new(with_t(""));
    world.slow.insert(Feed::Calendars, 100.0);
    world.expect(
        900.0,
        &[
            "0 fetch weather",
            "0 fetch calendars",
            "30 run t:today",
            "30.2 show",
            "229.2 run t:today",
        ],
    );
    world.number = 1;
    world.command(Command::Refresh, 1000.0);
    world.expect(
        1700.0,
        &[
            "1000 light",
            "1000 fetch weather",
            "1000 fetch calendars",
            "1030 run t:today",
            "1030.2 show fast",
            "1039.7 dark",
        ],
    );

    // Nothing else has arrived either: another screen comes, and `t` as soon as it can.
    let mut world = World::new(with_t(""));
    world.slow.insert(Feed::Weather(None), 100.0);
    world.slow.insert(Feed::Calendars, 300.0);
    let runs = ["30 run a", "229.2 run t:today", "428.4 run t:today"];
    world.expect_runs(1000.0, &runs);
}

#[test]
fn forgotten_data_are_not_there() {
    let has = |world: &World| {
        [Feed::Weather(None), Feed::Calendars].map(|feed| world.app.has_data(&feed))
    };
    let mut world = World::new(with_t(""));
    world.until(0.1);
    assert_eq!(has(&world), [false, false]);
    world.until(100.0);
    assert_eq!(has(&world), [true, true]);

    world.offline = true;
    let mut setup = with_t("");
    setup.settings.calendars[0] = calendar("Work", "https://a.example/2");
    world.change(100.0, setup.clone(), None);
    assert_eq!(has(&world), [true, false]);
    world.offline = false;
    world.until(300.0);
    assert_eq!(has(&world), [true, true]);

    setup.settings.place.as_mut().unwrap().time_zone = "Asia/Tokyo".to_owned();
    world.change(300.0, setup.clone(), None);
    assert_eq!(has(&world), [false, false]);
    world.until(400.0);
    world.change(400.0, setup, Some(json!({})));
    assert_eq!(has(&world), [false, false]);
}

#[test]
fn new_data_wait_for_the_next_update() {
    let mut world = World::new(with_weather("a"));
    world.number = 1;
    world.expect(
        4000.0,
        &[
            "0 fetch weather",
            "0.5 run a",
            "0.7 show",
            "1800 fetch weather",
            "2700 run a",
            "3600 fetch weather",
        ],
    );

    let mut world = World::new(setup_with(|setup| {
        setup
            .plugins
            .extend([plugin("a", SOURCE), plugin("x", SOURCE)]);
    }));
    world.expect(
        1500.0,
        &[
            "0 fetch a.rates",
            "0.5 run a",
            "0.7 show",
            "600 fetch a.rates",
            "1200 fetch a.rates",
        ],
    );
}

#[test]
fn refresh_now_fetches_first() {
    let with_refresh = || {
        let mut setup = with_weather("a");
        setup.settings.buttons.insert("B".to_owned(), Role::Refresh);
        let mut world = World::new(setup);
        world.skip(99.0);
        world
    };
    let mut world = with_refresh();
    world.press('B', 100.0);
    world.press('B', 100.3);
    let unchanged = [
        "100 light",
        "100.2 fetch weather",
        "100.7 run a",
        "100.9 dark",
    ];
    world.expect(199.0, &unchanged);
    world.number = 1;
    world.press('B', 200.0);
    world.expect(
        299.0,
        &[
            "200 light",
            "200.2 fetch weather",
            "200.7 run a",
            "200.9 show fast",
            "210.4 dark",
        ],
    );

    let mut world = with_refresh();
    world.offline = true;
    world.press('B', 100.0);
    world.expect(150.0, &unchanged);

    // Another choice does not wait for the fetch.
    let mut setup = with_weather("a");
    setup.plugins.extend([plugin("c", "uses = [\"weather\"]")]);
    let mut world = World::new(setup);
    world.skip(99.0);
    world.command(Command::Refresh, 100.0);
    world.command(Command::Show("c".to_owned()), 100.1);
    let runs = ["100 light", "100 fetch weather", "100.1 run c"];
    world.expect(100.2, &runs);

    // Nor does the next step, when a fetch begins at the same time.
    let mut world = World::new(with_weather("a"));
    world.command(Command::Refresh, 900.0);
    world.skip(1000.0);
    world.expect(2800.0, &["2700 fetch weather", "2700 run a"]);
}

#[test]
fn a_failure_leaves_the_picture() {
    let mut world = World::new(setup());
    world.skip(2000.0);
    world.failing.insert("a");
    world.expect(
        2999.0,
        &[
            "2700 run a",
            "2700.2 failed",
            "2760.2 run a",
            "2760.4 failed",
            "2820.4 run a",
            "2820.6 failed",
            "2820.6 run b",
            "2820.8 show",
        ],
    );
    world.command(Command::Show("a".to_owned()), 3000.0);
    world.expect(
        4000.0,
        &["3000 light", "3000 run a", "3000.2 dark", "3000.2 failed"],
    );
    world.failing.clear();
    world.expect(5000.0, &["4800.2 run a", "4800.4 show"]);

    // A success begins the count anew.
    let mut world = World::new(setup());
    world.failing.insert("a");
    world.until(100.0);
    world.failing.clear();
    world.until(2000.0);
    world.failing.insert("a");
    let runs = [
        "0 run a",
        "60.2 run a",
        "120.4 run a",
        "2700 run a",
        "2760.2 run a",
        "2820.4 run a",
        "2820.6 run b",
    ];
    world.expect_runs(3000.0, &runs);
}

#[test]
fn state_changes_only_on_success() {
    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.until(150.0);
    world.gives.insert("w", (json!({ "n": 1 }), json!({})));
    world.press('C', 200.0);
    world.until(299.0);
    assert_eq!(world.last_job().state, Map::new());
    world.failing.insert("w");
    world.press('C', 300.0);
    world.until(301.0);
    world.until(361.0);
    assert_eq!(world.last_job().event, PluginEvent::Draw);
    assert_eq!(world.last_job().state, object(json!({ "n": 1 })));
}

#[test]
fn a_new_state_is_saved() {
    let mut world = World::new(w_first());
    let state = |n: u32| (json!({ "n": n }), json!({}));
    world.gives.insert("w", state(1));
    world.expect(60.0, &["0 run w:days", "0.2 save w {\"n\":1}", "0.2 show"]);
    world.command(Command::Refresh, 100.0);
    world.expect(150.0, &["100 light", "100 run w:days", "100.2 dark"]);

    world.gives.insert("w", state(2));
    world.failing.insert("w");
    world.command(Command::Refresh, 200.0);
    world.expect(
        205.0,
        &["200 light", "200 run w:days", "200.2 dark", "200.2 failed"],
    );

    // A press makes the job old.
    world.failing.clear();
    world.job_time = 2.0;
    world.command(Command::Refresh, 210.0);
    world.command(Command::Show("b".to_owned()), 211.0);
    world.expect(
        250.0,
        &[
            "210 light",
            "210 run w:days",
            "212 save w {\"n\":2}",
            "212 run b",
            "214 show fast",
            "223.5 dark",
        ],
    );

    // The states of a new setup come from outside, and the job before it no longer counts.
    world.gives.insert("w", state(3));
    world.command(Command::Show("w".to_owned()), 400.0);
    world.change(401.0, w_first(), Some(json!({ "w": { "n": 5 } })));
    world.gives.clear();
    world.expect(
        450.0,
        &[
            "400 light",
            "400 run w:days",
            "402 run w:days",
            "404 show fast",
            "413.5 dark",
        ],
    );
}

#[test]
fn a_failed_refresh_is_repeated() {
    let mut world = World::new(setup());
    world.panel_broken = true;
    world.until(20.0);
    world.panel_broken = false;
    let shown_twice = [
        "0 run a",
        "0.2 show",
        "19.2 failed",
        "199.2 run a",
        "199.4 show",
    ];
    world.expect(1000.0, &shown_twice);
}

#[test]
fn a_clock_jump_moves_the_schedule_only() {
    for (jump, then) in [(3, "700 run c"), (-3, "700 run a")] {
        let mut world = World::new(setup_with(|setup| {
            setup.settings.screens[0].when = hours(5, 6);
            setup.settings.screens[1].when = hours(1, 2);
        }));
        world.command(Command::Show("b".to_owned()), 100.0);
        world.skip(300.0);
        world.jump(jump);
        world.expect_runs(1000.0, &["300 run b", then]);
    }
}

#[test]
fn a_deadline_that_has_just_passed_is_not_missed() {
    let mut world = World::new(setup());
    world.button('A', true, 100.0);
    assert_eq!(world.app.wait(world.now), seconds(0.8));
    world.go(seconds(100.9));
    assert_eq!(world.app.wait(world.now), Duration::ZERO);
}

#[test]
fn without_a_clock_no_screen_starts() {
    let mut world = World::at(with_weather("b"), None);
    world.press('D', 10.0);
    world.press('A', 20.0);
    let refused = ["10 refused", "20 light", "20.2 dark", "20.2 refused"];
    world.expect(179.0, &refused);
    world.command(Command::Next, 200.0);
    world.expect(1000.0, &["180 run no-clock", "180.2 show", "200 refused"]);
    world.now.wall = Some(START.parse().unwrap());
    let started = ["1000 fetch weather", "1000 run a", "1000.2 show"];
    world.expect(1050.0, &started);
}

#[test]
fn without_a_clock_it_asks_often() {
    let mut world = World::at(setup(), None);
    assert_eq!(world.app.wait(world.now), Duration::ZERO);
    world.send(Event::Tick);
    assert_eq!(world.app.wait(world.now), seconds(5.0));
    world.now.wall = Some(START.parse().unwrap());
    assert_eq!(world.app.wait(world.now), Duration::ZERO);
    world.send(Event::Tick);
    assert_eq!(world.app.wait(world.now), seconds(60.0));
}

#[test]
fn a_draft_changes_nothing() {
    let mut world = World::new(w_first());
    world.gives.insert("w", (json!({ "n": 1 }), json!({})));
    world.command(Command::Action("switch".to_owned()), 30.0);
    world.skip(60.0);
    let shown = world.last_job().clone();
    assert_eq!(shown.view.as_deref(), Some("hours"));

    let draft = |world: &World, setup: Setup, screen| world.app.draft(setup, screen, world.now);
    let same = draft(&world, w_first(), "w").unwrap();
    let expected = Job {
        event: PluginEvent::Draw,
        view: Some("days".to_owned()),
        now: world.now.wall.unwrap(),
        ..shown
    };
    assert_eq!(same, expected);

    let mut other = w_first();
    other.settings.labels = false;
    other.settings.screens.push(screen("new", "w"));
    assert_eq!(draft(&world, other.clone(), "w").unwrap().line, []);
    assert_eq!(
        draft(&world, other.clone(), "new").unwrap().state,
        Map::new()
    );
    assert_eq!(draft(&world, other.clone(), "nobody"), None);
    other.settings.screens[0].plugin = "a".to_owned();
    assert_eq!(draft(&world, other.clone(), "w").unwrap().state, Map::new());

    world.expect(90.0, &[]);
    assert_eq!(*world.app.setup(), w_first());
    world.now.wall = None;
    assert_eq!(draft(&world, w_first(), "w"), None);
}

// Home and notices

#[test]
fn home_follows_the_first() {
    const KNOWN: [&str; 2] = ["calendar", "board"];
    let looks = "looks = [\"calendar\", \"board\"]";
    let setup = |looks_of: &[(&str, &str)]| {
        setup_with(|setup| {
            setup
                .plugins
                .extend([plugin("a", looks), plugin("b", looks)]);
            let screens = looks_of.iter().map(|&(id, look)| Screen {
                theme: Some(look.to_owned()),
                ..screen(id, id)
            });
            setup.settings.screens = screens.collect();
        })
    };
    let (a, b) = (("a", "calendar"), ("b", "board"));
    assert_eq!(setup(&[a, b]).own_look(&KNOWN), "calendar");
    assert_eq!(setup(&[b, a]).own_look(&KNOWN), "board");
    assert_eq!(setup(&[]).own_look(&KNOWN), "calendar");

    for (after, runs) in [
        (setup(&[("a", "board"), b]), &["110 run home"][..]),
        (setup(&[a, ("b", "calendar")]), &[]),
    ] {
        let mut world = World::new(setup(&[a, b]));
        world.command(Command::Home, 80.0);
        world.skip(109.0);
        world.change(110.0, after, None);
        world.expect_runs(130.0, runs);
    }
}

#[test]
fn a_hold_opens_home() {
    let mut world = World::new(five(4));
    world.skip(99.0);
    world.button('A', true, 100.0);
    world.button('A', false, 105.0);
    let opened = [
        "100 light",
        "100.8 run home new",
        "101 show fast",
        "110.5 dark",
    ];
    world.expect(170.0, &opened);
    assert_eq!(world.app.on_panel(), Some(&Page::Home));

    let home = world.last_job();
    let tiles = home.tiles.iter();
    let tiles: Vec<_> = tiles
        .map(|tile| (&*tile.screen, tile.button.as_deref(), tile.presses))
        .collect();
    let expected = [
        ("a", Some("B"), 1),
        ("b", Some("C"), 2),
        ("c", Some("D"), 3),
        ("d", None, 4),
        ("e", None, 5),
    ];
    assert_eq!(tiles, expected);
    let meanings: Vec<_> = home
        .line
        .iter()
        .map(|label| label.meaning.clone())
        .collect();
    let screen = |id: &str| Meaning::Screen(id.to_owned());
    let expected = [Meaning::Next, screen("a"), screen("b"), screen("c")];
    assert_eq!(meanings, expected);
}

#[test]
fn buttons_on_home_open_its_tiles() {
    let on_home = || {
        let mut world = World::new(setup_with(|setup| {
            *setup = five(4);
            let roles = [("C", Role::Refresh), ("D", Role::Screen("e".to_owned()))];
            let roles = roles.map(|(name, role)| (name.to_owned(), role));
            setup.settings.buttons = roles.into();
        }));
        world.command(Command::Show("b".to_owned()), 50.0);
        world.hold('A', 100.0);
        world.skip(102.0);
        world
    };
    let mut world = on_home();
    world.press('C', 120.0); // chosen by hand already, but Home lies over it
    world.expect_runs(200.0, &["120.2 run b"]);

    let mut world = on_home();
    world.press('D', 103.0);
    world.expect_runs(200.0, &["110.5 run c"]);

    // Nothing to show: Home stays as long as it would have.
    let mut world = on_home();
    world.empty.insert("c");
    world.press('D', 120.0);
    let refused = [
        "110.5 dark",
        "120 light",
        "120.2 run c",
        "120.4 dark",
        "120.4 refused",
    ];
    world.expect(170.0, &refused);
    world.expect_runs(200.0, &["170.5 run b"]);

    // The panel has more buttons than Home has tiles.
    let mut world = World::new(only(2));
    world.hold('A', 100.0);
    world.skip(119.0);
    world.press('D', 120.0);
    world.expect(130.0, &["120 refused"]);
}

#[test]
fn home_counts_what_next_does() {
    let mut world = World::new(five(4));
    world.empty.insert("b");
    world.command(Command::Show("b".to_owned()), 50.0);
    world.hold('A', 100.0);
    world.skip(119.0);
    let tiles = &world.last_job().tiles;
    let tiles: Vec<_> = tiles
        .iter()
        .map(|tile| (&*tile.screen, tile.button.as_deref()))
        .collect();
    let expected = [
        ("a", Some("B")),
        ("c", Some("C")),
        ("d", Some("D")),
        ("e", None),
    ];
    assert_eq!(tiles, expected);
    for at in [120.0, 120.5, 121.0] {
        world.press('A', at);
    }
    world.expect_runs(200.0, &["122.2 run d"]);
}

#[test]
fn home_closes_by_itself() {
    let mut world = World::new(setup());
    world.hold('A', 100.0);
    world.skip(120.0);
    world.expect(1000.0, &["170.5 run a", "170.7 show"]);

    let mut world = World::new(setup());
    world.press('D', 100.0);
    world.press('B', 200.0);
    world.hold('A', 300.0);
    world.skip(320.0);
    world.expect(700.0, &["370.5 run w:hours", "370.7 show"]);

    let mut world = World::new(setup());
    world.hold('A', 100.0);
    world.skip(120.0);
    world.press('C', 160.0);
    world.expect_runs(700.0, &["160.2 run b"]);

    // It returns to the screen that stood there, although its time is over.
    let mut world = World::new(at_night());
    world.command(Command::Show("c".to_owned()), 100.0);
    world.hold('A', 1000.0);
    world.skip(1020.0);
    world.expect_runs(2000.0, &["1070.5 run c"]);
}

#[test]
fn home_closes_although_a_press_stopped_it() {
    let mut world = World::new(five(4));
    world.empty.insert("b");
    world.command(Command::Home, 100.0);
    world.skip(119.0);
    world.job_time = 2.0;
    world.command(Command::Home, 120.0);
    world.press('C', 120.5);
    let runs = ["120 run home new", "122 run b", "184 run a"];
    world.expect_runs(1000.0, &runs);
}

#[test]
fn home_for_a_code_stays() {
    let code = |new| Command::Code { new };
    let mut world = World::new(setup());
    world.skip(99.0);
    world.command(code(true), 100.0);
    world.event(Event::SignedIn, 640.0);
    let effects = [
        "100 light",
        "100 run home new",
        "100.2 show fast",
        "109.7 dark",
        "640 run a",
        "640.2 show",
    ];
    world.expect(1000.0, &effects);

    let mut world = World::new(setup());
    world.command(code(true), 100.0);
    world.expect_runs(1000.0, &["0 run a", "100 run home new", "709.7 run a"]);

    let mut world = World::new(setup());
    world.hold('A', 100.0);
    world.event(Event::SignedIn, 130.0);
    world.expect_runs(1000.0, &["0 run a", "100.8 run home new", "170.5 run a"]);

    let mut world = World::new(setup());
    world.hold('A', 100.0);
    world.skip(120.0);
    world.command(code(false), 160.5);
    world.expect(1000.0, &["710.5 run a", "710.7 show"]);

    // It has closed just before the phone asked.
    let mut world = World::new(setup());
    world.command(code(false), 100.0);
    world.expect_runs(1000.0, &["0 run a", "100 run home", "709.7 run a"]);
}

#[test]
fn home_is_not_drawn_for_nothing() {
    let changed = |change: fn(&mut Setup)| {
        let mut setup = with_weather("b");
        change(&mut setup);
        setup
    };
    let mut world = World::new(changed(|_| {}));
    world.skip(1699.0);
    world.command(Command::Code { new: true }, 1700.0);
    world.skip(1720.0);
    let other_times = changed(|setup| setup.settings.screens[0].when = hours(1, 2));
    world.change(1810.0, other_times, Some(json!({ "w": { "n": 1 } })));
    let fetched = ["1800 fetch weather", "1810 fetch weather"];
    world.expect(1820.0, &fetched);

    world.number = 1;
    let russian = || changed(|setup| setup.settings.lang = Some("ru".to_owned()));
    world.change(1830.0, russian(), None);
    world.expect(1870.0, &["1830 run home", "1830.2 show"]);
    world.number = 2;
    world.panel_broken = true;
    world.event(Event::Door, 1880.0);
    world.until(1900.0);
    world.panel_broken = false;
    let repeated = [
        "1880 run home",
        "1880.2 show",
        "1899.2 failed",
        "2079.2 run home",
        "2079.4 show",
    ];
    world.expect(2200.0, &repeated);
    world.expect_runs(2400.0, &["2309.7 run a"]);

    // One that is still being made for the old address is made again, with the same code.
    let mut world = World::new(setup());
    world.job_time = 2.0;
    world.command(Command::Home, 100.0);
    world.event(Event::Door, 101.0);
    let runs = ["0 run a", "100 run home new", "102 run home"];
    world.expect_runs(150.0, &runs);
}

#[test]
fn a_home_that_fails_is_closed() {
    let mut world = World::new(setup());
    world.failing.insert("home");
    world.skip(99.0);
    world.command(Command::Home, 100.0);
    let failed = [
        "100 light",
        "100 run home new",
        "100.2 dark",
        "100.2 failed",
    ];
    world.expect(1000.0, &failed);
}

#[test]
fn one_button_reaches_home_by_next() {
    let with = |count| {
        setup_with(|setup| {
            *setup = only(count);
            setup.panel = panel(1);
        })
    };
    let mut world = World::new(with(2));
    for at in [100.0, 130.0, 160.0] {
        world.command(Command::Next, at);
    }
    let runs = ["0 run a", "101 run b", "131 run home new", "161 run a"];
    world.expect_runs(200.0, &runs);

    let mut world = World::new(with(1));
    world.until(10.0);
    assert_eq!(world.last_job().line[0].meaning, Meaning::Next);
    world.press('A', 100.0);
    world.press('A', 130.0);
    let runs = ["0 run a", "101.2 run home new", "131.2 run a"];
    world.expect_runs(180.0, &runs);

    // A screen without anything to show lies between.
    let mut world = World::new(with(2));
    world.empty.insert("b");
    world.press('A', 100.0);
    let runs = [
        "0 run a",
        "101.2 run b",
        "101.4 run home new",
        "171.1 run a",
    ];
    world.expect_runs(180.0, &runs);
}

#[test]
fn without_buttons_home_comes_from_the_phone() {
    let mut world = World::new(five(0));
    world.command(Command::Home, 100.0);
    world.expect_runs(150.0, &["0 run a", "100 run home new"]);
    let home = world.last_job();
    assert_eq!((home.tiles.len(), home.line.len()), (5, 0));
    let mut tiles = home.tiles.iter();
    assert!(tiles.all(|tile| tile.button.is_none() && tile.presses == 0));
}

#[test]
fn back_to_the_list_at_once() {
    let mut world = World::new(setup());
    assert_eq!(world.app.by_hand(), None);
    world.command(Command::Show("b".to_owned()), 100.0);
    world.skip(199.0);
    assert_eq!(world.app.by_hand(), Some(Some(seconds(700.0))));
    world.command(Command::List, 200.0);
    world.expect_runs(300.0, &["200 run a"]);
    assert_eq!(world.app.by_hand(), None);

    let mut world = World::new(setup_with(|setup| setup.settings.by_hand_minutes = 0));
    world.command(Command::Show("b".to_owned()), 100.0);
    assert_eq!(world.app.by_hand(), Some(None));
}

#[test]
fn an_empty_list_shows_its_notice() {
    let clock = START.parse().unwrap();
    for wall in [Some(clock), None] {
        let mut world = World::at(only(0), wall);
        world.expect(20.0, &["0 run start", "0.2 show"]);
        assert_eq!(world.last_job().now, wall.unwrap_or(Timestamp::UNIX_EPOCH));

        let mut setup = only(0);
        setup.settings.lang = Some("ru".to_owned());
        setup.settings.place = None;
        world.change(30.0, setup.clone(), None);
        setup.settings.place = only(0).settings.place;
        setup.settings.region = Some("DE".to_owned());
        world.change(40.0, setup.clone(), None);
        world.expect(50.0, &[]);

        world.now.wall = Some(clock);
        setup.settings.screens.push(screen("a", "a"));
        world.change(60.0, setup, None);
        world.expect(100.0, &["60 run a", "60.2 show"]);
        // The last screen goes again.
        world.change(110.0, only(0), None);
        world.expect(150.0, &["110 run start", "110.2 show"]);
    }

    // None has anything to show.
    let mut world = World::new(only(2));
    world.empty.extend(["a", "b"]);
    world.expect_runs(100.0, &["0 run a", "0.2 run b", "0.4 run start"]);
    world.empty.clear();
    world.expect_runs(3000.0, &["2700 run a"]);

    // The language of a notice that knew one is another matter.
    let in_language = |lang: &str| {
        let mut setup = only(0);
        setup.settings.lang = Some(lang.to_owned());
        setup
    };
    let mut world = World::new(in_language("en"));
    world.change(100.0, in_language("ru"), None);
    world.expect_runs(200.0, &["0 run start", "100 run start"]);
}

#[test]
fn without_a_clock_there_is_a_notice() {
    let mut world = World::at(setup(), None);
    world.expect(179.0, &[]);
    world.expect(200.0, &["180 run no-clock", "180.2 show"]);

    let mut world = World::at(setup(), None);
    world.hold('A', 10.0);
    let noticed = [
        "10 light",
        "10.8 run no-clock new",
        "11 show fast",
        "20.5 dark",
    ];
    world.expect(200.0, &noticed);
    let mut line = world.last_job().line.iter();
    assert!(line.all(|label| label.meaning == Meaning::Nothing));
    world.now.wall = Some(START.parse().unwrap());
    world.expect(230.0, &["200 run a", "200.2 show"]);
}

#[test]
fn without_data_there_is_a_notice() {
    let mut world = World::new(setup_with(|setup| {
        *setup = only(2);
        let weather = "uses = [\"weather\"]";
        setup
            .plugins
            .extend([plugin("a", SOURCE), plugin("b", weather)]);
    }));
    world.offline = true;
    world.expect(
        60.0,
        &[
            "0 fetch weather",
            "0 fetch a.rates",
            "0.5 run no-data",
            "0.7 show",
        ],
    );
    world.offline = false;
    // The data of `b` come first; `a` follows after the interval.
    world.expect_runs(1000.0, &["61 run b", "260.2 run a"]);

    world.offline = true;
    world.expect_runs(9000.0, &["2700 run a", "6300 run a"]);
}

#[test]
fn a_broken_list_says_so() {
    let mut world = World::new(only(1));
    world.failing.insert("a");
    let runs = [
        "0 run a",
        "60.2 run a",
        "120.4 run a",
        "120.6 run broken",
        "1920.6 run a",
    ];
    world.expect_runs(3700.0, &runs);
    world.failing.clear();
    world.expect(3800.0, &["3720.8 run a", "3721 show"]);

    let mut world = World::new(only(2));
    world.failing.insert("a");
    let runs = ["0 run a", "60.2 run a", "120.4 run a", "120.6 run b"];
    world.expect_runs(1000.0, &runs);

    // A plugin has been removed.
    let mut without = only(1);
    without.plugins.clear();
    let mut world = World::new(without);
    world.expect_runs(1000.0, &["0 run broken"]);
}

#[test]
fn a_notice_that_fails_is_tried_again() {
    let mut world = World::new(only(0));
    world.failing.insert("notice");
    let failed = ["0 run start", "0.2 failed", "60.2 run start", "60.4 failed"];
    world.expect(100.0, &failed);
    world.failing.clear();
    world.expect(200.0, &["120.4 run start", "120.6 show"]);
}

#[test]
fn a_notice_follows_the_address() {
    let mut world = World::new(only(0));
    world.skip(29.0);
    world.event(Event::Door, 30.0);
    world.expect(100.0, &["30 run start"]);

    let mut world = World::new(setup());
    world.skip(29.0);
    world.event(Event::Door, 30.0);
    world.expect(1000.0, &[]);
}

#[test]
fn a_notice_gets_a_new_code() {
    let mut world = World::new(only(0));
    world.skip(29.0);
    world.command(Command::Code { new: false }, 30.0);
    world.event(Event::SignedIn, 40.0);
    world.expect(99.0, &[]);
    world.command(Command::Code { new: true }, 100.0);
    let drawn = |at: u32| {
        [
            format!("{at} light"),
            format!("{at} run start new"),
            format!("{at}.2 show fast"),
            format!("{}.7 dark", at + 9),
        ]
    };
    world.until(199.0);
    assert_eq!(std::mem::take(&mut world.log), drawn(100));
    world.command(Command::Home, 200.0);
    world.until(1000.0);
    assert_eq!(world.log, drawn(200));
}

// Changes from outside

#[test]
fn a_new_setup_is_drawn_at_once() {
    let on_b = || {
        let mut world = World::new(setup());
        world.press('A', 100.0);
        world.skip(104.0);
        world
    };
    let mut world = on_b();
    world.skip(115.0);
    world.change(115.9, setup(), None);
    world.expect(200.0, &["115.9 run b"]);

    let mut world = on_b();
    world.skip(115.0);
    world.number = 1;
    let russian = setup_with(|setup| setup.settings.lang = Some("ru".to_owned()));
    world.change(115.9, russian, None);
    world.expect(200.0, &["115.9 run b", "116.1 show"]);

    let mut world = on_b();
    world.skip(115.0);
    let without_b = setup_with(|setup| {
        setup.settings.screens.remove(1);
    });
    world.change(115.9, without_b, None);
    world.expect(200.0, &["115.9 run a", "116.1 show"]);

    let mut world = on_b();
    world.change(105.0, setup(), None);
    world.expect(200.0, &["110.9 dark", "110.9 run b"]);
}

#[test]
fn a_new_setup_is_drawn_outside_all_hours() {
    let mut world = World::new(at_night());
    world.command(Command::Show("c".to_owned()), 100.0);
    world.skip(999.0);
    world.change(1000.0, at_night(), None);
    world.expect(3000.0, &["1000 run c"]);

    let mut without_c = at_night();
    without_c.settings.screens.remove(2);
    world.change(4000.0, without_c, None);
    world.expect(5000.0, &["4000 run a", "4000.2 show"]);
}

#[test]
fn a_new_setup_ends_every_rest() {
    let mut world = World::new(setup());
    world.failing.insert("a");
    world.skip(500.0);
    world.failing.clear();
    world.change(501.0, setup(), None);
    world.expect(600.0, &["501 run a", "501.2 show"]);

    let mut world = World::new(with_weather("a"));
    world.offline = true;
    world.skip(500.0);
    world.offline = false;
    world.change(501.0, with_weather("a"), None);
    world.expect_runs(600.0, &["501.5 run a"]);

    // The pause after a failure begins anew.
    let mut world = World::new(setup());
    world.skip(500.0);
    world.failing.insert("a");
    world.change(501.0, setup(), None);
    let failed = ["501 run a", "501.2 failed", "561.2 run a", "561.4 failed"];
    world.expect(600.0, &failed);
}

#[test]
fn a_new_setup_keeps_what_still_fits() {
    let in_hours = || {
        let mut world = World::new(with_weather("w"));
        world.gives.insert("w", (json!({ "n": 1 }), json!({})));
        world.press('D', 100.0);
        world.press('B', 200.0);
        world.skip(299.0);
        world.gives.clear();
        world
    };
    let without_labels = || {
        let mut setup = with_weather("w");
        setup.settings.labels = false;
        setup
    };
    let mut world = in_hours();
    world.change(300.0, without_labels(), None);
    world.expect(400.0, &["300 run w:hours"]);
    assert_eq!(world.last_job().state, object(json!({ "n": 1 })));

    let mut world = in_hours();
    let states = json!({ "w": { "n": 5 } });
    world.change(300.0, without_labels(), Some(states));
    world.expect(400.0, &["300 fetch weather", "300.5 run w:hours"]);
    assert_eq!(world.last_job().state, object(json!({ "n": 5 })));

    let mut world = in_hours();
    let mut elsewhere = with_weather("w");
    elsewhere.settings.place = Some(Place {
        name: "Elsewhere".to_owned(),
        latitude: 0.0,
        longitude: 0.0,
        time_zone: "UTC".to_owned(),
    });
    world.change(300.0, elsewhere, None);
    world.expect(400.0, &["300 fetch weather", "300.5 run w:hours"]);

    let sources = |text: &str| {
        setup_with(|setup| {
            setup
                .plugins
                .extend([plugin("a", SOURCE), plugin("b", SOURCE)]);
            setup.settings.screens[1].settings = object(json!({ "text": text }));
        })
    };
    let mut world = World::new(sources("one"));
    world.skip(299.0);
    world.change(300.0, sources("two"), None);
    world.expect(400.0, &["300 fetch b.rates", "300 run a"]);
}

#[test]
fn a_screen_with_another_plugin_is_a_new_one() {
    let other = || {
        let mut setup = setup_with(|setup| {
            setup.plugins.extend([plugin("other", ACTIONS)]);
        });
        setup.settings.screens[3].plugin = "other".to_owned();
        setup
    };
    let in_hours = || {
        let mut world = World::new(setup());
        world.gives.insert("w", (json!({ "n": 1 }), json!({})));
        world.press('D', 100.0);
        world.press('B', 200.0);
        world.skip(299.0);
        world
    };
    let mut world = in_hours();
    world.gives.clear();
    world.change(300.0, other(), None);
    world.press('D', 400.0);
    world.expect_runs(500.0, &["300 run a", "400.2 run w:days"]);
    assert_eq!(world.last_job().state, Map::new());

    // Neither the state of a job for the old one counts, nor an action that waits.
    let mut world = in_hours();
    world.job_time = 2.0;
    world.press('B', 300.0);
    world.press('C', 300.5);
    world.change(301.0, other(), None);
    world.expect(
        303.0,
        &[
            "300 light",
            "300.2 run w:days",
            "301 refused",
            "302.2 run a",
        ],
    );
    world.gives.clear();
    world.press('D', 400.0);
    world.until(410.0);
    assert_eq!(world.last_job().state, Map::new());
}

#[test]
fn a_choice_whose_plugin_is_gone_does_not_return() {
    for minutes in [0, 10] {
        let mut setup = with_weather("w");
        setup.settings.by_hand_minutes = minutes;
        let mut world = World::new(setup.clone());
        world.offline = true;
        world.command(Command::Show("b".to_owned()), 100.0);
        world.skip(199.0);
        world.press('D', 200.0);
        setup.plugins.remove("b");
        world.change(200.4, setup, None);
        let effects = [
            "200 light",
            "200.2 fetch weather",
            "200.4 fetch weather",
            "200.9 dark",
            "200.9 refused",
            "200.9 run a",
            "201.1 show",
        ];
        world.expect(250.0, &effects);
    }
}

#[test]
fn buttons_of_another_panel_are_not_down() {
    let mut world = World::new(setup());
    world.skip(99.0);
    world.button('D', true, 100.0);
    world.change(101.0, setup_with(|setup| setup.panel = panel(2)), None);
    world.button('D', false, 102.0);
    world.expect(150.0, &["100 light", "101 dark", "101 run a"]);
}

#[test]
fn a_job_from_before_a_setup_is_old() {
    // The job of `a` at 09:00 takes two seconds.
    let changed = |setup: Setup, states: Option<Value>| {
        let mut world = World::new(self::setup());
        world.skip(2699.0);
        world.job_time = 2.0;
        world.number = 1;
        world.gives.insert("a", (json!({ "n": 1 }), json!({})));
        world.change(2701.0, setup, states);
        world
    };
    let save = r#"save a {"n":1}"#;
    let mut world = changed(setup(), None);
    let (old, new) = (format!("2702 {save}"), format!("2704 {save}"));
    world.expect(2800.0, &["2700 run a", &old, "2702 run a", "2704 show"]);
    assert_eq!(world.last_job().state, object(json!({ "n": 1 })));

    let mut world = changed(setup(), Some(json!({ "a": { "n": 5 } })));
    world.expect(2800.0, &["2700 run a", "2702 run a", &new, "2704 show"]);
    assert_eq!(world.last_job().state, object(json!({ "n": 5 })));

    let without_a = setup_with(|setup| {
        setup.settings.screens.remove(0);
    });
    let mut world = changed(without_a, None);
    world.expect(2800.0, &["2700 run a", "2702 run b", "2704 show"]);
}

#[test]
fn an_action_whose_data_are_gone_is_refused() {
    let mut world = World::new(with_weather("w"));
    world.press('D', 100.0);
    world.skip(2699.0);
    world.command(Command::Show("w".to_owned()), 2700.0);
    world.skip(2790.0);
    world.job_time = 2.0;
    world.command(Command::Refresh, 2800.0);
    world.command(Command::Action("done".to_owned()), 2800.6);
    world.offline = true;
    world.change(2800.7, with_weather("w"), Some(json!({})));
    world.expect(
        2850.0,
        &[
            "2800 light",
            "2800 fetch weather",
            "2800.5 run w:days",
            "2800.7 fetch weather",
            "2802.5 refused",
            "2802.5 run a",
            "2804.5 show fast",
            "2814 dark",
        ],
    );
}

/// A small generator (SplitMix64), so that a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % limit
    }

    fn some<T: Copy>(&mut self, from: &[T]) -> Vec<T> {
        let mut chosen = from.to_vec();
        chosen.retain(|_| self.below(4) == 0);
        chosen
    }
}

const SCREENS: [&str; 5] = ["a", "b", "c", "w", "cal"];
const FAILING: [&str; 7] = ["a", "b", "c", "w", "cal", "home", "notice"];

fn random_setup(dice: &mut Dice, buttons: usize, wall: Option<Timestamp>) -> Setup {
    let mut setup = with_calendars();
    let shared = format!("uses = [\"weather\", \"calendars\"]{ACTIONS}{PAGES}");
    let own = format!("{ACTIONS}{SOURCE}");
    setup
        .plugins
        .extend([plugin("w", &shared), plugin("calendar", &own)]);
    if dice.below(3) == 0 {
        setup.settings.calendars.clear();
    }
    setup.panel = panel(buttons);
    setup.settings.buttons.clear();
    setup.settings.screens.push(screen("cal", "calendar"));
    for screen in &mut setup.settings.screens {
        let from = dice.below(24) as i8;
        screen.when = hours(from, (from + 8) % 24).filter(|_| dice.below(3) == 0);
        screen.out = dice.below(4) == 0;
        let today = wall.map(|wall| berlin().to_datetime(wall).date());
        screen.rests_on = today.filter(|_| dice.below(4) == 0);
        screen.place = (dice.below(4) == 0).then_some(tokyo());
    }
    if dice.below(3) == 0 {
        let removed = dice.below(5) as usize;
        setup.settings.screens.remove(removed);
    }
    if dice.below(8) == 0 {
        setup.settings.screens.clear();
    }
    setup.settings.by_hand_minutes = [1, 10][dice.below(2) as usize];
    setup
}

/// Whether it was a press.
fn random_event(world: &mut World, dice: &mut Dice, buttons: usize) -> bool {
    let now = world.now.steady.as_secs_f64();
    let place = dice.below(buttons.max(1) as u64) as usize;
    let name = "ABCDE".as_bytes()[place] as char;
    let kind = dice.below(21);
    match kind {
        0..=6 => world.press(name, now),
        7 => {
            world.button(name, true, now);
            world.button(name, false, now + 1.0);
        }
        8 => world.command(Command::Next, now),
        9 => world.command(Command::Refresh, now),
        10 => {
            let id = SCREENS[dice.below(5) as usize].to_owned();
            world.command(Command::Show(id), now);
        }
        11 => world.button(name, dice.below(2) == 0, now),
        12 => {
            let setup = random_setup(dice, buttons, world.now.wall);
            let states = (dice.below(2) == 0).then(|| json!({ "w": { "n": 5 } }));
            world.change(now, setup, states);
        }
        13 => {
            let hours = dice.below(7) as i64 - 3;
            world.jump(hours);
        }
        14 => world.command(Command::Home, now),
        15 => world.command(Command::List, now),
        16 => world.command(Command::Code { new: true }, now),
        17 => world.command(Command::Code { new: false }, now),
        18 => {
            let event = [Event::Door, Event::SignedIn][dice.below(2) as usize].clone();
            world.event(event, now);
        }
        _ => {
            world.empty = dice.some(&SCREENS).into_iter().collect();
            world.failing = dice.some(&FAILING).into_iter().collect();
            world.offline = dice.below(4) == 0;
            let shared = [Feed::Weather(None), Feed::Calendars];
            world.dead = shared
                .iter()
                .filter(|_| dice.below(4) == 0)
                .cloned()
                .collect();
            let slow = shared.into_iter().filter(|_| dice.below(4) == 0);
            world.slow = slow.map(|feed| (feed, 100.0)).collect();
            world.pages = [1, 3][dice.below(2) as usize];
            world.panel_broken = dice.below(8) == 0;
            world.number = dice.below(5);
            world.job_time = [0.2, 2.0][dice.below(2) as usize];
        }
    }
    kind <= 10 || (14..=16).contains(&kind)
}

fn berlin() -> TimeZone {
    TimeZone::get("Europe/Berlin").unwrap()
}

/// After an hour in which nobody touches anything and everything works.
fn check_quiet(world: &mut World) {
    for name in "ABCDE".chars() {
        let now = world.now.steady.as_secs_f64();
        world.button(name, false, now);
    }
    world.empty.clear();
    world.failing.clear();
    world.offline = false;
    world.dead.clear();
    world.slow.clear();
    world.panel_broken = false;
    world.job_time = 0.2;
    world.pass(world.now.steady + seconds(3600.0));
    // Hours change at full hours only, so that nothing is under way at half past.
    let past = |world: &World| world.now.wall.unwrap().as_second().rem_euclid(3600);
    let rest = (1800 - past(world)).rem_euclid(3600);
    world.pass(world.now.steady + seconds(rest as f64));

    assert!(!world.light && !world.working && !world.drawing);
    let local = berlin().to_datetime(world.now.wall.unwrap());
    let mut screens = world.app.setup().settings.screens.iter();
    let on_panel = world.on_panel.as_ref().unwrap();
    if let Some(wanted) = screens.find(|screen| screen.is_due(local)) {
        assert_eq!(on_panel.screen(), Some(&*wanted.id));
    } else if world.app.setup().settings.screens.is_empty() {
        assert_eq!(on_panel, &Page::Notice(Notice::Start));
    } else {
        assert!(on_panel.screen().is_some());
    }
}

/// Whether a press has led to something at last.
fn is_answer(line: &str) -> bool {
    [" run ", " refused", " failed"]
        .iter()
        .any(|end| line.contains(end))
}

#[test]
fn random_days_end_in_order() {
    for buttons in 0..=5 {
        let mut dice = Dice(buttons as u64);
        let mut world = World::at(random_setup(&mut dice, buttons, None), None);
        for count in 1..=10_000 {
            if count == 300 {
                world.now.wall = Some(START.parse().unwrap());
            }
            let pause = [0.1, 0.5, 2.0, 15.0, 100.0, 1000.0][dice.below(6) as usize];
            world.log.clear();
            let pressed = random_event(&mut world, &mut dice, buttons);
            world.pass(world.now.steady + seconds(pause));
            if pressed && pause >= 100.0 {
                let answered = world.log.iter().any(|line| is_answer(line));
                assert!(
                    answered,
                    "{buttons} buttons, event {count}: {:?}",
                    world.log
                );
            }
            if count % 500 == 0 {
                check_quiet(&mut world);
            }
        }
    }
}
