//! The main loop with real jobs, a clock that the test sets, and recorded data.

#[path = "common/server.rs"]
mod server;
#[path = "common/supply.rs"]
mod supply;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use inkberry::display::Display;
use inkberry::fetch::{Fetch, FetchError, FetchRequest, Live, Reach};
use inkberry::job::template::fill;
use inkberry::job::{alone, line};
use inkberry::new::create;
use inkberry::photos::{self, Held, Photos};
use inkberry::plugins::{Plugin, all, open, open_beside};
use inkberry::problems::{Cause, Kind, Problem, Topic, note};
use inkberry::run::{
    Asker, Delivery, Draft, Message, Outside, Report, Subject, Supply, Word, draws, run,
};
use inkberry::themes;
use inkberry::web::auth::{Auth, Denied};
use inkberry_core::Map;
use inkberry_core::app::{Blink, Command, Done, Event, Feed, Now, Obstacle, Page, Setup};
use inkberry_core::change::Refusal;
use inkberry_core::data::{CalendarEvent, Calendars, Fit, Place, Weather};
use inkberry_core::image::{Edge, Frame, Palette};
use inkberry_core::input::Entry;
use inkberry_core::job::{JobReply, JobRequest, Surface};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::{Panel, known};
use inkberry_core::settings::{Calendar, Link, Margins, Role, Screen, Settings, Source, Turn};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};
use serde_json::{Value, json};
use takumi::prelude::{Bitmap, ImageSource, OutputFormat};

use server::{redirect, reply, serve, untouched, url_of};
use supply::live;

const STARTER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/starter");
const FORECAST: &str = include_str!("data/open-meteo.json");
const AIR: &str = include_str!("data/open-meteo-air.json");
/// Five minutes after the first hour of the recorded forecast; 20:05 in Berlin.
const START: &str = "2026-12-29T19:05:00Z";
const LIMIT: Duration = Duration::from_secs(20);
const WHITE: u8 = 1;
const RED: u8 = 3;
const BLUE: u8 = 4;
/// What a phone types, whatever its address.
const PHONE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// What the loop did, in its order.
#[derive(Debug)]
enum Seen {
    Picture {
        frame: Frame,
        turn: Turn,
        fast: bool,
    },
    Drawn {
        screen: String,
        request: Box<JobRequest>,
        reply: JobReply,
    },
    State {
        screen: String,
        state: Map,
    },
    Entered(Result<bool, Refusal>),
    Problem(String),
    Failed(String),
    Light(bool),
    Blink(Blink),
}

/// Keeps the pictures.
struct Album(Sender<Seen>);

impl Display for Album {
    fn show(&mut self, frame: &Frame, turn: Turn, fast: bool) -> Result<(), String> {
        let frame = frame.clone();
        self.0.send(Seen::Picture { frame, turn, fast }).unwrap();
        Ok(())
    }
}

/// Takes some time, and says when it begins and whether it has ended.
struct Slow {
    begins: Sender<()>,
    ended: Arc<AtomicBool>,
}

impl Display for Slow {
    fn show(&mut self, _: &Frame, _: Turn, _: bool) -> Result<(), String> {
        self.begins.send(()).unwrap();
        thread::sleep(Duration::from_millis(300));
        self.ended.store(true, Ordering::SeqCst);
        Ok(())
    }
}

struct Broken;

impl Display for Broken {
    fn show(&mut self, _: &Frame, _: Turn, _: bool) -> Result<(), String> {
        panic!("a display that panics on purpose")
    }
}

/// Fetches with a function.
struct Answer<F>(F);

impl<F: Fn(&FetchRequest) -> Result<Vec<u8>, String> + Send + Sync> Fetch for Answer<F> {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        (self.0)(request).map_err(FetchError::from)
    }
}

type Plugins = BTreeMap<String, Plugin>;

/// As the loop takes them.
fn shared(plugins: &Plugins) -> inkberry::plugins::Plugins {
    let plugins = plugins.iter();
    plugins
        .map(|(id, plugin)| (id.clone(), Arc::new(plugin.clone())))
        .collect()
}
/// What `Report::List` says.
type List = (Option<Option<Duration>>, bool, Vec<(String, String)>);

/// The loop on a thread of its own.
struct World {
    sender: Sender<Message>,
    /// The wall clock at the start, if it was set.
    start: Option<Timestamp>,
    clock: Arc<Mutex<Now>>,
    receiver: Receiver<Seen>,
    /// One for each fetch that has ended.
    fetches: Receiver<()>,
    /// One for each refresh that has ended well.
    refreshes: Receiver<()>,
    lists: Receiver<List>,
    problems: Arc<Mutex<Vec<Problem>>>,
    /// What the last `Report::Calendars` said.
    calendars: Arc<Mutex<(Calendars, BTreeMap<String, Timestamp>)>>,
    /// What the last `Report::Photos` said.
    photos: Arc<Mutex<BTreeMap<String, Vec<String>>>>,
    /// What the last `Report::Due` said.
    due: Arc<Mutex<BTreeMap<String, String>>>,
    /// What the last `Report::Rest` said.
    resting: Arc<Mutex<BTreeSet<String>>>,
    auth: Arc<Mutex<Auth>>,
    address: Arc<Mutex<Option<String>>>,
    /// What has been received but not asked for.
    seen: VecDeque<Seen>,
    thread: Option<JoinHandle<()>>,
}

impl World {
    fn new(setup: Setup, plugins: Plugins, supply: Supply) -> World {
        let start = Some(START.parse().unwrap());
        World::starting(start, setup, plugins, supply, |seen| Box::new(Album(seen)))
    }

    fn starting(
        start: Option<Timestamp>,
        setup: Setup,
        plugins: Plugins,
        supply: Supply,
        display: impl FnOnce(Sender<Seen>) -> Box<dyn Display>,
    ) -> World {
        World::with(start, setup, plugins, supply, |outside, seen| {
            outside.display = display(seen);
        })
    }

    /// `change` gets the outside as most tests have it.
    fn with(
        start: Option<Timestamp>,
        setup: Setup,
        plugins: Plugins,
        supply: Supply,
        change: impl FnOnce(&mut Outside, Sender<Seen>),
    ) -> World {
        let (sender, messages) = channel();
        let (seen, receiver) = channel();
        let (fetched, fetches) = channel();
        let (refreshed, refreshes) = channel();
        let (listed, lists) = channel();
        let problems = Arc::new(Mutex::new(Vec::new()));
        let auth = Arc::new(Mutex::new(Auth::new(Vec::new())));
        let address = Arc::new(Mutex::new(Some("192.0.2.10:8080".to_owned())));
        let clock = Arc::new(Mutex::new(Now {
            steady: Duration::ZERO,
            wall: start,
        }));
        let (read, noted, noted_at) = (clock.clone(), problems.clone(), clock.clone());
        let door = address.clone();
        let calendars = Arc::new(Mutex::new(Default::default()));
        let heard = calendars.clone();
        let photos = Arc::new(Mutex::new(BTreeMap::new()));
        let found = photos.clone();
        let due = Arc::new(Mutex::new(BTreeMap::new()));
        let hangs = due.clone();
        let resting = Arc::new(Mutex::new(BTreeSet::new()));
        let rest = resting.clone();
        let own = seen.clone();
        let mut outside = Outside {
            program: PathBuf::from(env!("CARGO_BIN_EXE_inkberry")),
            display: Box::new(Album(seen.clone())),
            supply,
            clock: Box::new(move || *read.lock().unwrap()),
            report: Box::new(move |report| {
                let _ = seen.send(match report {
                    Report::Drawn {
                        page,
                        request,
                        reply,
                        ..
                    } => Seen::Drawn {
                        screen: page.name().to_owned(),
                        request: Box::new(request.clone()),
                        reply: reply.clone(),
                    },
                    Report::Problem(text) | Report::Empty(text) => Seen::Problem(text),
                    Report::State { screen, state } => Seen::State {
                        screen: screen.to_owned(),
                        state: state.clone(),
                    },
                    Report::Missing(_) => {
                        let _ = fetched.send(());
                        return;
                    }
                    Report::Trouble { topic, cause, kept } => {
                        let now = noted_at.lock().unwrap().wall;
                        note(&mut noted.lock().unwrap(), topic, cause, kept, now);
                        return;
                    }
                    Report::Shown { .. } => {
                        let _ = refreshed.send(());
                        return;
                    }
                    Report::List {
                        by_hand,
                        waits,
                        buttons,
                        ..
                    } => {
                        let _ = listed.send((by_hand, waits, buttons));
                        return;
                    }
                    Report::Calendars { calendars, opened } => {
                        *heard.lock().unwrap() = (calendars, opened.clone());
                        return;
                    }
                    Report::Entered { answer, result } => {
                        answer(result.clone());
                        Seen::Entered(result)
                    }
                    Report::Photos(photos) => {
                        found.lock().unwrap().clone_from(photos);
                        return;
                    }
                    Report::Due(due) => {
                        hangs.lock().unwrap().clone_from(due);
                        return;
                    }
                    Report::Rest(resting) => {
                        rest.lock().unwrap().clone_from(resting);
                        return;
                    }
                    Report::Button { .. }
                    | Report::Showing { .. }
                    | Report::Busy(_)
                    | Report::Told(_) => return,
                    Report::Failed { page, error } => {
                        Seen::Failed(format!("{}: {error}", page.name()))
                    }
                    Report::Light(on) => Seen::Light(on),
                    Report::Blink(blink) => Seen::Blink(blink),
                });
            }),
            auth: auth.clone(),
            name: "inkberry".to_owned(),
            address: Box::new(move || door.lock().unwrap().clone()),
            tells: false,
            told: None,
            data: None,
            colors: Vec::new(),
            check: true,
        };
        change(&mut outside, own);
        let own = sender.clone();
        let states = BTreeMap::new();
        let thread =
            thread::spawn(move || run(setup, shared(&plugins), states, outside, own, messages));
        World {
            sender,
            start,
            clock,
            receiver,
            fetches,
            refreshes,
            lists,
            problems,
            calendars,
            photos,
            due,
            resting,
            auth,
            address,
            seen: VecDeque::new(),
            thread: Some(thread),
        }
    }

    /// Everything up to the first thing like this.
    fn until(&mut self, is_last: impl Fn(&Seen) -> bool) -> Vec<Seen> {
        let mut all = Vec::new();
        loop {
            let seen = self.seen.pop_front().unwrap_or_else(|| {
                let seen = self.receiver.recv_timeout(LIMIT);
                seen.unwrap_or_else(|_| panic!("nothing more after {:?}", names(&all)))
            });
            all.push(seen);
            if is_last(&all[all.len() - 1]) {
                return all;
            }
        }
    }

    fn until_dark(&mut self) -> Vec<Seen> {
        self.until(|seen| matches!(seen, Seen::Light(false)))
    }

    fn until_picture(&mut self) -> Vec<Seen> {
        self.until(|seen| matches!(seen, Seen::Picture { .. }))
    }

    fn until_drawn(&mut self) -> JobRequest {
        let seen = self.until(|seen| matches!(seen, Seen::Drawn { .. }));
        match seen.into_iter().last() {
            Some(Seen::Drawn { request, .. }) => *request,
            _ => unreachable!(),
        }
    }

    /// Waits until the loop has taken everything that was sent.
    fn settle(&mut self) {
        let unknown = Command::Show("nobody".to_owned());
        self.sender
            .send(Message::Event(Event::Command(unknown)))
            .unwrap();
        let seen = self.until(|seen| matches!(seen, Seen::Blink(Blink::Refused)));
        self.seen.extend(seen);
        self.seen.pop_back();
    }

    /// Sends something so many seconds after the start.
    fn at(&mut self, seconds: f64, message: Message) {
        self.settle(); // what it still does belongs to the time before
        let steady = Duration::from_secs_f64(seconds);
        *self.clock.lock().unwrap() = Now {
            steady,
            wall: self.start.map(|start| later(start, seconds)),
        };
        self.sender.send(message).unwrap();
        self.settle();
    }

    fn tick(&mut self, seconds: f64) {
        self.at(seconds, Message::Event(Event::Tick));
    }

    fn command(&mut self, seconds: f64, command: Command) {
        self.at(seconds, Message::Event(Event::Command(command)));
    }

    fn press(&mut self, seconds: f64, place: usize) {
        for down in [true, false] {
            self.at(seconds, Message::Event(Event::Button { place, down }));
        }
    }

    fn setup(&mut self, seconds: f64, setup: &Setup, plugins: &Plugins) {
        let message = Message::Setup {
            setup: Box::new(setup.clone()),
            plugins: shared(plugins),
            states: None,
            answer: None,
        };
        self.at(seconds, message);
    }

    /// The same as a page does it: gives whether the panel draws.
    fn change(&mut self, seconds: f64, setup: &Setup, plugins: &Plugins) -> Option<bool> {
        let (said, hears) = channel();
        let message = Message::Setup {
            setup: Box::new(setup.clone()),
            plugins: shared(plugins),
            states: None,
            answer: Some(draws(move |draws| said.send(draws).unwrap())),
        };
        self.at(seconds, message);
        hears.recv_timeout(LIMIT).unwrap()
    }

    /// Asks for a picture that does not go to the panel.
    fn draft(&self, screen: &str, settings: Option<Settings>) -> Receiver<Result<Vec<u8>, String>> {
        self.draft_of(Subject::Screen(screen.to_owned()), settings)
    }

    fn draft_of(
        &self,
        of: Subject,
        settings: Option<Settings>,
    ) -> Receiver<Result<Vec<u8>, String>> {
        self.draft_with(of, settings, None, None)
    }

    fn draft_with(
        &self,
        of: Subject,
        settings: Option<Settings>,
        photo: Option<&str>,
        entry: Option<Entry>,
    ) -> Receiver<Result<Vec<u8>, String>> {
        let (answer, answers) = channel();
        let draft = Draft {
            settings: settings.map(Box::new),
            of,
            photo: photo.map(str::to_owned),
            entry,
            answer: Box::new(move |result| answer.send(result).unwrap()),
        };
        self.sender.send(Message::Draft(draft)).unwrap();
        answers
    }

    /// The same as a program does it, which hears it when the picture is made.
    fn change_surely(&mut self, seconds: f64, setup: &Setup, plugins: &Plugins) -> Receiver<bool> {
        let (drawn, hears) = word();
        let message = Message::Setup {
            setup: Box::new(setup.clone()),
            plugins: shared(plugins),
            states: None,
            answer: Some(Asker::Program(drawn)),
        };
        self.at(seconds, message);
        hears
    }

    /// Types something on a phone.
    fn enter(&self, screen: &str, entry: Entry) -> Receiver<Result<bool, Refusal>> {
        self.enter_with(screen, entry, None)
    }

    fn enter_with(
        &self,
        screen: &str,
        entry: Entry,
        drawn: Option<Word>,
    ) -> Receiver<Result<bool, Refusal>> {
        let (answer, answers) = channel();
        let message = Message::Entry {
            screen: screen.to_owned(),
            entry,
            drawn,
            answer: Box::new(move |result| drop(answer.send(result))),
        };
        self.sender.send(message).unwrap();
        answers
    }

    /// As a program does it.
    fn ask(&self, command: Command) -> Receiver<Result<Done, Obstacle>> {
        let (answer, answers) = channel();
        let message = Message::Ask {
            command,
            answer: Box::new(move |result| answer.send(result).unwrap()),
        };
        self.sender.send(message).unwrap();
        answers
    }

    /// Gives the name of the photo.
    fn upload(&self, screen: &str, held: Held) -> Receiver<Result<String, photos::Refusal>> {
        self.upload_with(screen, held, None)
    }

    fn upload_with(
        &self,
        screen: &str,
        held: Held,
        drawn: Option<Word>,
    ) -> Receiver<Result<String, photos::Refusal>> {
        let (answer, answers) = channel();
        let message = Message::Upload {
            screen: screen.to_owned(),
            held,
            drawn,
            answer: Box::new(move |result| answer.send(result).unwrap()),
        };
        self.sender.send(message).unwrap();
        answers
    }

    fn remove_photo(&self, screen: &str, name: &str) -> Result<(), String> {
        self.remove_photo_with(screen, name, None)
    }

    fn remove_photo_with(
        &self,
        screen: &str,
        name: &str,
        drawn: Option<Word>,
    ) -> Result<(), String> {
        let (answer, answers) = channel();
        let message = Message::RemovePhoto {
            screen: screen.to_owned(),
            name: name.to_owned(),
            drawn,
            answer: Box::new(move |result| answer.send(result).unwrap()),
        };
        self.sender.send(message).unwrap();
        answers.recv_timeout(LIMIT).unwrap()
    }

    fn photos_of(&self, screen: &str) -> Vec<String> {
        self.photos.lock().unwrap()[screen].clone()
    }

    fn due(&self) -> String {
        self.due.lock().unwrap()["photos"].clone()
    }

    /// Waits until the problems are about these topics.
    fn until_problems(&mut self, topics: &[Topic]) -> Vec<Problem> {
        let start = Instant::now();
        loop {
            let problems = self.problems.lock().unwrap().clone();
            if problems.iter().map(|problem| &problem.topic).eq(topics) {
                self.settle(); // the loop notes a problem before it reads the clock
                return problems;
            }
            assert!(start.elapsed() < LIMIT, "still {problems:?}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn sign_in(&self, code: &str) -> Result<String, Denied> {
        let now = self.clock.lock().unwrap().steady;
        let mut auth = self.auth.lock().unwrap();
        auth.sign_in(code, PHONE, "", None, now, None)
    }

    /// Ends the loop and gives what nobody has asked for.
    fn stop(&mut self) -> Vec<Seen> {
        self.sender.send(Message::Stop).unwrap();
        self.thread.take().unwrap().join().unwrap();
        self.seen
            .drain(..)
            .chain(self.receiver.try_iter())
            .collect()
    }
}

fn wall(seconds: f64) -> Timestamp {
    later(START.parse().unwrap(), seconds)
}

fn later(start: Timestamp, seconds: f64) -> Timestamp {
    start + SignedDuration::from_secs_f64(seconds)
}

/// The screens that were drawn, with their views, and the pictures.
fn names(seen: &[Seen]) -> Vec<String> {
    let name = |seen: &Seen| match seen {
        Seen::Picture { fast, .. } => if *fast { "fast" } else { "normal" }.to_owned(),
        Seen::Drawn {
            screen, request, ..
        } => match &request.view {
            Some(view) => format!("{screen} {view}"),
            None => screen.clone(),
        },
        Seen::State { screen, state } => format!("{screen} {}", json!(state)),
        Seen::Entered(result) => format!("entered {result:?}"),
        Seen::Problem(text) => format!("problem: {text}"),
        Seen::Failed(text) => format!("failed: {text}"),
        Seen::Light(on) => format!("light {on}"),
        Seen::Blink(blink) => format!("{blink:?}"),
    };
    seen.iter().map(name).collect()
}

fn frame(seen: &[Seen]) -> &Frame {
    let frame = seen.iter().rev().find_map(|seen| match seen {
        Seen::Picture { frame, .. } => Some(frame),
        _ => None,
    });
    frame.expect("a picture was shown")
}

/// The colour at the left end of the header, where a card has only its field in every theme.
fn field(frame: &Frame) -> u8 {
    frame.pixels[(10 * frame.width) as usize + 5]
}

/// The same place in the PNG file of a draft, as a place in the palette.
fn field_of(png: Result<Vec<u8>, String>) -> u8 {
    let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&png.unwrap()) else {
        panic!("no picture")
    };
    let picture = Bitmap::from_raw(picture.width(), picture.height(), picture.data().to_vec());
    let picture = picture.unwrap();
    let (pixels, _) = picture.as_raw().as_chunks::<4>();
    let [r, g, b, _] = pixels[(10 * picture.width() + 5) as usize];
    let mut colors = Palette::Spectra6.colors().iter();
    colors.position(|color| *color == [r, g, b]).unwrap() as u8
}

fn answer(answers: &Receiver<Result<Vec<u8>, String>>) -> Result<Vec<u8>, String> {
    answers.recv_timeout(LIMIT).unwrap()
}

/// A page with only a field, whose colour this expression of a template gives.
fn field_plugin(id: &str, more: &str, color: &str) -> (String, Plugin) {
    let page = format!("<body style=\"height: 100vh; background: {{{{ {color} }}}}\"></body>");
    plugin(id, more, &page)
}

/// A panel without a rest, so that only the test's clock decides.
fn panel(buttons: usize) -> Panel {
    let names = ["A", "B", "C", "D"].into_iter().take(buttons);
    Panel {
        width: 800,
        height: 480,
        edge: Edge::default(),
        dot_um: 199,
        most_margin: 15,
        palette: Palette::Spectra6,
        buttons: names.map(str::to_owned).collect(),
        normal: Duration::from_secs(19),
        fast: Some(Duration::from_millis(9500)),
        min_interval: Duration::ZERO,
        light: true,
    }
}

fn setup(settings: Settings, plugins: &Plugins, buttons: usize) -> Setup {
    let manifests = plugins.iter();
    Setup {
        settings,
        plugins: manifests
            .map(|(id, plugin)| (id.clone(), plugin.manifest.clone()))
            .collect(),
        panel: panel(buttons),
    }
}

fn starter() -> (Settings, Plugins) {
    let list = std::fs::read_to_string(Path::new(STARTER).join("list.toml")).unwrap();
    let plugins = ["weather", "card"].map(|id| {
        let plugin = open_beside(Path::new(STARTER), id).unwrap();
        (id.to_owned(), plugin)
    });
    (
        Settings::parse(&list, &themes::names()).unwrap(),
        plugins.into(),
    )
}

fn only_weather() -> (Settings, Plugins) {
    let (mut settings, plugins) = starter();
    settings.screens.truncate(1);
    settings.by_hand_minutes = 0;
    (settings, plugins)
}

/// A plugin without files; `template` is its page.
/// What a program gives the loop, and where it hears of it.
fn word() -> (Word, Receiver<bool>) {
    let (said, hears) = channel();
    (Box::new(move |draws| said.send(draws).unwrap()), hears)
}

fn plugin(id: &str, more: &str, template: &str) -> (String, Plugin) {
    let first = format!("id = \"{id}\"\napi = 0\nname = \"{id}\"\nupdate = \"1h\"\n");
    let plugin = Plugin {
        manifest: Arc::new(Manifest::parse(&(first + more)).unwrap()),
        is_ours: true,
        template: template.to_owned(),
        layouts: Vec::new(),
        script: None,
        summary: None,
        texts: Vec::new(),
        samples: Vec::new(),
        pictures: Vec::new(),
        folder: None,
    };
    (id.to_owned(), plugin)
}

fn screen(id: &str, plugin: &str) -> Screen {
    Screen {
        id: id.to_owned(),
        plugin: plugin.to_owned(),
        ..Screen::default()
    }
}

/// Every screen of these in the look `board`.
fn in_board(mut settings: Settings) -> Settings {
    for screen in &mut settings.screens {
        screen.theme = Some("board".to_owned());
    }
    settings
}

/// One screen for each plugin, in the place of the starter's list.
fn list(plugins: &Plugins, screens: &[&str]) -> Settings {
    let (settings, _) = starter();
    assert!(screens.iter().all(|id| plugins.contains_key(*id)));
    Settings {
        screens: screens.iter().map(|id| screen(id, id)).collect(),
        ..settings
    }
}

fn recorded() -> Supply {
    forecasts(|| Ok(FORECAST.as_bytes().to_vec()))
}

/// `weather` answers for the weather, and the air is always the same.
fn forecasts(weather: impl Fn() -> Result<Vec<u8>, String> + Send + Sync + 'static) -> Supply {
    live(Arc::new(Answer(
        move |request: &FetchRequest| match request.url.contains("air-quality") {
            true => Ok(AIR.as_bytes().to_vec()),
            false => weather(),
        },
    )))
}

fn nothing() -> Supply {
    supply(|| Err("no data in this test".to_owned()))
}

/// Gives the same for every feed.
fn supply(answer: impl Fn() -> Result<Value, String> + Send + Sync + 'static) -> Supply {
    let failed = |error| Cause::new(Kind::NoAnswer, error);
    Arc::new(move |feed, _, _| Delivery::of(feed, answer().map_err(failed)))
}

fn html(request: &JobRequest) -> String {
    let filled = fill(request, &Value::Null).unwrap();
    assert_eq!(filled.problems, [""; 0]);
    filled.html.replace("&#x2f;", "/")
}

fn weather(request: &JobRequest) -> Weather {
    serde_json::from_value(request.data["weather"].clone()).unwrap()
}

#[test]
fn presses_reach_the_panel() {
    let (mut settings, plugins) = starter();
    let yours = Role::Screen("three".to_owned());
    settings.buttons.insert("D".to_owned(), yours);
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    assert_eq!(names(&world.until_picture()), ["weather days", "normal"]);

    world.press(100.0, 0);
    world.tick(101.1);
    let seen = world.until_dark();
    assert_eq!(names(&seen), ["light true", "one", "fast", "light false"]);
    assert_eq!(field(frame(&seen)), RED);
    let Seen::Drawn { request, reply, .. } = &seen[1] else {
        unreachable!()
    };
    assert_eq!(reply.problems, [""; 0]);
    let label = |button: &str, text: &str| (button.to_owned(), text.to_owned());
    let expected = [
        label("A", "Next"),
        label("B", ""),
        label("C", ""),
        label("D", "Card 4"),
    ];
    assert_eq!(request.line, expected);

    for seconds in [200.0, 200.5, 201.0] {
        world.press(seconds, 0);
    }
    world.tick(202.1);
    let seen = names(&world.until_dark());
    assert_eq!(seen, ["light true", "weather days", "fast", "light false"]);

    for (seconds, place, expected) in [
        (300.0, 3, "three"),
        (400.0, 3, "weather days"),
        (500.0, 1, "weather hours"),
    ] {
        world.press(seconds, place);
        let seen = names(&world.until_dark());
        assert_eq!(seen, ["light true", expected, "fast", "light false"]);
    }
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn the_label_of_a_switch_names_the_view_it_leads_to() {
    let (settings, plugins) = only_weather();
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    assert_eq!(world.until_drawn().line[1].1, "Hours");
    world.press(100.0, 1);
    assert_eq!(world.until_drawn().line[1].1, "Air");
}

#[test]
fn a_screen_has_the_look_of_its_theme() {
    let (settings, plugins) = starter();
    let mut screens = settings.screens[1..3].to_vec();
    screens[1].theme = Some("board".to_owned());
    let settings = Settings {
        screens,
        ..settings
    };
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, nothing());
    assert_eq!(world.until_drawn().theme, "calendar");
    world.command(100.0, Command::Next);
    world.tick(101.1);
    assert_eq!(world.until_drawn().theme, "board");
}

#[test]
fn commands_reach_a_panel_without_buttons() {
    let (settings, plugins) = starter();
    let setup = setup(settings, &plugins, 0);
    let mut world = World::new(setup, plugins, recorded());
    assert_eq!(names(&world.until_picture()), ["weather days", "normal"]);

    let mut expect = |seconds, command, expected: &str| {
        world.command(seconds, command);
        world.tick(seconds + 1.1);
        let seen = names(&world.until_dark());
        assert_eq!(seen, ["light true", expected, "fast", "light false"]);
    };
    expect(100.0, Command::Next, "one");
    expect(200.0, Command::Show("weather".to_owned()), "weather days");
    expect(300.0, Command::Action("switch".to_owned()), "weather hours");
    world.command(400.0, Command::Refresh);
    let seen = names(&world.until_dark());
    assert_eq!(seen, ["light true", "weather hours", "light false"]);
}

#[test]
fn the_same_forecast_again_does_not_touch_the_panel() {
    let (settings, plugins) = only_weather();
    let count = AtomicUsize::new(0);
    let supply = forecasts(move || {
        let nth = count.fetch_add(1, Ordering::SeqCst);
        let mut reply: Value = serde_json::from_str(FORECAST).unwrap();
        reply["generationtime_ms"] = json!(0.5 + nth as f64);
        let time = reply["current"]["time"].as_i64().unwrap();
        reply["current"]["time"] = json!(time + 900 * nth as i64);
        Ok(reply.to_string().into_bytes())
    });
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, supply);
    let first = weather(&world.until_drawn());
    world.until_picture();

    // The page is drawn again at the half hour, still with the data that were there.
    world.tick(1800.0);
    world.until_drawn();
    // The third fetch, to have the new data on the page within the hour.
    world.command(1900.0, Command::Refresh);
    let seen = world.until_dark();
    assert_eq!(names(&seen), ["light true", "weather days", "light false"]);
    let Seen::Drawn { request, .. } = &seen[1] else {
        unreachable!()
    };
    let later = weather(request).now.time;
    assert_eq!(later.duration_since(first.now.time).as_secs(), 1800);
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn an_old_fetch_does_not_win() {
    let sample = |place: &str| {
        let plugin = open("weather").unwrap();
        let mut sample: Value = serde_json::from_str(&plugin.samples[0].1).unwrap();
        sample["data"]["weather"]["place"] = json!(place);
        sample["data"]["weather"].take()
    };
    for (place, states) in [
        ("Elsewhere", None),
        ("Berlin", Some(BTreeMap::<String, Map>::new())),
    ] {
        let (settings, plugins) = only_weather();
        let mut setup = setup(settings, &plugins, 4);
        let (ask, questions) = channel::<(String, Sender<Value>)>();
        let supply: Supply = Arc::new(move |feed, setup, _| {
            if *feed == Feed::Air(None) {
                return Delivery::of(feed, Err(Cause::new(Kind::NoAnswer, "no network")));
            }
            assert_eq!(*feed, Feed::Weather(None));
            let (sender, answer) = channel();
            let place = setup.settings.place.as_ref().unwrap();
            ask.send((place.name.clone(), sender)).unwrap();
            let ended = |_| Cause::new(Kind::Plain, "the test has ended");
            Delivery::of(feed, answer.recv().map_err(ended))
        });
        let mut world = World::new(setup.clone(), plugins, supply);
        let (asked, first) = questions.recv_timeout(LIMIT).unwrap();
        assert_eq!(asked, "Berlin");

        setup.settings.place.as_mut().unwrap().name = place.to_owned();
        let (_, plugins) = only_weather();
        let setup = Box::new(setup);
        world.at(
            10.0,
            Message::Setup {
                setup,
                plugins: shared(&plugins),
                states,
                answer: None,
            },
        );
        let (asked, second) = questions.recv_timeout(LIMIT).unwrap();
        assert_eq!(asked, place);

        first.send(sample("old")).unwrap();
        thread::sleep(Duration::from_millis(200)); // it would be on its way to the panel by now
        world.settle();
        second.send(sample("new")).unwrap();
        assert_eq!(weather(&world.until_drawn()).place, "new");
        world.until_picture();
        assert_eq!(names(&world.stop()), [""; 0]);
    }
}

/// The texts that follow `start` up to the end of their element.
fn texts<'a>(html: &'a str, start: &str) -> Vec<&'a str> {
    let parts = html.split(start).skip(1);
    parts
        .map(|part| part.split("</").next().unwrap().trim())
        .collect()
}

#[test]
fn an_old_forecast_is_cut_to_the_present() {
    const HOUR: f64 = 3600.0;
    let berlin = TimeZone::get("Europe/Berlin").unwrap();
    let last_day: Date = "2027-01-04".parse().unwrap(); // the recording has seven
    let page = r#"<i>{{ data.weather.now.time|time }}</i>
{%- for hour in data.weather.hours %}<b>{{ hour.time|time }}</b>{% endfor %}
{%- for day in data.weather.days %}<u>{{ day.date|date("weekday") }}</u>{% endfor %}"#;
    for view in ["days", "hours"] {
        let (settings, mut plugins) = only_weather();
        let weather = plugins.get_mut("weather").unwrap();
        weather.template = page.to_owned();
        weather.layouts.clear();
        let first = AtomicUsize::new(0);
        let supply = forecasts(move || match first.fetch_add(1, Ordering::SeqCst) {
            0 => Ok(FORECAST.as_bytes().to_vec()),
            _ => Err("no network".to_owned()),
        });
        let setup = setup(settings, &plugins, 4);
        let mut world = World::new(setup, plugins, supply);
        world.until_picture();
        if view == "hours" {
            world.command(1.0, Command::Action("switch".to_owned()));
            world.until_dark();
        }

        // 7 hours later is after midnight in Berlin, 3 hours later is before.
        for later in [3, 7, 29, 47, 49] {
            world.tick(later as f64 * HOUR);
            let request = world.until_drawn();
            assert_eq!(request.view.as_deref(), Some(view));
            let (html, now) = (html(&request), wall(later as f64 * HOUR));
            let local = |hour: i64| berlin.to_datetime(now + SignedDuration::from_hours(hour));
            let time = |hour: i64| format!("{:02}:00", local(hour).hour());
            let hours: Vec<_> = (0..48 - later).map(time).collect(); // from now on
            assert_eq!(texts(&html, "<b>"), hours, "{later} hours later");
            if !hours.is_empty() {
                assert_eq!(texts(&html, "<i>"), hours[..1]);
            }

            let today = local(0).date();
            let days = (0..7).map(|days| today + days.days());
            let days = days.filter(|day| *day <= last_day);
            let days: Vec<_> = days.map(|day| day.strftime("%a").to_string()).collect();
            assert_eq!(texts(&html, "<u>"), days);
        }
    }
}

#[test]
fn forbidden_sites_end_in_the_log() {
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let elsewhere = url_of(&other);
    let site = serve(move |_, _| redirect(&elsewhere));
    let source = format!(
        "[[sources]]\nname = \"quotes\"\nurl = \"{}\"\nformat = \"json\"\nevery = \"1h\"",
        site.url
    );
    let plugins = Plugins::from([
        plugin("rates", &source, "{{ data.quotes }}"),
        plugin("next", "", "next"),
    ]);
    let setup = setup(list(&plugins, &["rates", "next"]), &plugins, 4);
    let supply = live(Arc::new(Live::new(Reach::ThisComputerToo, LIMIT)));
    let mut world = World::new(setup, plugins, supply);

    let seen = names(&world.until_picture());
    let [problem, drawn, picture] = &seen[..] else {
        panic!("{seen:?}")
    };
    for part in ["problem: rates", "quotes", "127.0.0.1", "allowed sites"] {
        assert!(problem.contains(part), "{problem}");
    }
    assert_eq!((drawn.as_str(), picture.as_str()), ("next", "normal"));
    assert_eq!(site.connections.load(Ordering::SeqCst), 1);
    assert!(untouched(&other));
}

#[test]
fn sources_reach_the_template() {
    let site = serve(|path, _| match path {
        "/json/S%C3%A3o" => reply("200 OK\r\nContent-Type: application/json", r#"{"n":[7]}"#),
        "/text" => reply("200 OK\r\nContent-Type: text/plain", "plain words"),
        _ => reply("404 Not Found", ""),
    });
    let manifest = format!(
        r#"
uses = ["place"]
settings = [{{ key = "city", type = "text", default = "" }}]
[[sources]]
name = "numbers"
url = "{0}/json/{{{{city}}}}"
format = "json"
every = "1h"
[[sources]]
name = "words"
url = "{0}/text"
format = "text"
every = "1h"
"#,
        site.url
    );
    let template =
        "{{ data.numbers.n[0] }}, {{ data.words }}, {{ data.place.name }}, {{ data|length }}";
    let plugins = Plugins::from([plugin("page", &manifest, template)]);
    let mut settings = list(&plugins, &["page"]);
    let city = ("city".to_owned(), json!("São"));
    settings.screens[0].settings.extend([city]);
    let setup = setup(settings, &plugins, 4);
    let supply = live(Arc::new(Live::new(Reach::ThisComputerToo, LIMIT)));
    let mut world = World::new(setup, plugins, supply);
    assert_eq!(html(&world.until_drawn()), "7, plain words, Berlin, 3");
}

/// Weather is weather somewhere, so it counts as asking.
#[test]
fn the_place_is_for_those_who_ask() {
    let named = |id, more| {
        let (id, mut plugin) = plugin(id, more, "{{ panel.place.name }}.");
        plugin.summary = Some("{{ panel.place.name }}.".to_owned());
        (id, plugin)
    };
    let plugins = Plugins::from([
        named("nosy", ""),
        named("place", "uses = [\"place\"]\n"),
        named("weather", "uses = [\"weather\"]\n"),
    ]);
    let mut settings = list(&plugins, &["nosy", "place", "weather"]);
    let own = Place {
        name: "Hamburg".to_owned(),
        ..settings.place.clone().unwrap()
    };
    settings.screens.push(Screen {
        id: "nosy-2".to_owned(),
        place: Some(own.clone()),
        ..screen("nosy", "nosy")
    });
    settings.screens.push(Screen {
        id: "place-2".to_owned(),
        place: Some(own),
        ..screen("place", "place")
    });
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    world.until_picture();
    for (seconds, screen, expected) in [
        (100.0, "place", "Berlin."),
        (200.0, "nosy", "."),
        (300.0, "weather", "Berlin."),
        (400.0, "nosy-2", "."),
        (500.0, "place-2", "Hamburg."),
    ] {
        world.command(seconds, Command::Show(screen.to_owned()));
        assert_eq!(html(&world.until_drawn()), expected, "{screen}");
    }
    world.command(600.0, Command::Home);
    let mut home = world.until_drawn();
    assert_eq!(home.plugin.id, "home");
    home.plugin.template = "{% for tile in tiles %}{{ tile.fact }} {% endfor %}".to_owned();
    let facts = fill(&home, &Value::Null).unwrap().html;
    assert_eq!(facts.trim(), ". Berlin. Berlin. . Hamburg.");
}

/// 1 MB of small values takes many times as much in memory.
#[test]
fn a_source_with_too_many_values_is_too_large() {
    let site = serve(|path, _| {
        let (value, count) = path[1..].split_once('/').unwrap();
        let value = match value {
            "number" => ",0",
            _ => ",{\"a\":0}",
        };
        let body = format!("[\"[,{{\\\"[,\"{}]", value.repeat(count.parse().unwrap()));
        reply("200 OK\r\nContent-Type: application/json", &body)
    });
    let source = |id, path: &str| {
        let url = &site.url;
        let source = format!(
            "[[sources]]\nname = \"rates\"\nurl = \"{url}/{path}\"\nformat = \"json\"\nevery = \"1h\"\n"
        );
        plugin(id, &source, "{{ data.rates|length }}")
    };
    // The list and the text are values too, and an object is as large as ten.
    for more in ["number/29999", "object/2728"] {
        let plugins = Plugins::from([source("most", "number/29998"), source("more", more)]);
        let setup = setup(list(&plugins, &["most", "more"]), &plugins, 4);
        let supply = live(Arc::new(Live::new(Reach::ThisComputerToo, LIMIT)));
        let mut world = World::new(setup, plugins, supply);
        assert_eq!(html(&world.until_drawn()), "29999");
        let feed = Feed::Source {
            screen: "more".to_owned(),
            name: "rates".to_owned(),
        };
        let problems = world.until_problems(&[Topic::Data(feed)]);
        let cause = Cause::new(Kind::Unreadable, "too large: more than 30000 values");
        assert_eq!(problems[0].cause, cause);
    }
}

#[test]
fn two_pictures_are_never_made_at_once() {
    let plugins = Plugins::from([plugin("first", "", "first"), plugin("second", "", "second")]);
    let setup = setup(list(&plugins, &["first", "second"]), &plugins, 4);
    let mut world = World::new(setup, plugins, nothing());
    world.until_picture();
    world.refreshes.recv_timeout(LIMIT).unwrap();
    let other = alone();
    world.command(100.0, Command::Show("second".to_owned()));
    thread::sleep(Duration::from_millis(400));
    world.settle(); // the loop goes on
    assert_eq!(names(world.seen.make_contiguous()), ["light true"]);
    drop(other);
    assert_eq!(names(&world.until_picture())[1..], ["second", "fast"]);
}

/// One screen has too much for the memory, or takes too long.
#[test]
fn home_comes_without_what_spoils_it() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let program = folder.join("slow-summary");
    let script = format!(
        "#!/bin/sh\nrequest='{}'\ncat > \"$request\"\n\
        if grep -q 'takes too long' \"$request\"; then exec sleep 30; fi\n\
        exec '{}' \"$@\" < \"$request\"\n",
        folder.join("slow-request").display(),
        env!("CARGO_BIN_EXE_inkberry")
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let source = "[[sources]]\nname = \"words\"\nurl = \"https://example.com\"\n\
        format = \"text\"\nevery = \"1h\"\n";
    // Forty times what a source can have is more than one picture may.
    for (summary, count, size, expected) in [
        (
            "{{ data.words|length }}",
            40,
            1 << 20,
            "needed too much memory",
        ),
        ("takes too long", 1, 1, "took longer than 5 s"),
    ] {
        let ids: Vec<_> = (0..count).map(|number| format!("page{number}")).collect();
        let plugins = ids.iter().map(|id| {
            let (id, mut page) = plugin(id, source, "page");
            page.summary = Some(summary.to_owned());
            (id, page)
        });
        let plugins: Plugins = plugins.collect();
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        let setup = setup(list(&plugins, &ids), &plugins, 4);
        let supply = supply(move || Ok("a".repeat(size).into()));
        let start = Some(START.parse().unwrap());
        let its = program.clone();
        let mut world = World::with(start, setup, plugins, supply, |outside, _| {
            outside.program = its;
        });
        for _ in 0..count {
            world.fetches.recv_timeout(LIMIT).unwrap();
        }
        world.settle();
        world.command(100.0, Command::Home);
        let seen =
            world.until(|seen| matches!(seen, Seen::Drawn { screen, .. } if screen == "home"));
        let problem = format!("problem: home: only the titles are there: {expected}");
        assert!(names(&seen).contains(&problem), "{:?}", names(&seen));
        world.until_picture();
    }
}

#[cfg(feature = "scripts")]
#[test]
fn a_scripts_action_changes_its_state() {
    let manifest = r#"
script = "main.js"
[[action]]
id = "count"
label = "Count"
repeat = false
[[action]]
id = "fail"
label = "Fail"
repeat = false
"#;
    let script = r#"
export function run(event, { state }) {
    if (event.id === "fail") throw new Error("on purpose");
    const n = (state.n ?? 0) + (event.id === "count" ? 1 : 0);
    return { state: { n }, view: { n } };
}"#;
    let (id, mut counter) = plugin("counter", manifest, "<h1>{{ result.n }}</h1>");
    counter.script = Some(script.to_owned());
    let plugins = Plugins::from([(id, counter)]);
    let setup = setup(list(&plugins, &["counter"]), &plugins, 4);
    let mut world = World::new(setup, plugins, nothing());
    world.until_picture();
    world.refreshes.recv_timeout(LIMIT).unwrap(); // before that it has nothing to press a button for

    let count = |world: &mut World, seconds, state| {
        world.press(seconds, 1);
        let seen = world.until_dark();
        let expected = ["light true", "counter", state, "fast", "light false"];
        assert_eq!(names(&seen), expected);
        frame(&seen).clone()
    };
    let one = count(&mut world, 100.0, r#"counter {"n":1}"#);
    let two = count(&mut world, 200.0, r#"counter {"n":2}"#);
    assert!(one != two);

    world.press(300.0, 2);
    let seen = names(&world.until(|seen| matches!(seen, Seen::Blink(Blink::Failed))));
    assert_eq!(seen[0], "light true");
    assert!(
        seen[1].starts_with("failed: counter: ") && seen[1].contains("on purpose"),
        "{seen:?}"
    );
    assert_eq!(seen[2..], ["light false", "Failed"]);

    // Drawn again from the state that was kept: the same picture, so the panel is left alone.
    world.command(400.0, Command::Refresh);
    let seen = world.until_dark();
    assert_eq!(names(&seen), ["light true", "counter", "light false"]);
    let Seen::Drawn { reply, .. } = &seen[1] else {
        unreachable!()
    };
    assert_eq!(reply.state["n"], json!(2));
}

#[test]
fn a_panic_in_a_thread_is_a_failure() {
    let (settings, plugins) = starter();
    let mut setup = setup(settings, &plugins, 4);
    setup.panel.min_interval = Duration::from_secs(180); // or it would try again at once
    let supply: Supply = Arc::new(|_, _, _| panic!("a supply that panics on purpose"));
    let start = Some(START.parse().unwrap());
    let mut world = World::starting(start, setup, plugins, supply, |_| Box::new(Broken));

    let is_failed = |seen: &Seen| matches!(seen, Seen::Blink(Blink::Failed));
    let mut seen = names(&world.until(is_failed));
    seen.retain(|name| !name.starts_with("problem: air: ")); // sooner or later
    assert!(seen[0].starts_with("problem: weather: "), "{seen:?}");
    assert_eq!(seen[1], "one");
    assert!(seen[2].starts_with("problem: panel: "), "{seen:?}");

    world.command(10.0, Command::Show("two".to_owned()));
    let seen = names(&world.until(is_failed));
    assert_eq!(seen[..2], ["light true", "two"]);
}

#[test]
fn nothing_to_show_is_a_line_in_the_log() {
    let (settings, plugins) = starter();
    let mut settings = Settings {
        screens: settings.screens[1..3].to_vec(),
        ..settings
    };
    settings.screens[0].settings["text"] = json!(" ");
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, nothing());
    let seen = names(&world.until_picture());
    let expected = ["problem: card `one`: nothing to show", "two", "normal"];
    assert_eq!(seen, expected);
    let one = BTreeSet::from(["one".to_owned()]);
    assert_eq!(*world.resting.lock().unwrap(), one, "and the pages know it");
}

#[test]
fn old_data_are_marked_with_their_time() {
    let source = r#"
[[sources]]
name = "words"
url = "https://example.com"
format = "text"
every = "30m"
"#;
    let plugins = Plugins::from([plugin("page", source, "{{ data.words }}")]);
    let setup = setup(list(&plugins, &["page"]), &plugins, 4);
    let online = Arc::new(AtomicBool::new(true));
    let is_online = online.clone();
    let supply = supply(move || {
        let words = is_online.load(Ordering::SeqCst).then(|| "words".into());
        words.ok_or("no network".to_owned())
    });
    let start = Some("2026-12-29T07:15:00Z".parse().unwrap());
    let album = |seen| Box::new(Album(seen)) as Box<dyn Display>;
    let mut world = World::starting(start, setup, plugins, supply, album);
    let tick_at = |world: &mut World, hour: f64| {
        world.tick((hour - 8.25) * 3600.0);
        world.fetches.recv_timeout(LIMIT).unwrap();
    };
    let is_drawn = |seen: &Seen| matches!(seen, Seen::Drawn { .. });

    let mut seen = world.until_picture();
    world.fetches.recv_timeout(LIMIT).unwrap();
    online.store(false, Ordering::SeqCst);
    for hour in [9.0, 10.0, 11.0, 23.0, 24.0, 25.0] {
        tick_at(&mut world, hour);
        seen.extend(world.until(is_drawn));
    }
    online.store(true, Ordering::SeqCst);
    tick_at(&mut world, 25.5);
    tick_at(&mut world, 26.0);
    seen.extend(world.until(is_drawn));
    seen.extend(world.stop());

    let pages = seen.iter().filter_map(|seen| match seen {
        Seen::Drawn { request, .. } => {
            let line = line::fill(request).unwrap();
            let is_marked = line.contains("Data: 29 Dec 08:15");
            assert_eq!(line.contains("Data:"), is_marked, "{line}");
            Some(if is_marked { "marked" } else { "fresh" })
        }
        Seen::Picture { .. } => Some("picture"),
        _ => None,
    });
    let pages: Vec<_> = pages.collect();
    let expected = [
        "fresh", "picture", "fresh", "marked", "picture", "marked", "marked", "marked", "marked",
        "fresh", "picture",
    ];
    assert_eq!(pages, expected);
}

#[test]
fn nothing_happens_before_the_clock_is_set() {
    let (settings, plugins) = starter();
    let setup = setup(settings, &plugins, 4);
    let album = |seen| Box::new(Album(seen)) as Box<dyn Display>;
    let mut world = World::starting(None, setup, plugins, recorded(), album);
    world.press(1.0, 0);
    let is_refused = |seen: &Seen| matches!(seen, Seen::Blink(Blink::Refused));
    let seen = names(&world.until(is_refused));
    assert_eq!(seen, ["light true", "light false", "Refused"]);
    assert!(world.fetches.try_recv().is_err());

    world.clock.lock().unwrap().wall = Some(wall(0.0));
    assert_eq!(names(&world.until_picture()), ["weather days", "normal"]);
}

#[test]
fn a_stop_waits_for_the_panel() {
    for panics in [false, true] {
        let (_, plugins) = starter();
        let setup = setup(list(&plugins, &["card"]), &plugins, 4);
        let (begins, begun) = channel();
        let ended = Arc::new(AtomicBool::new(false));
        let outside = Outside {
            program: PathBuf::from(env!("CARGO_BIN_EXE_inkberry")),
            display: Box::new(Slow {
                begins,
                ended: ended.clone(),
            }),
            supply: nothing(),
            clock: Box::new(|| Now {
                steady: Duration::ZERO,
                wall: Some(wall(0.0)),
            }),
            report: Box::new(move |report| {
                if panics && matches!(report, Report::Light(true)) {
                    panic!("a report that panics on purpose");
                }
            }),
            auth: Arc::new(Mutex::new(Auth::new(Vec::new()))),
            name: "inkberry".to_owned(),
            address: Box::new(|| None),
            tells: false,
            told: None,
            data: None,
            colors: Vec::new(),
            check: false,
        };
        let (sender, messages) = channel();
        let own = sender.clone();
        let states = BTreeMap::new();
        let main =
            thread::spawn(move || run(setup, shared(&plugins), states, outside, own, messages));
        begun.recv_timeout(LIMIT).unwrap();
        let last = match panics {
            true => Message::Event(Event::Command(Command::Refresh)),
            false => Message::Stop,
        };
        sender.send(last).unwrap();
        assert_eq!(main.join().is_err(), panics);
        assert!(ended.load(Ordering::SeqCst), "panics: {panics}");
    }
}

#[test]
fn a_stop_does_not_wait_for_an_idle_panel() {
    let (settings, plugins) = starter();
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    world.until_picture();
    let start = Instant::now();
    world.stop();
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn home_gets_what_its_screens_know() {
    let (mut settings, plugins) = starter();
    settings.screens.truncate(2);
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    world.until_picture();

    world.command(10.0, Command::Home);
    let first = world.until_drawn();
    assert_eq!((&*first.plugin.id, &*first.theme), ("home", "calendar"));
    let [weather, card] = &first.parts[..] else {
        panic!("{:?}", first.parts)
    };
    assert_eq!(
        (&*weather.title, weather.button.as_deref(), weather.presses),
        ("Weather", Some("B"), 1)
    );
    assert!(weather.summary.is_some() && weather.data["weather"].is_object());
    assert_eq!((&*card.title, card.presses), ("Card", 2));
    assert_eq!(card.settings["text"], json!("One"));
    let line: Vec<_> = first.line.iter().map(|(_, text)| &**text).collect();
    assert_eq!(line, ["Next", "Weather", "Card", ""]);
    let code = |request: &JobRequest| request.data["door"]["code"].as_str().unwrap().to_owned();
    assert_eq!(first.data["door"]["address"], json!("192.0.2.10:8080"));

    world.command(20.0, Command::Home);
    let second = world.until_drawn();
    assert_ne!(code(&second), code(&first));

    *world.address.lock().unwrap() = Some("192.0.2.11:8080".to_owned());
    world.tick(30.0);
    let moved = world.until_drawn();
    assert_eq!(moved.data["door"]["address"], json!("192.0.2.11:8080"));
    assert_eq!(code(&moved), code(&second));
    world.tick(40.0);

    assert_eq!(world.sign_in(&code(&first)), Err(Denied::Wrong));
    assert!(world.sign_in(&code(&second)).is_ok());
}

/// Nobody can ask for it without buttons.
#[test]
fn a_new_address_is_told_once() {
    let (_, mut plugins) = starter();
    let card = plugins.get_mut("card").unwrap();
    Arc::make_mut(&mut card.manifest).update_minutes = 24 * 60; // it draws nothing meanwhile
    let setup = setup(list(&plugins, &["card"]), &plugins, 0);
    let start = Some(START.parse().unwrap());
    let mut world = World::with(start, setup, plugins, nothing(), |outside, _| {
        outside.tells = true;
    });
    let move_to = |world: &mut World, last: Option<u32>, seconds| {
        *world.address.lock().unwrap() = last.map(|last| format!("192.0.2.{last}:8080"));
        world.tick(seconds);
    };
    // Gives the page and the address on it.
    let shown = |world: &mut World| {
        let request = world.until_drawn();
        world.until_picture();
        world.refreshes.recv_timeout(LIMIT).unwrap();
        let door = request.data.get("door");
        let address = door.and_then(|door| door["address"].as_str());
        let address = address.unwrap_or_default().replace(":8080", "");
        (request.plugin.id, address)
    };
    let home = |last: u32| ("home".to_owned(), format!("192.0.2.{last}"));
    let card = ("card".to_owned(), String::new());
    assert_eq!(shown(&mut world), home(10));

    // Once it was there, no job starts for it, neither now nor when it comes back: the next picture
    // is another one.
    for seconds in [10.0, 20.0, 30.0] {
        world.tick(seconds);
    }
    world.tick(61.0);
    assert_eq!(shown(&mut world), card);
    move_to(&mut world, None, 300.0);
    move_to(&mut world, Some(10), 400.0);
    world.tick(5000.0);
    let nothing = world.receiver.recv_timeout(Duration::from_millis(500));
    assert!(world.seen.is_empty() && nothing.is_err());

    // One that comes while Home stands there is drawn into it.
    move_to(&mut world, Some(11), 5010.0);
    assert_eq!(shown(&mut world), home(11));
    move_to(&mut world, Some(12), 5020.0);
    assert_eq!(shown(&mut world), home(12));
    world.tick(5080.0);
    assert_eq!(shown(&mut world), card);

    // Within the hour nothing comes, and then only the newest.
    move_to(&mut world, Some(13), 6000.0);
    move_to(&mut world, Some(14), 8000.0);
    world.tick(8611.0);
    assert_eq!(shown(&mut world), home(14));
}

/// The job for the code finds it before the next look at the address does.
#[test]
fn an_address_that_is_being_shown_is_not_new() {
    let (_, plugins) = starter();
    let setup = setup(list(&plugins, &["card"]), &plugins, 0);
    let start = Some(START.parse().unwrap());
    let (go, wait) = channel();
    let mut world = World::with(start, setup, plugins, nothing(), |outside, seen| {
        outside.display = Box::new(Gate(Album(seen), wait));
        outside.tells = true;
        outside.told = Some("192.0.2.10:8080".to_owned());
    });
    assert_eq!(world.until_drawn().plugin.id, "card");
    go.send(()).unwrap();
    world.refreshes.recv_timeout(LIMIT).unwrap();

    *world.address.lock().unwrap() = Some("192.0.2.11:8080".to_owned());
    world.command(10.0, Command::Home);
    assert_eq!(
        world.until_drawn().data["door"]["address"],
        "192.0.2.11:8080"
    );
    world.until_picture();
    world.tick(20.0);
    go.send(()).unwrap();
    world.refreshes.recv_timeout(LIMIT).unwrap();
    world.tick(30.0);
    let nothing = world.receiver.recv_timeout(Duration::from_millis(500));
    assert!(names(world.seen.make_contiguous()) == ["light false"] && nothing.is_err());
}

/// The time of a page, and what is there of its weather.
const TIMES: &str = "{{ data.weather.place }} {{ now|date('iso') }} {{ now|time }} \
    {{ data.weather.now.temperature }} {{ data.weather.days[0].date }} {{ data.weather.hours[0].time|time }}";

#[test]
fn a_page_has_units_of_its_own() {
    const WARM: &str = "{{ data.weather.now.temperature|degrees }}";
    let (id, mut page) = plugin("page", "uses = [\"weather\"]\n", WARM);
    page.summary = Some(format!("{WARM}\n"));
    let plugins = Plugins::from([(id, page)]);
    let mut setup = setup(list(&plugins, &["page"]), &plugins, 4);
    setup.settings.screens.push(Screen {
        imperial: Some(true),
        ..screen("other", "page")
    });
    let supply = live(Arc::new(Answer(|_: &FetchRequest| {
        Ok(FORECAST.to_owned().into_bytes())
    })));
    let mut world = World::new(setup, plugins, supply);
    assert_eq!(html(&world.until_drawn()), "7°");
    world.command(1.0, Command::Show("other".to_owned()));
    assert_eq!(html(&world.until_drawn()), "45°");
    world.command(2.0, Command::Home);
    let page = html(&world.until_drawn());
    assert!(page.contains("7°") && page.contains("45°"), "{page}");
}

#[test]
fn two_places_do_not_mix() {
    let (id, mut page) = plugin("page", "uses = [\"weather\"]\n", TIMES);
    page.summary = Some(format!("{TIMES}\n"));
    let plugins = Plugins::from([(id, page)]);
    let mut setup = setup(list(&plugins, &["page"]), &plugins, 4);
    let mut there = screen("there", "page");
    let tokyo = Place {
        name: "Tokyo".to_owned(),
        latitude: 35.69,
        longitude: 139.69,
        time_zone: "Asia/Tokyo".to_owned(),
    };
    there.place = Some(tokyo.clone());
    setup.settings.screens.push(there);
    let supply = live(Arc::new(Answer(|request: &FetchRequest| {
        let warm = "\"temperature_2m\":21.5";
        Ok(match request.url.contains("35.69") {
            true => FORECAST.replace("\"temperature_2m\":7.3", warm),
            false => FORECAST.to_owned(),
        }
        .into_bytes())
    })));
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    // 20:05 in Berlin, and 04:05 of the next day in Tokyo.
    let here = "Berlin 2026-12-29 20:05 7.3 2026-12-29 20:00";
    let far = "Tokyo 2026-12-30 04:05 21.5 2026-12-30 04:00";
    assert_eq!(html(&world.until_drawn()), here);
    let tile = answer(&world.draft("there", None)).unwrap();
    world.command(1.0, Command::Show("there".to_owned()));
    assert_eq!(html(&world.until_drawn()), far);
    let same = answer(&world.draft("there", None)).unwrap();
    assert!(tile == same, "the tile is another picture");

    world.command(2.0, Command::Home);
    let home = world.until_drawn();
    let zones = home.parts.iter().map(|part| part.time_zone.as_deref());
    assert_eq!(zones.collect::<Vec<_>>(), [None, Some("Asia/Tokyo")]);
    let page = html(&home);
    assert!(page.contains(here) && page.contains(far), "{page}");

    // The panel moves to Tokyo, and the other one leaves the list.
    world.command(3.0, Command::List);
    assert_eq!(html(&world.until_drawn()), here);
    setup.settings.place = Some(tokyo);
    setup.settings.screens.pop();
    world.setup(4.0, &setup, &plugins);
    assert_eq!(html(&world.until_drawn()), far);
}

#[test]
fn a_page_changes_at_the_full_hour_of_its_place() {
    let page = "uses = [\"place\"]\n";
    let plugins = Plugins::from([plugin("page", page, "{{ now|date('iso') }} {{ now|time }}")]);
    let mut setup = setup(list(&plugins, &["page"]), &plugins, 4);
    setup.settings.screens[0].place = Some(Place {
        name: "Kolkata".to_owned(),
        latitude: 22.56,
        longitude: 88.36,
        time_zone: "Asia/Kolkata".to_owned(),
    });
    let mut world = World::new(setup, plugins, nothing());
    // 20:05 in Berlin.
    assert_eq!(html(&world.until_drawn()), "2026-12-30 00:35");
    let first = answer(&world.draft("page", None)).unwrap();
    world.tick(1499.0);
    assert_eq!(answer(&world.draft("page", None)).unwrap(), first);
    world.tick(1500.0);
    assert_eq!(html(&world.until_drawn()), "2026-12-30 01:00");
    let second = answer(&world.draft("page", None)).unwrap();
    assert_ne!(second, first);
    world.tick(3301.0); // the full hour in Berlin
    let seen = world.stop();
    let drawn = seen
        .iter()
        .filter(|seen| matches!(seen, Seen::Drawn { .. }));
    assert_eq!(drawn.count(), 0);
}

#[test]
fn a_rest_ends_at_the_panels_midnight() {
    let plugins = Plugins::from([
        plugin("first", "uses = [\"place\"]\n", "first"),
        plugin("second", "", "second"),
    ]);
    let mut setup = setup(list(&plugins, &["first", "second"]), &plugins, 4);
    setup.settings.screens[0].rests_on = Some(TimeZone::UTC.to_datetime(wall(0.0)).date());
    // There the next day has begun long ago.
    setup.settings.screens[0].place = Some(Place {
        name: "Tokyo".to_owned(),
        latitude: 35.69,
        longitude: 139.69,
        time_zone: "Asia/Tokyo".to_owned(),
    });
    let midnight = 3.0 * 3600.0 + 55.0 * 60.0;
    let mut world = World::new(setup.clone(), plugins.clone(), nothing());
    assert_eq!(names(&world.until_picture())[0], "second");
    world.command(100.0, Command::Show("first".to_owned()));
    let by_hand = names(&world.until_picture());
    assert!(by_hand.contains(&"first".to_owned()), "{by_hand:?}");
    world.command(200.0, Command::List);
    world.until_drawn();
    world.tick(midnight - 1.0);
    assert_eq!(world.until_drawn().plugin.id, "second"); // another hour
    world.settle();
    world.tick(midnight);
    assert_eq!(world.until_drawn().plugin.id, "first");
    world.stop();

    // Started again, before midnight and after it.
    for (start, expected) in [(midnight - 1.0, "second"), (midnight, "first")] {
        let start = Some(wall(start));
        let (setup, plugins) = (setup.clone(), plugins.clone());
        let mut world = World::starting(start, setup, plugins, nothing(), |seen| {
            Box::new(Album(seen))
        });
        assert_eq!(world.until_drawn().plugin.id, expected);
    }
}

#[test]
fn a_notices_code_ends_with_it() {
    for is_used_in_time in [true, false] {
        let (settings, plugins) = starter();
        let empty = Settings {
            screens: Vec::new(),
            lang: None,
            ..settings
        };
        let mut world = World::new(setup(empty, &plugins, 4), plugins.clone(), nothing());
        let request = world.until_drawn();
        assert_eq!(request.data["notice"], json!("setup"));
        assert_eq!(request.locale.lang, "en");
        let code = request.data["door"]["code"].as_str().unwrap();
        world.refreshes.recv_timeout(LIMIT).unwrap();
        world.tick(3600.0);
        if is_used_in_time {
            assert!(world.sign_in(code).is_ok());
            continue;
        }
        let list = setup(list(&plugins, &["card"]), &plugins, 4);
        world.setup(3610.0, &list, &plugins);
        world.refreshes.recv_timeout(LIMIT).unwrap();
        world.settle();
        assert_eq!(world.sign_in(code), Err(Denied::Over));
    }
}

#[test]
fn a_notice_names_the_broken_screen() {
    let setting = "[[settings]]\nkey = \"large\"\ntype = \"bool\"\ndefault = false\n";
    let plugins = Plugins::from([
        plugin("empty", setting, " "),
        plugin("bad", "", "{{ nothing() }}"),
    ]);
    let mut setup = setup(list(&plugins, &["empty", "bad"]), &plugins, 4);
    // Its problem is not why nothing can be shown.
    setup.settings.screens[0].settings = Map::from_iter([("large".to_owned(), json!("no"))]);
    let mut world = World::new(setup, plugins, nothing());
    for seconds in [0.0, 61.0, 122.0] {
        world.tick(seconds);
        world.until(|seen| matches!(seen, Seen::Failed(_)));
        world.settle(); // the loop reports a failure before it reads the clock
    }
    let request = world.until_drawn();
    assert_eq!(request.data["notice"], json!("broken"));
    assert_eq!(request.data["screen"], json!("bad"));
}

#[cfg(feature = "scripts")]
#[test]
fn a_draft_never_reaches_the_panel() {
    let script = "export function run(event, { state }) {
        const n = (state.n ?? 0) + 1;
        return { state: { n }, view: { n } };
    }";
    let more = "script = \"main.js\"\nlooks = [\"calendar\", \"board\"]\n";
    let color = "'#f00' if result.n == 1 and theme == 'board' else '#00f'";
    let (id, mut counter) = field_plugin("counter", more, color);
    counter.script = Some(script.to_owned());
    let (_, starter) = starter();
    let card = ("card".to_owned(), starter["card"].clone());
    let plugins = Plugins::from([card, (id, counter)]);
    let setup = setup(list(&plugins, &["card", "counter"]), &plugins, 4);
    let mut world = World::new(setup.clone(), plugins, nothing());
    world.until_picture();

    let board = in_board(setup.settings);
    for _ in 0..2 {
        let draft = world.draft("counter", Some(board.clone()));
        assert_eq!(field_of(answer(&draft)), RED);
    }
    assert_eq!(field_of(answer(&world.draft("counter", None))), BLUE);
    assert!(answer(&world.draft("nobody", None)).is_err());
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn a_draft_fetches_what_is_missing() {
    let more = "uses = [\"weather\"]\nlooks = [\"calendar\", \"board\"]\n";
    let color = "'#f00' if data.weather.place == 'Elsewhere' else '#00f'";
    let plugins = Plugins::from([field_plugin("page", more, color)]);
    let setup = setup(list(&plugins, &["page"]), &plugins, 4);
    let count = Arc::new(AtomicUsize::new(0));
    let counted = count.clone();
    let supply = live(Arc::new(Answer(move |_: &FetchRequest| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(FORECAST.as_bytes().to_vec())
    })));
    let mut world = World::new(setup.clone(), plugins, supply);
    world.until_picture();
    let settings = in_board(setup.settings.clone());
    assert_eq!(field_of(answer(&world.draft("page", Some(settings)))), BLUE);
    assert_eq!(count.load(Ordering::SeqCst), 1);

    let mut settings = setup.settings.clone();
    settings.place.as_mut().unwrap().name = "Elsewhere".to_owned();
    assert_eq!(field_of(answer(&world.draft("page", Some(settings)))), RED);
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert_eq!(field_of(answer(&world.draft("page", None))), BLUE);
    assert_eq!(count.load(Ordering::SeqCst), 2);
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

/// Inkberry in a wrapper, and how often it has been started, for one test.
fn counting(test: &str) -> (PathBuf, impl Fn() -> usize + use<>) {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let program = folder.join(format!("counts-{test}"));
    let jobs = folder.join(format!("counted-{test}"));
    let _ = fs::remove_file(&jobs); // an error means that there was none
    let script = format!(
        "#!/bin/sh\necho job >> '{}'\nexec '{}' \"$@\"\n",
        jobs.display(),
        env!("CARGO_BIN_EXE_inkberry")
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    (program, move || {
        fs::read_to_string(&jobs).unwrap().lines().count()
    })
}

#[test]
fn a_sample_is_a_draft() {
    let color = "'#f00' if settings.text == 'Sample' and theme == 'board' else '#00f'";
    let more = "looks = [\"board\", \"colour\"]\n\
        [[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"\"\n";
    let (id, mut with) = field_plugin("with", more, color);
    let sample = |text: &str| {
        json!({ "now": START, "time_zone": "Asia/Tokyo", "data": {}, "settings": { "text": text } })
            .to_string()
    };
    with.samples = vec![
        ("a".to_owned(), sample("Sample")),
        ("b".to_owned(), sample("Other")),
    ];
    let plugins = Plugins::from([
        plugin("card", "", "card"),
        (id, with),
        plugin("without", "", "x"),
    ]);
    let mut setup = setup(list(&plugins, &["card"]), &plugins, 4);
    setup.settings.lang = Some("ru".to_owned());
    let (program, counted) = counting("samples");
    let start = Some(START.parse().unwrap());
    let mut world = World::with(start, setup, plugins, nothing(), |outside, _| {
        outside.program = program;
    });
    world.until_picture();
    let ask = |world: &World, id: &str| {
        let draft = world.draft_of(Subject::Sample(id.to_owned()), None);
        answer(&draft)
    };
    for _ in 0..2 {
        assert_eq!(field_of(ask(&world, "with")), RED);
    }
    assert_eq!(counted(), 2, "the panel's and one more");
    assert!(ask(&world, "without").is_err());
    assert!(ask(&world, "nobody").is_err());
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

/// Nothing is connected yet: a choice or a look is shown with the sample that fits it best, with the
/// words, units and settings of the user, and with or without a clock.
#[test]
fn a_draft_without_calendars_or_a_place_is_a_sample() {
    let color = "'#f00' if data.is_there == t('lang') ~ settings.show ~ settings.text ~ theme \
        ~ 7|degrees ~ now|time and settings.calendar == ['Work'] else '#00f'";
    let more = "looks = [\"colour\", \"board\"]\nuses = [\"weather\", \"calendars\"]\n\
        [[settings]]\nkey = \"show\"\ntype = \"choice\"\noptions = [\"list\", \"month\"]\n\
        default = \"list\"\n\
        [[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"\"\n\
        [[settings]]\nkey = \"calendar\"\ntype = \"calendar\"\ndefault = []\n";
    let (id, mut page) = field_plugin("page", more, color);
    let texts = [("en", "en"), ("ru", "ru")];
    page.texts = texts
        .map(|(lang, text)| (lang.to_owned(), format!("{{\"lang\": \"{text}\"}}")))
        .into();
    // 04:05 in Tokyo.
    let sample = |show: &str| {
        json!({
            "now": START, "time_zone": "Asia/Tokyo", "data": { "is_there": show },
            "settings": { "show": show, "text": "Not mine", "calendar": ["Work"] },
            "words": { "ru": {
                "list": "rulistMineboard45°04:05", "month": "rumonthMineboard45°04:05"
            } }
        })
        .to_string()
    };
    page.samples = ["list", "month"]
        .map(|show| (show.to_owned(), sample(show)))
        .into();
    let plugins = Plugins::from([(id, page), plugin("card", "", "card")]);
    let mut setup = setup(list(&plugins, &["card", "page"]), &plugins, 4);
    let home = setup.settings.place.take();
    assert!(home.is_some());
    for clock in [Some(START.parse().unwrap()), None] {
        let world = World::with(clock, setup.clone(), plugins.clone(), nothing(), |_, _| {});
        for show in ["list", "month"] {
            let mut settings = in_board(setup.settings.clone());
            settings.lang = Some("ru".to_owned());
            let page = settings
                .screens
                .iter_mut()
                .find(|its| its.id == "page")
                .unwrap();
            page.settings =
                serde_json::from_value(json!({ "show": show, "text": "Mine" })).unwrap();
            page.imperial = Some(true);
            let draft = world.draft("page", Some(settings.clone()));
            assert_eq!(field_of(answer(&draft)), RED, "{show}");
            // Also when it could be drawn from its own data, but they do not come.
            settings.place = home.clone();
            let of = Subject::Look("page".to_owned());
            assert_eq!(field_of(answer(&world.draft_of(of, Some(settings)))), RED);
        }
        drop(world);
    }
}

/// Of a plugin by somebody else only the panel's language stays in the memory, and no sample.
#[test]
fn a_draft_reads_from_the_card_what_the_panel_does_not_need() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("run-light");
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    create(&folder.join("card")).unwrap();
    let color = "{{ '#f00' if t('name') == 'Karte' else '#00f' }}";
    let page = format!("<body style=\"height: 100vh; background: {color}\"></body>");
    fs::write(folder.join("card/template.html"), page).unwrap();
    fs::write(folder.join("card/locales/de.json"), "{\"name\": \"Karte\"}").unwrap();
    let (mut plugins, _) = all(&folder, "en");
    let card = Arc::unwrap_or_clone(plugins.remove("card").unwrap());
    let plugins = Plugins::from([("card".to_owned(), card)]);
    let setup = setup(list(&plugins, &["card"]), &plugins, 4);
    let world = World::new(setup.clone(), plugins, nothing());
    let mut german = setup.settings;
    german.lang = Some("de".to_owned());
    for of in [Subject::Screen, Subject::Look, Subject::Sample] {
        let ask = |settings| field_of(answer(&world.draft_of(of("card".to_owned()), settings)));
        assert_eq!(ask(None), BLUE);
        assert_eq!(ask(Some(german.clone())), RED);
    }
}

/// Whoever adds it has not typed the address of the device yet.
#[test]
fn a_draft_whose_address_lacks_a_setting_is_a_sample() {
    let more = "[[settings]]\nkey = \"host\"\ntype = \"text\"\ndefault = \"\"\n\
        [[sources]]\nname = \"color\"\nurl = \"http://{{host}}/now\"\n\
        format = \"text\"\nevery = \"30m\"\n";
    let (id, mut page) = field_plugin("page", more, "data.color");
    let sample = json!({ "now": START, "time_zone": "Europe/Berlin", "data": { "color": "#f00" } });
    page.samples = vec![("day".to_owned(), sample.to_string())];
    let plugins = Plugins::from([plugin("card", "", "card"), (id, page)]);
    let setup = setup(list(&plugins, &["card", "page"]), &plugins, 4);
    let world = World::new(setup.clone(), plugins, supply(|| Ok("#00f".into())));
    for (host, color) in [("", RED), ("no host", RED), ("192.168.1.20", BLUE)] {
        let mut settings = setup.settings.clone();
        settings.screens[1].settings = Map::from_iter([("host".to_owned(), json!(host))]);
        let draft = world.draft("page", Some(settings));
        assert_eq!(field_of(answer(&draft)), color, "{host}");
    }
}

#[test]
fn pictures_are_kept() {
    let setting = "[[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"\"\n";
    let looks = "looks = [\"calendar\", \"board\", \"colour\"]\n";
    let plugins = Plugins::from([
        plugin("first", "", "first"),
        plugin(
            "page",
            &format!("{looks}{setting}"),
            "{{ settings.text }} x",
        ),
    ]);
    let setup = setup(list(&plugins, &["first", "page"]), &plugins, 4);
    let (program, counted) = counting("pictures");
    let start = Some(START.parse().unwrap());
    let mut world = World::with(start, setup.clone(), plugins, nothing(), |outside, _| {
        outside.program = program;
    });
    world.until_picture();
    let mut before = counted();
    // Asks for the page in this look and with this text, and expects so many jobs.
    let mut ask = |look: &str, text: usize, jobs: usize| {
        let mut settings = setup.settings.clone();
        settings.screens[1].theme = Some(look.to_owned());
        settings.screens[1].settings =
            Map::from_iter([("text".to_owned(), json!(text.to_string()))]);
        answer(&world.draft("page", Some(settings))).unwrap();
        let now = counted();
        assert_eq!(now - before, jobs, "{look} {text}");
        before = now;
    };
    for jobs in [1, 0] {
        for look in ["calendar", "board", "colour"] {
            ask(look, 0, jobs);
        }
    }
    // With that of the panel they are 24 now, and one more takes the place of the panel's.
    (1..=20).for_each(|text| ask("board", text, 1));
    ask("calendar", 0, 0);
    ask("board", 21, 1);
    ask("calendar", 0, 0);
    ask("board", 22, 1);
    ask("calendar", 0, 1);
}

#[test]
fn tiles_are_kept() {
    let (program, counted) = counting("jobs");

    let looks = "looks = [\"calendar\", \"board\"]\n";
    let source = "[[sources]]\nname = \"color\"\nurl = \"https://example.com\"\n\
        format = \"text\"\nevery = \"30m\"\n";
    let plugins = Plugins::from([
        plugin("first", looks, "first"),
        field_plugin("page", &format!("{looks}{source}"), "data.color"),
    ]);
    let mut setup = setup(list(&plugins, &["first", "page"]), &plugins, 4);
    let color = Arc::new(Mutex::new("#f00"));
    let given = color.clone();
    let supply = supply(move || Ok(json!(*given.lock().unwrap())));
    let start = Some(START.parse().unwrap());
    let mut world = World::with(
        start,
        setup.clone(),
        plugins.clone(),
        supply,
        |outside, _| {
            outside.program = program;
        },
    );
    world.until_drawn();
    world.fetches.recv_timeout(LIMIT).unwrap();
    assert_eq!(counted(), 1);

    let drafts = [(); 3].map(|()| world.draft("page", None));
    for draft in &drafts {
        assert_eq!(field_of(answer(draft)), RED);
    }
    assert_eq!(counted(), 2);

    *color.lock().unwrap() = "#00f";
    world.tick(1801.0);
    world.fetches.recv_timeout(LIMIT).unwrap();
    for _ in 0..2 {
        assert_eq!(field_of(answer(&world.draft("page", None))), BLUE);
    }
    assert_eq!(counted(), 3);

    world.tick(3600.0); // the next step of both; the page on the panel is drawn again, too
    world.until_drawn();
    answer(&world.draft("page", None)).unwrap();
    assert_eq!(counted(), 5);

    setup.settings = in_board(setup.settings);
    world.setup(3601.0, &setup, &plugins);
    world.until_drawn();
    answer(&world.draft("page", None)).unwrap();
    assert_eq!(counted(), 7);
}

#[test]
fn a_change_says_whether_it_draws() {
    let looks = "looks = [\"calendar\", \"board\"]\n";
    let plugins = Plugins::from([
        plugin("first", looks, "first"),
        plugin("second", looks, "second"),
        plugin(
            "weather",
            &format!("{looks}uses = [\"weather\"]\n"),
            "third",
        ),
    ]);
    let mut setup = setup(list(&plugins, &["first", "second"]), &plugins, 4);
    let mut world = World::new(setup.clone(), plugins.clone(), recorded());
    world.refreshes.recv_timeout(LIMIT).unwrap();
    let mut seconds = 0.0;
    let mut expect = |world: &mut World, setup: &Setup, draws: Option<bool>, what: &str| {
        seconds += 10.0;
        assert_eq!(world.change(seconds, setup, &plugins), draws, "{what}");
        if draws == Some(true) {
            world.until_picture();
            world.refreshes.recv_timeout(LIMIT).unwrap();
        }
    };
    let board = || Some("board".to_owned());
    setup.settings.screens[1].theme = board();
    expect(&mut world, &setup, Some(false), "another look elsewhere");
    setup.settings.light = false;
    expect(&mut world, &setup, Some(false), "the light");
    setup.settings.screens[0].theme = board();
    expect(&mut world, &setup, Some(true), "another look");
    let today = Some(TimeZone::UTC.to_datetime(wall(0.0)).date());
    setup.settings.screens[1].rests_on = today;
    expect(&mut world, &setup, Some(false), "another one rests");
    setup.settings.screens[0].out = true;
    expect(&mut world, &setup, Some(false), "nobody else is left");
    setup.settings.screens[1].rests_on = None;
    expect(&mut world, &setup, Some(true), "somebody else is there");
    setup.settings.screens[0].out = false;
    expect(&mut world, &setup, Some(true), "it is back");
    setup.settings.screens[0].rests_on = today;
    expect(&mut world, &setup, Some(true), "it rests");
    setup.settings.screens[0].rests_on = None;
    expect(&mut world, &setup, Some(true), "it rests no longer");
    setup.settings.screens[0].theme = None; // the page is the same in every look
    setup.settings.rotation = Turn::Half;
    expect(&mut world, &setup, Some(true), "the same upside down");
    setup.settings.screens.remove(0);
    expect(&mut world, &setup, Some(true), "it has left the list");
    setup.settings.screens[0] = screen("weather", "weather");
    expect(&mut world, &setup, None, "its data must come first");
    world.until_picture();
    world.refreshes.recv_timeout(LIMIT).unwrap();
    setup.settings.place.as_mut().unwrap().latitude = 10.0;
    expect(&mut world, &setup, None, "weather of another place");

    let mut setup = self::setup(list(&plugins, &["first"]), &plugins, 4);
    let mut home = World::new(setup.clone(), plugins.clone(), nothing());
    home.refreshes.recv_timeout(LIMIT).unwrap();
    home.command(10.0, Command::Home);
    home.refreshes.recv_timeout(LIMIT).unwrap();
    setup.settings.by_hand_minutes = 30;
    assert_eq!(home.change(20.0, &setup, &plugins), Some(false), "Home");

    let mut unset = World::starting(None, setup.clone(), plugins.clone(), nothing(), |seen| {
        Box::new(Album(seen))
    });
    assert_eq!(unset.change(1.0, &setup, &plugins), None, "no clock");

    let (said, hears) = channel();
    let start = Instant::now();
    let _held = draws(move |draws| said.send(draws).unwrap());
    assert_eq!(hears.recv_timeout(LIMIT).unwrap(), None, "a stopped loop");
    let took = start.elapsed();
    assert!(took >= Duration::from_secs(2) && took < Duration::from_secs(4));
}

/// Another picture can be made for a change and be the same as before. A page need not wait for that,
/// but a program would announce what never comes.
#[test]
fn a_program_hears_whether_the_panel_draws() {
    let tasks = "looks = [\"calendar\", \"board\"]\n\
                 [[input]]\nkey = \"tasks\"\ntype = \"list\"\nlabel = \"Tasks\"\n";
    let plugins = Plugins::from([
        plugin(
            "first",
            tasks,
            "first {% if state.tasks is defined and state.tasks|length > 2 %}three{% endif %}",
        ),
        plugin("weather", "uses = [\"weather\"]\n", "weather"),
    ]);
    let mut setup = setup(list(&plugins, &["first"]), &plugins, 4);
    let (ask, questions) = channel();
    let supply: Supply = Arc::new(move |feed, _, _| {
        let (sender, answer) = channel();
        ask.send(sender).unwrap();
        let ended = |_| Cause::new(Kind::Plain, "the test has ended");
        Delivery::of(feed, answer.recv().map_err(ended))
    });
    let start = Some(START.parse().unwrap());
    let (go, wait) = channel();
    let mut world = World::starting(start, setup.clone(), plugins.clone(), supply, |seen| {
        Box::new(Gate(Album(seen), wait))
    });
    world.until_picture();
    let hears = |drawn: &Receiver<bool>| drawn.recv_timeout(LIMIT);

    // While the panel draws, it is not known yet.
    setup.settings.lang = Some("de".to_owned());
    let drawn = world.change_surely(1.0, &setup, &plugins);
    world.settle();
    drawn.try_recv().unwrap_err();
    go.send(()).unwrap();
    assert_eq!(hears(&drawn), Ok(false), "the page is the same");
    setup.settings.screens[0].theme = Some("board".to_owned());
    setup.settings.rotation = Turn::Half;
    let drawn = world.change_surely(2.0, &setup, &plugins);
    assert_eq!(hears(&drawn), Ok(true));
    world.until_picture();
    go.send(()).unwrap();
    world.refreshes.recv_timeout(LIMIT).unwrap();

    // The page shows only whether there are three.
    for (text, draws) in [("one", false), ("two", false), ("three", true)] {
        let entry = Entry::List {
            lines: Vec::new(),
            new: vec![text.to_owned()],
            button: None,
        };
        let (word, drawn) = word();
        let entered = world.enter_with("first", entry, Some(word));
        assert_eq!(entered.recv_timeout(LIMIT).unwrap(), Ok(true));
        assert_eq!(hears(&drawn), Ok(draws), "{text}");
    }
    world.until_picture();
    go.send(()).unwrap();
    world.refreshes.recv_timeout(LIMIT).unwrap();

    // It has the time to wait for data.
    setup.settings.screens[0] = screen("weather", "weather");
    let drawn = world.change_surely(3.0, &setup, &plugins);
    let asked = questions.recv_timeout(LIMIT).unwrap();
    world.settle();
    drawn.try_recv().unwrap_err();
    let now = wall(0.0);
    let forecast = forecasts(|| Ok(FORECAST.as_bytes().to_vec()));
    let forecast = forecast(&Feed::Weather(None), &setup, Some(now)).value;
    asked.send(forecast.unwrap()).unwrap();
    while let Ok(asked) = questions.recv_timeout(Duration::from_millis(200)) {
        drop(asked); // the air
    }
    assert_eq!(hears(&drawn), Ok(true));
    world.until_picture();
    go.send(()).unwrap();
}

/// A source that no longer answers would otherwise hold up every command.
#[test]
fn a_program_does_not_wait_for_the_data_of_another_screen() {
    let plugins = Plugins::from([
        plugin("first", "", "first"),
        plugin("weather", "uses = [\"weather\"]\n", "weather"),
    ]);
    let mut setup = setup(list(&plugins, &["first", "weather"]), &plugins, 4);
    let (ask, questions) = channel();
    let supply: Supply = Arc::new(move |feed, _, _| {
        let (sender, answer) = channel::<Value>();
        ask.send(sender).unwrap();
        let ended = |_| Cause::new(Kind::Plain, "it does not answer");
        Delivery::of(feed, answer.recv().map_err(ended))
    });
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    world.until_drawn();
    while let Ok(asked) = questions.recv_timeout(Duration::from_millis(200)) {
        drop(asked); // it has failed
    }
    world.settle();
    setup.settings.light = false;
    let drawn = world.change_surely(10.0, &setup, &plugins);
    let asked = questions.recv_timeout(LIMIT).unwrap();
    assert_eq!(drawn.recv_timeout(LIMIT), Ok(false), "it is asked again");
    drop(asked);
}

#[test]
fn a_change_while_the_panel_draws_is_answered_after_it() {
    let (_, plugins) = starter();
    let mut setup = setup(list(&plugins, &["card"]), &plugins, 4);
    let (go, wait) = channel();
    let start = Some(START.parse().unwrap());
    let mut world = World::starting(start, setup.clone(), plugins.clone(), nothing(), |seen| {
        Box::new(Gate(Album(seen), wait))
    });
    world.until_picture();
    let (said, hears) = channel();
    setup.settings.light = false;
    let message = Message::Setup {
        setup: Box::new(setup),
        plugins: shared(&plugins),
        states: None,
        answer: Some(draws(move |draws| said.send(draws).unwrap())),
    };
    world.at(1.0, message);
    assert!(hears.try_recv().is_err());
    go.send(()).unwrap();
    assert_eq!(hears.recv_timeout(LIMIT).unwrap(), Some(false));
}

/// Waits for a word before a refresh ends.
struct Gate(Album, Receiver<()>);

impl Display for Gate {
    fn show(&mut self, frame: &Frame, turn: Turn, fast: bool) -> Result<(), String> {
        self.0.show(frame, turn, fast)?;
        self.1.recv().map_err(|error| error.to_string())
    }
}

#[test]
fn a_press_that_waits_is_reported() {
    let (settings, plugins) = starter();
    let start = Some(START.parse().unwrap());
    let setup = setup(settings, &plugins, 4);
    let (go, wait) = channel();
    let mut world = World::starting(start, setup, plugins, recorded(), |seen| {
        Box::new(Gate(Album(seen), wait))
    });
    world.until_picture();
    world.command(1.0, Command::Show("one".to_owned()));
    let waits = |world: &World| world.lists.recv_timeout(LIMIT).unwrap().1;
    assert!(!waits(&world), "the first picture is chosen");
    assert!(waits(&world));
    go.send(()).unwrap();
    assert!(!waits(&world), "it is carried out");
    go.send(()).unwrap();
}

#[test]
fn a_picture_keeps_its_turn() {
    let (_, plugins) = starter();
    let wide = setup(list(&plugins, &["card"]), &plugins, 4);
    let mut tall = wide.clone();
    tall.settings.rotation = Turn::Right;
    (tall.panel.width, tall.panel.height) = (480, 800);
    let start = Some(START.parse().unwrap());
    let (go, wait) = channel();
    let mut world = World::starting(start, wide.clone(), plugins.clone(), nothing(), |seen| {
        Box::new(Gate(Album(seen), wait))
    });
    let expect = |world: &mut World, expected: Turn| {
        let seen = world.until_picture();
        let Some(Seen::Picture { frame, turn, .. }) = seen.last() else {
            unreachable!()
        };
        assert_eq!(*turn, expected);
        assert_eq!(turn.size(frame.width, frame.height), (800, 480));
        go.send(()).unwrap();
    };
    // While the first job runs.
    world.setup(0.0, &tall, &plugins);
    expect(&mut world, Turn::Right);
    // While the panel draws that picture, and while the job after it runs.
    world.refreshes.recv_timeout(LIMIT).unwrap();
    world.setup(1.0, &wide, &plugins);
    let seen = world.until_picture();
    world.setup(2.0, &tall, &plugins);
    world.seen.extend(seen);
    expect(&mut world, Turn::None);
    expect(&mut world, Turn::Right);
}

#[test]
fn a_mat_covers_only_white() {
    let plugins = Plugins::from([field_plugin("blue", "", "'#00f'")]);
    let behind = |rotation: Turn, left, right| {
        let mut setup = setup(list(&plugins, &["blue"]), &plugins, 4);
        setup.settings.rotation = rotation;
        setup.settings.labels = false;
        setup.settings.margins = Margins {
            top: 3,
            right,
            bottom: 5,
            left,
        };
        let panel = &mut setup.panel;
        (panel.width, panel.height) = rotation.size(panel.width, panel.height);
        setup.panel = setup.panel.with_margins(&setup.settings.margins);
        setup
    };
    // Everything is blue but the edge: nothing is cut, and nothing is from another mat.
    let expect = |world: &mut World, left: u32, right: u32| {
        let seen = world.until_picture();
        let frame = frame(&seen);
        assert_eq!((frame.width, frame.height), (800, 480));
        for (at, pixel) in (0..).zip(&frame.pixels) {
            let (x, y) = (at % 800, at / 800);
            let is_page = (left..800 - right).contains(&x) && (16..480 - 26).contains(&y);
            assert_eq!(*pixel, if is_page { BLUE } else { 1 }, "{x} {y}");
        }
    };
    let start = behind(Turn::None, 10, 12);
    let mut world = World::new(start.clone(), plugins.clone(), nothing());
    let request = world.until_drawn();
    let Surface { width, height, .. } = request.surface;
    assert_eq!((width, height), (800 - 51 - 61, 480 - 16 - 26));
    expect(&mut world, 51, 61);
    // The page is the same, and only its place is another.
    let moved = behind(Turn::None, 12, 10);
    assert_eq!(world.change(1.0, &moved, &plugins), Some(true));
    expect(&mut world, 61, 51);
    // Another mat while the picture for this one is drawn.
    world.press(2.0, 0);
    world.setup(2.0, &start, &plugins);
    expect(&mut world, 51, 61);

    // A preview has no edge, and the size that the page has after saving.
    let turned = behind(Turn::Right, 15, 0);
    let png = answer(&world.draft("blue", Some(turned.settings.clone()))).unwrap();
    let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&png) else {
        panic!("no picture")
    };
    let size = (picture.width(), picture.height());
    assert_eq!(size, (480 - 76, 800 - 16 - 26));
    assert_eq!(size, (turned.panel.width, turned.panel.height));
}

#[test]
fn troubles_come_and_go() {
    let source = "[[settings]]\nkey = \"wrong\"\ntype = \"bool\"\ndefault = false\n\
        [[sources]]\nname = \"words\"\nurl = \"https://example.com\"\n\
        format = \"text\"\nevery = \"1h\"\n";
    let page = "{% if settings.wrong %}{{ nothing() }}{% endif %}{{ data.words }}";
    let plugins = Plugins::from([plugin("page", source, page)]);
    let mut setup = setup(list(&plugins, &["page"]), &plugins, 4);
    setup.panel.min_interval = Duration::from_secs(180);
    let (online, works) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (is_online, does_work) = (online.clone(), works.clone());
    let supply = supply(move || match is_online.load(Ordering::SeqCst) {
        true => Ok("words".into()),
        false => Err("no network".to_owned()),
    });
    let start = Some(START.parse().unwrap());
    let mut world = World::starting(start, setup.clone(), plugins.clone(), supply, |seen| {
        struct Moody(Album, Arc<AtomicBool>);
        impl Display for Moody {
            fn show(&mut self, frame: &Frame, turn: Turn, fast: bool) -> Result<(), String> {
                self.0.show(frame, turn, fast)?;
                let works = self.1.load(Ordering::SeqCst);
                works.then_some(()).ok_or("not ready".to_owned())
            }
        }
        Box::new(Moody(Album(seen), does_work))
    });
    let feed = Topic::Data(Feed::Source {
        screen: "page".to_owned(),
        name: "words".to_owned(),
    });
    let screen = Topic::Screen("page".to_owned());
    let of = |problems: Vec<Problem>, at: usize, text: &str, since: f64| {
        let problem = &problems[at];
        assert!(problem.cause.text.contains(text), "{problem:?}");
        assert_eq!(problem.since, Some(wall(since)));
    };

    // The notice about missing data meets a panel that does not work.
    let problems = world.until_problems(&[feed.clone(), Topic::Panel]);
    of(problems.clone(), 0, "no network", 0.0);
    of(problems, 1, "not ready", 0.0);
    works.store(true, Ordering::SeqCst);
    world.tick(200.0);
    let problems = world.until_problems(std::slice::from_ref(&feed));
    of(problems, 0, "no network", 0.0);
    online.store(true, Ordering::SeqCst);
    world.tick(400.0);
    world.until_problems(&[]);
    for _ in 0..2 {
        world.refreshes.recv_timeout(LIMIT).unwrap(); // the panel rests 180 s after the second
    }
    world.settle();

    setup.settings.screens[0].settings = Map::from_iter([("wrong".to_owned(), json!(true))]);
    world.setup(500.0, &setup, &plugins);
    let problems = world.until_problems(std::slice::from_ref(&screen));
    of(problems, 0, "template.html", 500.0);
    world.tick(581.0);
    world.until(|seen| matches!(seen, Seen::Failed(_)));
    world.until(|seen| matches!(seen, Seen::Failed(_)));
    let problems = world.until_problems(std::slice::from_ref(&screen));
    of(problems, 0, "template.html", 500.0);
    setup.settings.screens[0].settings = Map::new();
    world.setup(600.0, &setup, &plugins);
    world.until_problems(&[]);

    // One that leaves the list takes its troubles with it.
    setup.settings.screens[0].settings = Map::from_iter([("wrong".to_owned(), json!(true))]);
    world.setup(700.0, &setup, &plugins);
    world.until_problems(&[screen]);
    setup.settings.screens.clear();
    world.setup(800.0, &setup, &plugins);
    world.until_problems(&[]);
}

#[test]
fn data_that_are_kept_have_their_time() {
    let (settings, plugins) = only_weather();
    let setup = setup(settings, &plugins, 4);
    let online = Arc::new(AtomicBool::new(true));
    let (is_online, forecast) = (online.clone(), recorded());
    let supply: Supply = Arc::new(move |feed, setup, now| {
        let nothing = || Err(Cause::new(Kind::NoAnswer, "no network"));
        match is_online.load(Ordering::SeqCst) {
            true => forecast(feed, setup, now),
            false => Delivery::of(feed, nothing()),
        }
    });
    let mut world = World::new(setup, plugins, supply);
    world.until_picture();
    online.store(false, Ordering::SeqCst);
    world.tick(1801.0);
    let problems = world.until_problems(&[Topic::Data(Feed::Weather(None))]);
    let its = &problems[0];
    assert_eq!((its.kept, its.since), (Some(wall(0.0)), Some(wall(1801.0))));
}

#[test]
fn a_value_that_does_not_fit_is_a_problem() {
    let (mut settings, plugins) = starter();
    settings.screens = vec![screen("card", "card")];
    settings.screens[0].settings = Map::from_iter([("color".to_owned(), json!("pink"))]);
    let mut setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup.clone(), plugins.clone(), nothing());
    world.until_picture(); // it is drawn all the same
    let problems = world.until_problems(&[Topic::Screen("card".to_owned())]);
    assert_eq!(problems[0].cause.kind, Kind::Setting);
    assert!(problems[0].cause.text.contains("`color`"));

    // What the person cannot change is no problem.
    setup.settings.screens[0].settings = Map::from_iter([("old".to_owned(), json!(1))]);
    world.setup(10.0, &setup, &plugins);
    world.until_problems(&[]);

    // It is over with a value that fits, also if the panel shows something else.
    setup.settings.screens.push(screen("other", "card"));
    setup.settings.screens[1].settings = Map::from_iter([("color".to_owned(), json!("pink"))]);
    world.setup(20.0, &setup, &plugins);
    world.command(30.0, Command::Show("other".to_owned()));
    world.until_problems(&[Topic::Screen("other".to_owned())]);
    world.command(200.0, Command::Show("card".to_owned()));
    world.until_drawn();
    setup.settings.screens[1].settings = Map::new();
    world.setup(210.0, &setup, &plugins);
    world.until_problems(&[]);
}

#[test]
fn a_name_is_used_everywhere() {
    let (_, plugins) = starter();
    let mut settings = list(&plugins, &["card", "card", "card", "weather", "weather"]);
    let place = |name: &str, latitude| Place {
        name: name.to_owned(),
        latitude,
        longitude: 10.0,
        time_zone: "Europe/Berlin".to_owned(),
    };
    for (place, id) in ["one", "two", "three", "here", "there"].iter().enumerate() {
        settings.screens[place].id = (*id).to_owned();
    }
    settings.place = Some(place("Berlin", 52.52));
    settings.screens[0].name = Some("Shopping & more".to_owned());
    settings.screens[2].name = Some(" \n".to_owned()); // somebody has written it into the file
    settings.screens[3].name = Some("x ".repeat(3000));
    settings.screens[4].place = Some(place("Hamburg, Altona", 53.55));
    settings.buttons = [("B", "one"), ("C", "two"), ("D", "there")]
        .map(|(button, id)| (button.to_owned(), Role::Screen(id.to_owned())))
        .into();
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    let first = world.until_drawn();
    assert_eq!(first.title, "Shopping & more", "in the picture itself");
    let line = first.line;
    let labels: Vec<_> = line.iter().map(|(_, label)| label.as_str()).collect();
    assert_eq!(
        labels[1..],
        ["Shopping & more", "Card 2", "Weather, Hamburg"]
    );
    world.command(100.0, Command::Home);
    let home = loop {
        let request = world.until_drawn();
        if request.plugin.id == "home" {
            break request;
        }
    };
    let titles: Vec<_> = home.parts.iter().map(|part| part.title.as_str()).collect();
    let all = [
        "Shopping & more",
        "Card 2",
        "Card 3",
        &format!("{}…", "x ".repeat(20).trim_end()),
        "Weather, Hamburg",
    ];
    assert_eq!(titles, all[..titles.len()]);
    assert!(titles.len() > 3, "{titles:?}");
}

#[test]
fn a_trouble_tells_no_secret() {
    let setting = "[[settings]]\nkey = \"key\"\ntype = \"text\"\ndefault = \"\"\n";
    let source = "[[sources]]\nname = \"rates\"\nurl = \"http://127.0.0.1:9/?key={{key}}\"\n\
        format = \"json\"\nevery = \"1h\"\n";
    let plugins = Plugins::from([
        plugin("rates", &format!("{setting}{source}"), "{{ data.rates }}"),
        plugin("text", setting, "{{ settings.key|time }}"),
    ]);
    let mut setup = setup(list(&plugins, &["rates", "text"]), &plugins, 4);
    for screen in &mut setup.settings.screens {
        screen.settings = Map::from_iter([("key".to_owned(), json!("secret"))]);
    }
    let supply = live(Arc::new(Live::new(Reach::ThisComputerToo, LIMIT)));
    let start = Some(START.parse().unwrap());
    let mut world = World::with(start, setup.clone(), plugins, supply, |outside, _| {
        outside.check = false;
    });
    let feed = Feed::Source {
        screen: "rates".to_owned(),
        name: "rates".to_owned(),
    };
    let problems = world.until_problems(&[Topic::Data(feed), Topic::Screen("text".to_owned())]);
    let told = problems.into_iter().map(|problem| problem.cause.text);
    let mut told: Vec<_> = told.collect();
    assert!(told[0].contains("127.0.0.1") && told[1].contains("template.html, line 1"));
    let other = in_board(setup.settings);
    for screen in ["rates", "text"] {
        told.push(answer(&world.draft(screen, None)).unwrap_err());
        told.push(answer(&world.draft(screen, Some(other.clone()))).unwrap_err());
    }
    assert!(!told.concat().contains("secret"), "{told:?}");
    world.stop();
}

#[test]
fn what_the_buttons_do_is_reported() {
    let (mut settings, plugins) = starter();
    settings.screens.truncate(2);
    settings.labels = false;
    let setup = setup(settings, &plugins, 4);
    let mut world = World::new(setup, plugins, recorded());
    world.until_picture();
    let list = |by_hand: Option<u64>, names: [&str; 4]| -> List {
        let names = ["A", "B", "C", "D"].into_iter().zip(names);
        let names = names.map(|(button, name)| (button.to_owned(), name.to_owned()));
        let by_hand = by_hand.map(|end| Some(Duration::from_secs(end)));
        (by_hand, false, names.collect())
    };
    let weather = ["Next", "Hours", "", ""];
    let seen = |world: &World| world.lists.try_iter().collect::<Vec<_>>();
    // Until the first picture is chosen there is nothing to do.
    assert_eq!(seen(&world), [list(None, weather)]);
    world.tick(1.0);
    assert_eq!(seen(&world), []);

    world.press(100.0, 1);
    world.until_dark();
    let hours = ["Next", "Air", "", ""];
    assert_eq!(seen(&world).last(), Some(&list(Some(700), hours)));
    world.command(200.0, Command::Show("one".to_owned()));
    world.until_dark();
    let one = ["Next", "", "", ""];
    // It is chosen before it is drawn.
    assert_eq!(seen(&world), [list(Some(800), hours), list(Some(800), one)]);
    world.command(300.0, Command::List);
    assert_eq!(seen(&world), [list(None, one)]);
}

/// What sites answer, by a part of their addresses. The others are not there.
type Answers = Arc<Mutex<BTreeMap<&'static str, String>>>;

fn answers(of: &[(&'static str, &str)]) -> (Answers, Supply) {
    let of = of.iter().map(|(site, body)| (*site, (*body).to_owned()));
    let answers = Arc::new(Mutex::new(of.collect::<BTreeMap<_, _>>()));
    let given = answers.clone();
    let supply = live(Arc::new(Answer(move |request: &FetchRequest| {
        let given = given.lock().unwrap();
        let found = given.iter().find(|(site, _)| request.url.contains(**site));
        let (_, body) = found.ok_or("no network".to_owned())?;
        Ok(body.clone().into_bytes())
    })));
    (answers, supply)
}

/// A feed with events, each with its title, start and end in UTC.
fn ics(events: &[(&str, &str, &str)]) -> String {
    let event = |(title, start, end): &(&str, &str, &str)| {
        format!(
            "BEGIN:VEVENT\r\nSUMMARY:{title}\r\nDTSTART:{start}00Z\r\nDTEND:{end}00Z\r\nEND:VEVENT\r\n"
        )
    };
    let events: String = events.iter().map(event).collect();
    format!("BEGIN:VCALENDAR\r\n{events}END:VCALENDAR\r\n")
}

/// Each has its name in its link.
fn calendars(names: &[&str]) -> Vec<Calendar> {
    let calendar = |name: &&str| Calendar {
        name: (*name).to_owned(),
        source: Source::Link(Link::new(&format!("https://a.example/secret/{name}")).unwrap()),
    };
    names.iter().map(calendar).collect()
}

/// A built-in plugin as the only screen, with these calendars.
fn only(id: &str, names: &[&str]) -> (Setup, Plugins) {
    let plugins = Plugins::from([(id.to_owned(), open(id).unwrap())]);
    let settings = Settings {
        calendars: calendars(names),
        ..list(&plugins, &[id])
    };
    (setup(settings, &plugins, 4), plugins)
}

/// Of the events in what a page gets.
fn titles(events: &Value) -> Vec<&str> {
    let events = events.as_array().unwrap().iter();
    events
        .map(|event| event["title"].as_str().unwrap())
        .collect()
}

#[test]
fn calendars_reach_the_panel() {
    let days: Vec<_> = (10..26)
        .map(|day| {
            (
                format!("Day {day}"),
                format!("202701{day}T0900"),
                format!("202701{day}T1000"),
            )
        })
        .collect();
    let days: Vec<_> = days.iter().map(|(a, b, c)| (&**a, &**b, &**c)).collect();
    let work = [("Review", "20261230T0800", "20261230T0900")];
    let (_, supply) = answers(&[("Home", &ics(&days)), ("Work", &ics(&work))]);
    let (setup, plugins) = only("calendar", &["Home", "Work"]);
    let mut world = World::new(setup, plugins, supply);

    let first = world.until_drawn();
    let page = html(&first);
    assert!(page.contains("Review") && page.contains("Day 10"), "{page}");
    assert!(!page.contains("Day 25"));
    world.until_picture();
    world.command(100.0, Command::Action("next".to_owned()));
    let second = world.until_drawn();
    assert_eq!((first.page, second.page), (0, 1));
    let page = html(&second);
    assert!(!page.contains("Day 10") && page.contains("Day 1"), "{page}");
    for request in [first, second] {
        assert_eq!(request.data["calendars"]["names"], json!(["Home", "Work"]));
        let request = serde_json::to_string(&request).unwrap();
        assert!(!request.contains("secret") && !request.contains("a.example"));
    }
}

#[test]
fn a_failed_calendar_keeps_its_events() {
    let home = ics(&[("Dinner", "20261229T2000", "20261229T2300")]);
    let work = ics(&[("Review", "20261230T0800", "20261230T0900")]);
    let (answers, supply) = answers(&[("Home", &home), ("Work", &work)]);
    let (setup, plugins) = only("calendar", &["Home", "Work"]);
    let mut world = World::new(setup, plugins, supply);
    let missing = "No current data: Work";
    assert!(!html(&world.until_drawn()).contains(missing));

    answers.lock().unwrap().remove("Work");
    world.tick(3600.0);
    let problems = world.until_problems(&[Topic::Calendar("Work".to_owned())]);
    assert_eq!(problems[0].cause, Cause::new(Kind::NoAnswer, "no network"));
    assert_eq!(problems[0].since, Some(wall(3600.0)));
    // Like other data, its events are old after two hours, and not after one failure.
    for seconds in [5400.0, 7200.0, 9000.0] {
        world.tick(seconds);
    }
    let is_marked = |seen: &Seen| matches!(seen, Seen::Drawn { request, .. } if html(request).contains(missing));
    let seen = world.until(is_marked);
    assert!(
        names(&seen).contains(&"problem: calendar `Work`: no network".to_owned()),
        "{:?}",
        names(&seen)
    );
    let Some(Seen::Drawn { request, .. }) = seen.last() else {
        unreachable!()
    };
    assert_eq!(request.now, wall(9000.0));
    let events = &request.data["calendars"]["events"];
    assert_eq!(titles(events), ["Dinner", "Review"]);

    answers.lock().unwrap().insert("Work", work);
    world.tick(10800.0);
    world.until_problems(&[]);
}

#[test]
fn the_pages_hear_of_the_calendars() {
    let home = [
        ("Lunch", "20261229T0600", "20261229T0630"),
        ("Dinner", "20261229T2000", "20261229T2300"),
    ];
    let work = ics(&[("Review", "20261230T0800", "20261230T0900")]);
    let (answers, supply) = answers(&[("Home", &ics(&home)), ("Work", &work)]);
    let (mut setup, plugins) = only("calendar", &["Home", "Work"]);
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    let opened = |home, work| {
        let times = [("Home", home), ("Work", work)];
        times.map(|(name, at)| (name.to_owned(), wall(at))).into()
    };
    let coming = |calendars: &Calendars| {
        let titles = calendars.events.iter().map(|event| event.title.clone());
        titles.collect::<Vec<_>>()
    };
    world.until_drawn();
    let (calendars, times) = world.calendars.lock().unwrap().clone();
    assert_eq!(calendars.names, ["Home", "Work"]);
    assert_eq!(coming(&calendars), ["Dinner", "Review"], "what is not over");
    assert_eq!(times, opened(0.0, 0.0));

    answers.lock().unwrap().remove("Work");
    world.tick(3600.0);
    world.until_problems(&[Topic::Calendar("Work".to_owned())]);
    let (calendars, times) = world.calendars.lock().unwrap().clone();
    assert_eq!(calendars.missing, ["Work"]);
    assert_eq!(coming(&calendars), ["Dinner", "Review"]);
    assert_eq!(times, opened(3600.0, 0.0));

    setup.settings.calendars.clear();
    world.setup(3700.0, &setup, &plugins);
    world.settle();
    let nothing = world.calendars.lock().unwrap().clone();
    assert_eq!(nothing, Default::default());
}

#[test]
fn data_of_an_old_setup_are_never_shown() {
    let event = |title: &str| ics(&[(title, "20261230T0800", "20261230T0900")]);
    type Change = fn(&mut Settings);
    let place: Change = |settings| settings.place.as_mut().unwrap().latitude = 50.0;
    let link: Change = |settings| {
        settings.calendars[1].source =
            Source::Link(Link::new("https://a.example/secret/other").unwrap());
    };
    let zone: Change =
        |settings| settings.place.as_mut().unwrap().time_zone = "Europe/London".to_owned();
    let both = &["Dinner", "Review"][..];
    let (dinner, none) = (&both[..1], &both[..0]);
    // What stops to answer; whether there is weather and which events, at once and in the end.
    for (change, gone, at_once, later) in [
        (place, "open-meteo", (false, both), (false, both)),
        (link, "Work", (true, none), (true, dinner)),
        (zone, "Work", (false, none), (true, dinner)),
    ] {
        let (answers, supply) = answers(&[
            ("open-meteo", FORECAST),
            ("Home", &event("Dinner")),
            ("Work", &event("Review")),
        ]);
        let (mut setup, plugins) = only("today", &["Home", "Work"]);
        let mut world = World::new(setup.clone(), plugins.clone(), supply);
        let check = |data: &Map, (has_weather, events): (bool, &[&str])| {
            assert_eq!(data.contains_key("weather"), has_weather, "{gone}");
            assert_eq!(titles(&data["calendars"]["events"]), events, "{gone}");
        };
        check(&world.until_drawn().data, (true, both));
        world.refreshes.recv_timeout(LIMIT).unwrap();
        world.command(10.0, Command::Home);
        world.refreshes.recv_timeout(LIMIT).unwrap();
        world.until_drawn();

        // Home does not wait for data, and its new look is drawn at once.
        answers.lock().unwrap().remove(gone);
        change(&mut setup.settings);
        setup.settings.screens[0].theme = Some("board".to_owned());
        world.setup(20.0, &setup, &plugins);
        let home = world.until_drawn();
        assert_eq!(home.plugin.id, "home");
        check(&home.parts[0].data, at_once);

        world.command(100.0, Command::List);
        check(&world.until_drawn().data, later);
    }
}

#[test]
fn a_preview_needs_no_calendars() {
    let color = "'#f00' if data.weather and data.calendars.missing == ['Home'] else '#00f'";
    let uses = "uses = [\"weather\", \"calendars\"]\n";
    let plugins = Plugins::from([field_plugin("page", uses, color)]);
    let settings = Settings {
        calendars: calendars(&["Home"]),
        ..list(&plugins, &["page"])
    };
    let setup = setup(settings.clone(), &plugins, 4);
    let mut board = settings.clone();
    board.screens[0].theme = Some("board".to_owned());
    let elsewhere = Settings {
        place: settings.place.clone().map(|place| Place {
            latitude: 50.0,
            ..place
        }),
        ..settings
    };
    let (_, supply) = answers(&[("open-meteo", FORECAST)]);
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    world.until_picture();
    for settings in [None, Some(board.clone()), Some(elsewhere.clone())] {
        assert_eq!(field_of(answer(&world.draft("page", settings))), RED);
    }

    let mut world = World::new(setup, plugins, answers(&[]).1);
    for settings in [None, Some(board), Some(elsewhere)] {
        let error = answer(&world.draft("page", settings)).unwrap_err();
        assert!(error.contains("no network"), "{error}");
    }
    world.stop();
}

#[test]
fn a_trouble_ends_with_its_calendar() {
    let home = ics(&[("Dinner", "20261230T0800", "20261230T0900")]);
    let (_, supply) = answers(&[("Home", &home)]);
    let (mut setup, plugins) = only("calendar", &["Home", "Work"]);
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    world.until_problems(&[Topic::Calendar("Work".to_owned())]);
    setup.settings.calendars.pop();
    world.setup(10.0, &setup, &plugins);
    world.until_problems(&[]);
}

#[test]
fn a_source_may_be_a_calendar() {
    let source = "[[sources]]\nname = \"trips\"\nurl = \"https://trips.example/\"\n\
        format = \"calendar\"\nevery = \"6h\"\n";
    let (id, mut page) = plugin("page", source, "{{ data.trips|length }}");
    Arc::make_mut(&mut page.manifest).update_minutes = 30;
    let plugins = Plugins::from([(id, page)]);
    let mut setup = setup(list(&plugins, &["page"]), &plugins, 4);
    let trips = ics(&[
        ("Rome", "20270102T0800", "20270102T0900"),
        ("Over", "20261229T0800", "20261229T0900"),
        ("Oslo", "20261229T1900", "20261229T1920"),
    ]);
    let (_, supply) = answers(&[("trips.example", &trips)]);
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    let request = world.until_drawn();
    assert_eq!(titles(&request.data["trips"]), ["Oslo", "Rome"]);
    let events = request.data["trips"].clone();
    let events: Vec<CalendarEvent> = serde_json::from_value(events).unwrap();
    assert_eq!(events[0].first, "2026-12-29".parse().unwrap());
    // What is over is cut before each picture, not only when the calendar is fetched.
    world.tick(1800.0);
    assert_eq!(titles(&world.until_drawn().data["trips"]), ["Rome"]);

    // Its days are those of the plugin's place.
    setup.settings.screens[0].place = Some(Place {
        name: "Honolulu".to_owned(),
        latitude: 21.31,
        longitude: -157.86,
        time_zone: "Pacific/Honolulu".to_owned(),
    });
    world.setup(2000.0, &setup, &plugins);
    let request = world.until_drawn();
    assert_eq!(request.data["trips"][0]["first"], json!("2027-01-01"));
}

#[test]
fn an_event_that_is_over_disappears() {
    let home = ics(&[
        ("Standup", "20261229T0800", "20261229T0910"),
        ("Cinema", "20261229T1800", "20261229T2000"),
    ]);
    let (answers, supply) = answers(&[("Home", &home)]);
    let (setup, plugins) = only("calendar", &["Home"]);
    let start = Some("2026-12-29T09:05:00Z".parse().unwrap()); // 10:05 in Berlin
    let album = |seen| Box::new(Album(seen)) as Box<dyn Display>;
    let mut world = World::starting(start, setup, plugins, supply, album);
    let page = html(&world.until_drawn());
    assert!(page.contains("Standup") && page.contains("Cinema"));
    answers.lock().unwrap().clear();
    for (minutes, expected) in [(25.0, &["Cinema"][..]), (14.0 * 60.0, &[])] {
        world.tick(minutes * 60.0);
        let request = world.until_drawn();
        assert_eq!(titles(&request.data["calendars"]["events"]), expected);
        assert_eq!(
            html(&request).contains("Nothing planned"),
            expected.is_empty()
        );
    }
}

/// Otherwise the next fetch would change the number of pages, and with it the panel, a second time in
/// the night.
#[test]
fn a_new_day_is_complete_at_midnight() {
    let home = ics(&[
        ("Dinner", "20261231T1800", "20261231T2000"),
        ("Spring", "20270408T0800", "20270408T0900"), // a hundred days after today
        ("Later", "20270409T0800", "20270409T0900"),
    ]);
    let (answers, supply) = answers(&[("Home", &home)]);
    let (setup, plugins) = only("calendar", &["Home"]);
    let mut world = World::new(setup, plugins, supply);
    let request = world.until_drawn();
    assert_eq!(titles(&request.data["calendars"]["events"]), ["Dinner"]);
    answers.lock().unwrap().clear();
    let start: Timestamp = START.parse().unwrap();
    let midnight: Timestamp = "2026-12-29T23:00:00Z".parse().unwrap(); // in Berlin
    world.tick(midnight.duration_since(start).as_secs_f64());
    let request = world.until_drawn();
    let events = &request.data["calendars"]["events"];
    assert_eq!(titles(events), ["Dinner", "Spring"]);
}

#[test]
fn the_same_calendar_again_does_not_touch_the_panel() {
    let count = AtomicUsize::new(0);
    let supply = live(Arc::new(Answer(move |_: &FetchRequest| {
        let nth = count.fetch_add(1, Ordering::SeqCst);
        let mut events = [
            ("Review", "20261230T0800", "20261230T0900"),
            ("Dinner", "20261230T0800", "20261230T0900"),
            ("Rome", "20270102T0800", "20270102T0900"),
        ];
        events.rotate_left(nth);
        let stamp = format!("BEGIN:VEVENT\r\nDTSTAMP:20261229T19{nth:02}00Z\r\n");
        let feed = ics(&events).replace("BEGIN:VEVENT\r\n", &stamp);
        Ok(feed.into_bytes())
    })));
    let (setup, plugins) = only("calendar", &["Home"]);
    let mut world = World::new(setup, plugins, supply);
    world.until_picture();
    for seconds in [100.0, 200.0] {
        world.command(seconds, Command::Refresh);
        let seen = names(&world.until_dark());
        assert_eq!(seen, ["light true", "calendar", "light false"]);
    }
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn links_stay_secret() {
    let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = format!("{}/s3cret", url_of(&elsewhere));
    let good = ics(&[("Dinner", "20261230T0800", "20261230T0900")]);
    let site = serve(move |path, _| match path {
        "/s3cret/good" => reply("200 OK\r\nContent-Type: text/calendar", &good),
        "/s3cret/page" => reply("200 OK\r\nContent-Type: text/calendar", "<html>s3cret"),
        "/s3cret/moved" => redirect(&to),
        _ => reply("404 Not Found", "s3cret"),
    });
    let (mut setup, plugins) = only("calendar", &["good", "page", "moved", "gone"]);
    for Calendar { name, source } in &mut setup.settings.calendars {
        *source = Source::Link(Link::new(&format!("{}/s3cret/{name}", site.url)).unwrap());
    }
    let broken = Calendar {
        name: "broken".to_owned(),
        source: Source::Link(Link::new("https://s3cret@s3cret/ s3cret").unwrap()),
    };
    setup.settings.calendars.push(broken);
    let supply = live(Arc::new(Live::new(Reach::ThisComputerToo, LIMIT)));
    let mut world = World::new(setup.clone(), plugins.clone(), supply);
    let mut told = format!("{:?}", world.until_picture());
    assert!(told.contains("Dinner"), "{told}");
    let topics: Vec<_> = ["page", "moved", "gone", "broken"]
        .map(|name| Topic::Calendar(name.to_owned()))
        .into();
    let problems = world.until_problems(&topics);
    let kinds = problems.iter().map(|problem| problem.cause.kind);
    let expected = [
        Kind::Unreadable,
        Kind::Unreadable,
        Kind::Gone,
        Kind::NoAnswer,
    ];
    assert_eq!(kinds.collect::<Vec<_>>(), expected);
    assert!(problems[1].cause.text.contains("127.0.0.1"), "{problems:?}");
    told += &format!("{problems:?}");

    // Without the good one, all fail together.
    setup.settings.calendars.remove(0);
    world.setup(10.0, &setup, &plugins);
    let error = answer(&world.draft("calendar", None)).unwrap_err();
    assert!(
        error.contains("`page`") && error.contains("`broken`"),
        "{error}"
    );
    told += &error;
    told += &format!("{:?}", world.until_problems(&topics));
    told += &format!("{:?} {setup:?}", world.stop());
    assert!(!told.contains("s3cret"), "{told}");
    assert!(untouched(&elsewhere));
}

#[test]
fn the_day_changes_at_six() {
    let home = ics(&[
        ("Cinema", "20261229T1900", "20261229T2100"),
        ("Dentist", "20261230T0900", "20261230T1000"),
    ]);
    let (_, supply) = answers(&[("Home", &home), ("open-meteo", FORECAST)]);
    let (setup, plugins) = only("today", &["Home"]);
    let start = Some("2026-12-29T16:55:00Z".parse().unwrap()); // 17:55 in Berlin
    let album = |seen| Box::new(Album(seen)) as Box<dyn Display>;
    let mut world = World::starting(start, setup, plugins, supply, album);
    assert_eq!(names(&world.until_picture()), ["today today", "normal"]);
    world.refreshes.recv_timeout(LIMIT).unwrap();
    world.tick(240.0);
    assert_eq!(names(world.seen.make_contiguous()), [""; 0]);
    world.tick(300.0);
    let seen = world.until_picture();
    assert_eq!(names(&seen), ["today tomorrow", "normal"]);
    let Seen::Drawn { request, .. } = &seen[0] else {
        unreachable!()
    };
    let page = html(request);
    assert!(page.contains("Dentist") && !page.contains("Cinema"));
    assert_eq!(names(&world.stop()), [""; 0]);
}

/// The folder of a board, empty, for one test.
fn board(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("run-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// A photo with the colour that each place has.
fn photo((width, height): (u32, u32), color: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let rgba = places.flat_map(|(x, y)| {
        let [r, g, b] = color(x, y);
        [r, g, b, 255]
    });
    let bitmap = Bitmap::from_raw(width, height, rgba.collect()).unwrap();
    let mut file = Vec::new();
    takumi::write_image(&bitmap, &mut file, OutputFormat::Png).unwrap();
    file
}

/// One that fills the panel with an ink.
fn plain(color: [u8; 3]) -> Vec<u8> {
    photo((80, 48), |_, _| color)
}

/// Brings an upload to the card.
fn hold(data: &Path, screen: &str, file: &[u8]) -> Held {
    let photos = Photos::new(data, screen).unwrap();
    photos.hold(file).unwrap()
}

const IN_RED: [u8; 3] = [255, 0, 0];
const IN_BLUE: [u8; 3] = [0, 0, 255];

fn built_in(ids: &[&str]) -> Plugins {
    let plugins = ids.iter();
    plugins
        .map(|&id| (id.to_owned(), open(id).unwrap()))
        .collect()
}

/// Photos that change only by hand, after the screens of these plugins.
fn with_photos(before: &[(String, Plugin)]) -> (Setup, Plugins) {
    let mut plugins = built_in(&["photos"]);
    plugins.extend(before.iter().cloned());
    let ids = before.iter().map(|(id, _)| id.as_str());
    let ids: Vec<_> = ids.chain(["photos"]).collect();
    let mut settings = list(&plugins, &ids);
    let photos = settings.screens.last_mut().unwrap();
    photos.settings.insert("every".to_owned(), json!("never"));
    (setup(settings, &plugins, 4), plugins)
}

/// A loop with the photos in this folder, to which these are added first.
fn album(data: &Path, setup: &Setup, plugins: &Plugins, files: &[Vec<u8>]) -> World {
    album_with(data, setup, plugins, files, |_| {})
}

fn album_with(
    data: &Path,
    setup: &Setup,
    plugins: &Plugins,
    files: &[Vec<u8>],
    change: impl FnOnce(&mut Outside),
) -> World {
    let photos = Photos::new(data, "photos").unwrap();
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    for file in files {
        let held = hold(data, "photos", file);
        photos.take(program, held, None).unwrap();
    }
    let start = Some(START.parse().unwrap());
    let (setup, plugins, data) = (setup.clone(), plugins.clone(), data.to_owned());
    World::with(start, setup, plugins, nothing(), |outside, _| {
        outside.data = Some(data);
        change(outside);
    })
}

fn of(screen: &str) -> Subject {
    Subject::Screen(screen.to_owned())
}

fn text(text: &str) -> Entry {
    Entry::Text {
        text: text.to_owned(),
        seen: None,
    }
}

fn next_photo() -> Command {
    Command::Action("next".to_owned())
}

#[cfg(feature = "scripts")]
#[test]
fn a_press_and_a_phone_meet() {
    const TIMES: usize = 20;
    let add = |new| Entry::List {
        lines: Vec::new(),
        new,
        button: None,
    };
    let plugins = built_in(&["tasks"]);
    let setup = setup(list(&plugins, &["tasks"]), &plugins, 4);
    let mut world = World::new(setup, plugins, nothing());
    world.until_picture(); // a notice
    world.refreshes.recv_timeout(LIMIT).unwrap();
    world.enter(
        "tasks",
        add((1..=TIMES).map(|n| format!("Task {n}")).collect()),
    );
    world.until_picture();
    world.refreshes.recv_timeout(LIMIT).unwrap();
    world.seen.clear();

    for round in 1..=TIMES {
        let sender = world.sender.clone();
        let press = move || {
            for down in [true, false] {
                let event = Event::Button { place: 1, down };
                sender.send(Message::Event(event)).unwrap();
            }
        };
        let milk = format!("Milk {round}");
        let entry = || world.enter("tasks", add(vec![milk.clone()]));
        match round % 3 {
            0 => {
                press();
                entry();
            }
            1 => {
                entry();
                press();
            }
            _ => {
                let presses = thread::spawn(press);
                entry();
                presses.join().unwrap();
            }
        }

        let done = |state: &Map| {
            let tasks = state["tasks"].as_array().unwrap();
            tasks.iter().filter(|task| !task["done"].is_null()).count()
        };
        let has_milk = |state: &Map| state["tasks"].to_string().contains(&format!("\"{milk}\""));
        let mut seen: Vec<Seen> = Vec::new();
        let is_over = |seen: &[Seen]| {
            let mut states = seen.iter().rev();
            let state = states.find_map(|seen| match seen {
                Seen::State { state, .. } => Some(state),
                _ => None,
            });
            let is_whole = state.is_some_and(|state| done(state) == round && has_milk(state));
            let is_dark = matches!(seen.last(), Some(Seen::Light(false)));
            let is_answered = seen.iter().any(|seen| matches!(seen, Seen::Entered(_)));
            is_whole && is_dark && is_answered
        };
        while !is_over(&seen) {
            seen.extend(world.until(|_| true));
        }
        let entered = seen
            .iter()
            .position(|seen| matches!(seen, Seen::Entered(Ok(true))));
        let saved = seen
            .iter()
            .position(|seen| matches!(seen, Seen::State { state, .. } if has_milk(state)));
        assert!(saved.is_some() && saved < entered, "{:?}", names(&seen));
        let answers = seen.iter().filter(|seen| matches!(seen, Seen::Entered(_)));
        assert_eq!(answers.count(), 1);
    }
    assert_eq!(names(&world.stop()), [""; 0]);
}

/// Each program hears what comes of its own command, and only once.
#[test]
fn a_program_hears_what_happens() {
    let (settings, mut plugins) = starter();
    plugins.extend([plugin("broken", "", "{{ nothing.at.all() }}")]);
    let mut setup = setup(settings, &plugins, 4);
    setup.settings.screens.push(screen("broken", "broken"));
    let mut world = World::new(setup, plugins, recorded());
    world.until_picture();
    world.settle();

    let show = |id: &str| Command::Show(id.to_owned());
    let first = world.ask(show("two"));
    let second = world.ask(show("three"));
    assert_eq!(second.recv_timeout(LIMIT).unwrap(), Err(Obstacle::Busy));
    let done = Done {
        page: Page::Screen("two".to_owned()),
        draws: true,
        stays: Some(Some(Duration::from_secs(600))),
    };
    assert_eq!(first.recv_timeout(LIMIT).unwrap(), Ok(done));
    world.until_dark();

    let broken = world.ask(show("broken"));
    assert_eq!(broken.recv_timeout(LIMIT).unwrap(), Err(Obstacle::Failed));
    world.settle();
    for answers in [first, second, broken] {
        assert!(answers.recv_timeout(Duration::ZERO).is_err());
    }

    // The loop ends with one that still waits.
    let waits = world.ask(show("two"));
    world.stop();
    waits.recv_timeout(LIMIT).unwrap_err();
}

#[test]
fn a_photo_reaches_the_panel() {
    let data = board("photo");
    let (setup, plugins) = with_photos(&[]);
    let mut world = album(&data, &setup, &plugins, &[]);
    assert_eq!(names(&world.until_picture()), ["notice", "normal"]);
    assert_eq!(world.photos_of("photos"), [""; 0]);

    let file = photo((640, 480), |x, y| [(x / 3) as u8, (y / 2) as u8, 90]);
    let uploaded = world.upload("photos", hold(&data, "photos", &file));
    let name = uploaded.recv_timeout(LIMIT).unwrap().unwrap();
    assert_eq!(world.photos_of("photos"), [&name[..]]);
    let seen = world.until_picture();
    assert_eq!(names(&seen), ["photos", "normal"]);
    let Seen::Drawn { request, reply, .. } = &seen[0] else {
        unreachable!()
    };
    let facts = json!({
        "name": name, "number": 1, "count": 1, "width": 640, "height": 480, "fit": "fill",
        "frame": { "left": 0.0, "top": -60.0, "width": 800.0, "height": 600.0 }
    });
    assert_eq!(request.data["photos"], facts);
    assert_eq!(reply.problems, [""; 0]);
    let frame = frame(&seen);
    assert_eq!((frame.width, frame.height), (800, 480));
    assert!(frame.pixels.iter().all(|ink| *ink < 6));

    world.command(100.0, Command::Home);
    let home = world.until_drawn();
    assert_eq!(home.parts[0].data["photos"]["count"], 1);

    let gone = world.upload("nobody", hold(&data, "nobody", &file));
    let gone = gone.recv_timeout(LIMIT).unwrap();
    assert_eq!(gone, Err(photos::Refusal::Gone));
}

#[test]
fn one_short_process_at_a_time() {
    let data = board("one-at-a-time");
    let (program, last, log) = (data.join("program"), data.join("last"), data.join("log"));
    fs::write(&last, "\n").unwrap();
    // The program keeps the number of the shell, and it is gone only after the loop has waited for it.
    let script = format!(
        "#!/bin/sh\nread last < '{0}'\n\
        if [ -n \"$last\" ] && kill -0 \"$last\" 2>&-; then echo 'two at once' >> '{1}'; fi\n\
        echo $$ > '{0}'\necho \"$1\" >> '{1}'\n\
        if [ \"$1\" = take-photo ]; then sleep 0.3; fi\nexec '{2}' \"$@\"\n",
        last.display(),
        log.display(),
        env!("CARGO_BIN_EXE_inkberry")
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

    let looks = "looks = [\"calendar\", \"board\", \"colour\"]\n";
    let pages = ["first", "second"].map(|id| plugin(id, looks, id));
    let (setup, plugins) = with_photos(&pages);
    let mut world = album_with(&data, &setup, &plugins, &[], |outside| {
        outside.program = program;
    });
    world.until_picture();
    world.refreshes.recv_timeout(LIMIT).unwrap();

    // All before the first is taken in, for which another one would have to wait.
    let held = [IN_RED, IN_BLUE, IN_RED].map(|color| hold(&data, "photos", &plain(color)));
    let uploads = held.map(|held| world.upload("photos", held));
    let drafts = ["board", "colour"].map(|look| {
        let mut settings = setup.settings.clone();
        settings.screens[0].theme = Some(look.to_owned());
        world.draft("first", Some(settings))
    });
    world.command(1.0, Command::Show("second".to_owned()));
    for upload in uploads {
        upload.recv_timeout(LIMIT).unwrap().unwrap();
    }
    for draft in &drafts {
        answer(draft).unwrap();
    }
    assert_eq!(names(&world.until_dark())[1], "second");
    let log = fs::read_to_string(log).unwrap();
    let taken = "take-photo";
    let expected = ["job", taken, "job", taken, taken, "job", "job"];
    assert_eq!(log.lines().collect::<Vec<_>>(), expected);
}

/// Only the first photo brings its plugin on the panel, and only if nothing else is there.
#[test]
fn a_program_hears_whether_a_photo_draws() {
    let first = plugin("first", "", "first");
    for (test, before, draws) in [("alone", vec![], true), ("beside", vec![first], false)] {
        let data = board(&format!("photo-{test}"));
        let (setup, plugins) = with_photos(&before);
        let mut world = album(&data, &setup, &plugins, &[]);
        world.until_picture();
        world.refreshes.recv_timeout(LIMIT).unwrap();
        let (word, drawn) = word();
        let held = hold(&data, "photos", &plain(IN_RED));
        let uploaded = world.upload_with("photos", held, Some(word));
        uploaded.recv_timeout(LIMIT).unwrap().unwrap();
        assert_eq!(drawn.recv_timeout(LIMIT), Ok(draws), "{test}");
    }
}

#[test]
fn an_upload_does_not_wake_the_panel() {
    let data = board("second");
    let (setup, plugins) = with_photos(&[]);
    let mut world = album(&data, &setup, &plugins, &[plain(IN_RED)]);
    assert_eq!(names(&world.until_picture()), ["photos", "normal"]);
    let second = world.upload("photos", hold(&data, "photos", &plain(IN_BLUE)));
    second.recv_timeout(LIMIT).unwrap().unwrap();
    assert_eq!(world.photos_of("photos").len(), 2);
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn photos_survive_a_restart() {
    let data = board("restart");
    let (setup, plugins) = with_photos(&[plugin("first", "", "first")]);
    let files = [plain(IN_RED), plain(IN_BLUE)];
    drop(album(&data, &setup, &plugins, &files).stop());
    let kept = Photos::new(&data, "photos").unwrap().names().unwrap();
    assert_eq!(kept.len(), 2);

    let mut world = album(&data, &setup, &plugins, &[]);
    world.until_picture();
    assert_eq!(world.photos_of("photos"), kept);
    world.command(10.0, Command::Show("photos".to_owned()));
    let seen = world.until_dark();
    assert_eq!(
        names(&seen),
        ["light true", "photos", "fast", "light false"]
    );
    assert_eq!(field(frame(&seen)), RED);
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn a_photo_that_was_deleted_by_hand() {
    let data = board("by-hand");
    let (setup, plugins) = with_photos(&[]);
    let files = [IN_RED, IN_RED, IN_BLUE, IN_RED].map(plain);
    let mut world = album(&data, &setup, &plugins, &files);
    let names_of = |world: &World| world.photos_of("photos");
    world.until_picture();
    let all = names_of(&world);
    let folder = data.join("photos/photos");
    fs::remove_file(folder.join(&all[1])).unwrap();
    world.command(10.0, next_photo());
    let seen = world.until_dark();
    assert_eq!(
        names(&seen),
        ["light true", "photos", "fast", "light false"]
    );
    assert_eq!(field(frame(&seen)), BLUE);
    assert_eq!(names_of(&world), [&all[..1], &all[2..]].concat());

    // One that is there but cannot be read is a failure like others.
    fs::write(folder.join(&all[3]), "no picture").unwrap();
    world.command(20.0, next_photo());
    let seen = names(&world.until(|seen| matches!(seen, Seen::Blink(Blink::Failed))));
    assert!(seen[1].starts_with("failed: photos: "), "{seen:?}");
    assert_eq!(
        world
            .until_problems(&[Topic::Screen("photos".to_owned())])
            .len(),
        1
    );
}

#[test]
fn a_photo_is_removed() {
    let data = board("removed");
    let (setup, plugins) = with_photos(&[]);
    let files = [IN_RED, IN_BLUE].map(plain);
    let mut world = album(&data, &setup, &plugins, &files);
    assert_eq!(field(frame(&world.until_picture())), RED);
    world.refreshes.recv_timeout(LIMIT).unwrap();
    let all = world.photos_of("photos");
    assert_eq!(world.remove_photo("photos", &all[0]), Ok(()));
    assert_eq!(world.photos_of("photos"), all[1..]);
    assert_eq!(world.due(), all[1]);
    assert!(!data.join("photos/photos").join(&all[0]).exists());
    assert_eq!(field(frame(&world.until_picture())), BLUE);
    assert_eq!(world.remove_photo("photos", &all[0]), Ok(()), "it is gone");
    assert!(world.remove_photo("photos", "../x.png").is_err());
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

/// The one that is due goes, and then one that is not.
#[test]
fn a_program_hears_whether_the_panel_draws_without_a_photo() {
    let data = board("removed-by-a-program");
    let (setup, plugins) = with_photos(&[]);
    let files = [IN_RED, IN_BLUE, IN_RED].map(plain);
    let mut world = album(&data, &setup, &plugins, &files);
    world.until_picture();
    world.refreshes.recv_timeout(LIMIT).unwrap();
    let all = world.photos_of("photos");
    for (name, draws) in [(&all[0], true), (&all[2], false)] {
        let (word, drawn) = word();
        let removed = world.remove_photo_with("photos", name, Some(word));
        assert_eq!(removed, Ok(()));
        assert_eq!(drawn.recv_timeout(LIMIT), Ok(draws), "{name}");
        if draws {
            world.until_picture();
            world.refreshes.recv_timeout(LIMIT).unwrap();
        }
    }
    let (word, drawn) = word();
    let refused = world.remove_photo_with("photos", "../x.png", Some(word));
    assert!(refused.is_err());
    assert!(drawn.recv_timeout(LIMIT).is_err(), "nobody knows");
}

#[test]
fn a_draft_is_no_tile() {
    let data = board("drafts");
    let (mut setup, mut plugins) = with_photos(&[plugin("first", "", "first")]);
    let note = "[[input]]\nkey = \"message\"\ntype = \"text\"\nlabel = \"Message\"\n";
    let color = "'#f00' if state.message and state.message.text == 'red' else '#00f'";
    plugins.extend([field_plugin("page", note, color)]);
    setup.settings.screens.push(screen("page", "page"));
    let manifest = plugins["page"].manifest.clone();
    setup.plugins.insert("page".to_owned(), manifest);
    let (program, counted) = counting("drafts");
    let files = [IN_RED, IN_BLUE].map(plain);
    let mut world = album_with(&data, &setup, &plugins, &files, |outside| {
        outside.program = program;
    });
    world.until_picture();
    let all = world.photos_of("photos");

    assert_eq!(field_of(answer(&world.draft("photos", None))), RED);
    assert_eq!(field_of(answer(&world.draft("page", None))), BLUE);
    let before = counted();
    let of_photo = |name: &str| answer(&world.draft_with(of("photos"), None, Some(name), None));
    assert_eq!(field_of(of_photo(&all[0])), RED);
    assert_eq!(counted(), before, "the photo that is due is the tile");
    let of_text = |text: &str| {
        let entry = Some(self::text(text));
        answer(&world.draft_with(of("page"), None, None, entry))
    };
    for _ in 0..25 {
        assert_eq!(field_of(of_photo(&all[1])), BLUE);
        assert_eq!(field_of(of_text("red")), RED);
    }
    assert_eq!(counted(), before + 50);
    assert_eq!(field_of(answer(&world.draft("photos", None))), RED);
    assert_eq!(field_of(answer(&world.draft("page", None))), BLUE);
    assert_eq!(counted(), before + 50, "the tiles are still there");

    let error = of_text(&"a".repeat(161)).unwrap_err();
    assert!(error.contains("too_long"), "{error}");
    assert!(of_photo("000009.png").is_err());
    // A plugin that is about to be added.
    let mut settings = setup.settings;
    settings.screens.push(screen("new", "page"));
    let entry = Some(text("red"));
    let new = world.draft_with(of("new"), Some(settings), None, entry);
    assert_eq!(field_of(answer(&new)), RED);
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn photos_follow_the_setting() {
    let data = board("colours");
    let (setup, plugins) = with_photos(&[]);
    let mut files = vec![photo((400, 240), |x, y| [(x / 2) as u8, 120, y as u8])];
    for (palette, is_same) in [(Palette::Spectra6, false), (Palette::Mono, true)] {
        let mut setup = setup.clone();
        setup.panel.palette = palette;
        let added = mem::take(&mut files);
        let mut world = album_with(&data, &setup, &plugins, &added, |outside| {
            outside.colors = known()[0].colors().to_vec();
        });
        world.until_picture();
        let [smooth, pale] = ["smooth", "pale"].map(|profile| {
            let mut settings = setup.settings.clone();
            let own = &mut settings.screens[0].settings;
            own.insert("profile".to_owned(), json!(profile));
            answer(&world.draft("photos", Some(settings))).unwrap()
        });
        assert!(!smooth.is_empty());
        assert_eq!(smooth == pale, is_same, "{palette:?}");
    }
}

#[test]
fn a_sample_brings_its_photo() {
    let (setup, plugins) = with_photos(&[plugin("first", "", "first")]);
    let data = board("sample");
    let mut world = album(&data, &setup, &plugins, &[]);
    world.until_picture();
    let picture = answer(&world.draft_of(Subject::Sample("photos".to_owned()), None));
    let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&picture.unwrap()) else {
        panic!("no picture")
    };
    let (pixels, _) = picture.data().as_chunks::<4>();
    let paper = pixels.iter().filter(|pixel| **pixel == [255; 4]).count();
    assert!(paper < pixels.len() / 2, "{paper}");

    // It stands on the page of the plugin, too, until there is a photo.
    let with = |profile: &str| {
        let mut settings = setup.settings.clone();
        let photos = settings.screens.last_mut().unwrap();
        photos.settings.insert("profile".to_owned(), json!(profile));
        answer(&world.draft_of(of("photos"), Some(settings))).unwrap()
    };
    let (smooth, pale) = (with("smooth"), with("pale"));
    assert!(!smooth.is_empty() && smooth != pale);
}

/// The first settings files had `colors`, with calm, normal or vivid.
#[test]
fn an_old_choice_of_colours_leads_to_the_default() {
    let data = board("old-colours");
    let (mut setup, plugins) = with_photos(&[]);
    let new = setup.settings.clone();
    let photos = &mut setup.settings.screens[0].settings;
    photos.insert("colors".to_owned(), json!("vivid"));
    let file = photo((400, 240), |x, y| [(x / 2) as u8, 120, y as u8]);
    let mut world = album(&data, &setup, &plugins, &[file]);
    world.until_picture();
    let old = answer(&world.draft("photos", None)).unwrap();
    assert!(old == answer(&world.draft("photos", Some(new))).unwrap());
    world.settle();
    assert_eq!(names(&world.stop()), [""; 0]);
}

#[test]
fn the_choice_for_a_photo_counts() {
    let data = board("fits");
    let (setup, plugins) = with_photos(&[]);
    let square = photo((100, 100), |_, _| IN_RED);
    let mut world = album(&data, &setup, &plugins, &[square]);
    assert_eq!(field(frame(&world.until_picture())), WHITE);
    world.refreshes.recv_timeout(LIMIT).unwrap();
    let name = &world.photos_of("photos")[0];
    let fit = |fit| Entry::Fit {
        photo: name.clone(),
        fit: Some(fit),
    };
    let filled = world.draft_with(of("photos"), None, Some(name), Some(fit(Fit::Fill)));
    assert_eq!(field_of(answer(&filled)), RED);
    assert_eq!(field_of(answer(&world.draft("photos", None))), WHITE);
    world.settle();
    assert_eq!(names(world.seen.make_contiguous()), [""; 0]);

    let entered = world.enter("photos", fit(Fit::Fill));
    assert_eq!(entered.recv_timeout(LIMIT).unwrap(), Ok(true));
    let seen = world.until_picture();
    let state = format!("photos {}", json!({ "fits": { name: "fill" } }));
    assert_eq!(
        names(&seen),
        [&*state, "entered Ok(true)", "photos", "normal"]
    );
    assert_eq!(field(frame(&seen)), RED);
}

#[test]
fn the_last_place_of_a_photo_wins() {
    let data = board("places");
    let (mut setup, mut plugins) = with_photos(&[]);
    plugins.extend([field_plugin("page", "", "'#00f'")]);
    setup.settings.screens.push(screen("page", "page"));
    let manifest = plugins["page"].manifest.clone();
    setup.plugins.insert("page".to_owned(), manifest);
    // Its jobs wait for a file.
    let (program, counted) = counting("places");
    let gate = data.join("gate");
    let script = fs::read_to_string(&program).unwrap();
    let wait = format!(
        "while [ ! -e '{}' ]; do sleep 0.02; done\nexec",
        gate.display()
    );
    fs::write(&program, script.replace("exec", &wait)).unwrap();
    fs::write(&gate, "").unwrap();
    let files = [IN_RED, IN_BLUE].map(plain);
    let mut world = album_with(&data, &setup, &plugins, &files, |outside| {
        outside.program = program;
    });
    world.until_picture();
    let all = world.photos_of("photos");
    let before = counted();
    fs::remove_file(&gate).unwrap();

    let (sender, answers) = channel();
    let ask = |what: &str, photo: Option<&String>, entry| {
        let (sender, what) = (sender.clone(), what.to_owned());
        let screen = if photo.is_some() { "photos" } else { "page" };
        let draft = Draft {
            settings: None,
            of: of(screen),
            photo: photo.cloned(),
            entry,
            answer: Box::new(move |result| sender.send((what, result.is_ok())).unwrap()),
        };
        world.sender.send(Message::Draft(draft)).unwrap();
    };
    let place = |photo: &String, x: f64| {
        let fit = Some(Fit::Hand {
            x,
            y: 0.5,
            size: 2.0,
        });
        let photo = photo.clone();
        Some(Entry::Fit { photo, fit })
    };
    ask("first", Some(&all[0]), place(&all[0], 0.0));
    for step in 1..=30_u32 {
        let what = step.to_string();
        ask(&what, Some(&all[0]), place(&all[0], f64::from(step) / 40.0));
    }
    ask("other photo", Some(&all[1]), place(&all[1], 0.5));
    ask("page", None, None);
    let next = || answers.recv_timeout(LIMIT).unwrap();
    for step in 1..30_u32 {
        assert_eq!(next(), (step.to_string(), false), "at once");
    }
    fs::write(&gate, "").unwrap();
    for what in ["first", "page", "30", "other photo"] {
        assert_eq!(next(), (what.to_owned(), true));
    }
    assert_eq!(counted(), before + 4);
}
