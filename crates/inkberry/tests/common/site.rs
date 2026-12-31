#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::connect_info::MockConnectInfo;
use axum::http::header::{ACCEPT, ACCEPT_LANGUAGE, COOKIE, HOST, HeaderMap, HeaderName, ORIGIN};
use axum::http::{Request, StatusCode};
use inkberry::display::png;
use inkberry::fetch::ical::{Fault, Trial};
use inkberry::fetch::places::Found;
use inkberry::languages::LOCALES;
use inkberry::photos;
use inkberry::plugins::open_beside;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::run::Subject;
use inkberry::themes;
use inkberry::web::auth::{Auth, Phone};
use inkberry::web::live::Live;
use inkberry::web::pages::Visit;
use inkberry::web::pages::form::Form;
use inkberry::web::site::{Links, Saved, State, router};
use inkberry::web::{Connection, Limits, for_phones};
use inkberry_core::app::{Event, Now, Setup};
use inkberry_core::change::{Edit, Refusal};
use inkberry_core::data::{CalendarEvent, Calendars};
use inkberry_core::image::{Frame, Palette};
use inkberry_core::input::{self, Entry};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::Panel;
use inkberry_core::settings::{Calendar, Link, Screen, Settings};
use jiff::Timestamp;
use serde_json::{Value, json};
use tower::ServiceExt;

pub const START: &str = "2026-12-29T07:15:00Z";
const STARTER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/starter");

/// The languages that are offered.
pub fn langs() -> Vec<&'static str> {
    LOCALES.iter().map(|&(lang, _)| lang).collect()
}

/// The addresses of all pages.
pub const ADDRESSES: &[&str] = &[
    "/",
    "/plugins",
    "/plugins/weather",
    "/plugins/weather/place",
    "/plugins/weather/added",
    "/plugins/one",
    "/plugins/add/weather",
    "/plugins/add/weather/place",
    "/plugins/add/card",
    "/schedule",
    "/settings",
    "/settings/problems",
    "/settings/phones",
    "/settings/buttons",
    "/settings/place",
    "/settings/language",
    "/settings/panel",
    "/settings/about",
    "/setup/language",
    "/setup/place",
    "/setup/ready",
    "/setup/done",
];

/// What the pages have asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    Send(Event),
    Change(Edit),
    Draw {
        settings: Option<Box<Settings>>,
        of: Subject,
    },
    /// Comes before its `Draw`, for a picture of one photo or of something that is not sent yet.
    With {
        photo: Option<String>,
        entry: Option<Entry>,
    },
    /// For the screen with this id.
    Enter(String, Entry),
    Upload(String),
    /// The screen and the name of the photo.
    RemovePhoto(String, String),
    /// Text and language.
    Find(String, String),
    /// Language.
    Locate(String),
    /// The names of all phones.
    Phones(Vec<String>),
    Clock(Timestamp),
    /// The folders of the plugins are read again.
    Again,
    Newest,
    SaveAgain,
    /// The address behind a link.
    Try(String),
}

pub struct World {
    pub router: Router,
    pub state: Arc<Mutex<State>>,
    pub live: Arc<Mutex<Live>>,
    pub auth: Arc<Mutex<Auth>>,
    calls: Arc<Mutex<Vec<Call>>>,
    pub now: Arc<Mutex<Now>>,
    /// What comes of the next changes.
    pub saved: Arc<Mutex<Result<Saved, Refusal>>>,
    /// What comes of the next entries.
    pub entered: Arc<Mutex<Result<bool, Refusal>>>,
    /// What comes of the next photos: their name.
    pub uploaded: Arc<Mutex<Result<String, photos::Refusal>>>,
    /// Whether changes are made as the loop makes them, unless `saved` and its neighbours are errors.
    pub is_real: Arc<AtomicBool>,
    pub places: Arc<Mutex<Result<Vec<Found>, String>>>,
    /// Where the board seems to be.
    pub located: Arc<Mutex<Result<Vec<Found>, String>>>,
    /// What is behind every link.
    pub trial: Arc<Mutex<Result<Trial, Fault>>>,
    /// What every plugin looks like.
    pub drawn: Arc<Mutex<Vec<u8>>>,
    /// The token of a phone that is signed in.
    pub token: String,
    /// The first language that the browser wants.
    pub accepts: String,
    /// Whose page sends the request.
    pub origin: String,
    /// The kind of answer that is wanted.
    pub kind: String,
    /// Whether somebody says what the newest version is.
    pub knows_newest: Arc<AtomicBool>,
    /// Whether entries and photos are answered only by what is in `late`.
    pub is_slow: Arc<AtomicBool>,
    pub late: Late,
}

/// Answers that wait. Dropped, they are never given.
pub type Late = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn header(&self, name: HeaderName) -> &str {
        let header = self.headers.get(name);
        header.map_or("", |header| header.to_str().unwrap())
    }

    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }
}

/// The first four screens of the starter's list on a panel with six colours, a fast mode, a light and four buttons.
pub fn setup() -> Setup {
    let list = std::fs::read_to_string(Path::new(STARTER).join("list.toml")).unwrap();
    let mut settings = Settings::parse(&list, &themes::names()).unwrap();
    settings.screens.truncate(4);
    let plugins = plugins().into_iter();
    Setup {
        settings,
        plugins: plugins.map(|(id, plugin)| (id, plugin.manifest)).collect(),
        panel: Panel {
            width: 800,
            height: 480,
            palette: Palette::Spectra6,
            buttons: ["A", "B", "C", "D"].map(str::to_owned).to_vec(),
            normal: Duration::from_secs(19),
            fast: Some(Duration::from_secs(10)),
            min_interval: Duration::from_secs(180),
            light: true,
        },
    }
}

fn plugins() -> BTreeMap<String, inkberry::plugins::Plugin> {
    let ids = ["weather", "card"].into_iter();
    ids.map(|id| (id.to_owned(), open_beside(Path::new(STARTER), id).unwrap()))
        .collect()
}

/// A picture in all six colours.
pub fn picture() -> Vec<u8> {
    png(&Frame {
        width: 6,
        height: 1,
        palette: Palette::Spectra6,
        pixels: vec![0, 1, 2, 3, 4, 5],
    })
}

impl World {
    pub fn new(setup: Setup) -> World {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let now = Arc::new(Mutex::new(Now {
            steady: Duration::ZERO,
            wall: Some(START.parse().unwrap()),
        }));
        let saved = Saved {
            screen: None,
            draws: None,
        };
        let saved = Arc::new(Mutex::new(Ok(saved)));
        let places = Arc::new(Mutex::new(Ok(Vec::new())));
        let located = Arc::new(Mutex::new(Ok(Vec::new())));
        let drawn = Arc::new(Mutex::new(picture()));
        let trial = Arc::new(Mutex::new(Err(Fault::NoAnswer)));
        let mut auth = Auth::new(Vec::new());
        let code = auth.code(Duration::ZERO, true, false);
        let (from, today) = (IpAddr::V4(Ipv4Addr::LOCALHOST), "2026-12-29".parse().ok());
        let token = auth.sign_in(&code, from, "iPhone", None, Duration::ZERO, today);

        let log = |calls: &Arc<Mutex<Vec<Call>>>| {
            let calls = calls.clone();
            move |call| calls.lock().unwrap().push(call)
        };
        let entered = Arc::new(Mutex::new(Ok(true)));
        let uploaded = Arc::new(Mutex::new(Ok("1767000000.png".to_owned())));
        let (enter, upload, remove) = (log(&calls), log(&calls), log(&calls));
        let (send, change, draw) = (log(&calls), log(&calls), log(&calls));
        let (find, phones, clock) = (log(&calls), log(&calls), log(&calls));
        let (locate, here) = (log(&calls), located.clone());
        let drawing = drawn.clone();
        let (tries, behind) = (log(&calls), trial.clone());
        let (again, newest, save) = (log(&calls), log(&calls), log(&calls));
        let knows_newest = Arc::new(AtomicBool::new(true));
        let is_known = knows_newest.clone();
        let newest_answers = Mutex::new(Vec::new());
        let is_slow = Arc::new(AtomicBool::new(false));
        let late = Late::default();
        let later = || {
            let (is_slow, late) = (is_slow.clone(), late.clone());
            move |answer: Box<dyn FnOnce() + Send>| match is_slow.load(Ordering::SeqCst) {
                true => late.lock().unwrap().push(answer),
                false => answer(),
            }
        };
        let (enter_later, upload_later) = (later(), later());
        let (time, result, found) = (now.clone(), saved.clone(), places.clone());
        let state = Arc::new(Mutex::new(State {
            setup: setup.clone(),
            plugins: Arc::new(plugins()),
            problems: Vec::new(),
            door: (Some("192.0.2.10:8080".to_owned()), "inkberry".to_owned()),
            clock: true,
            by_hand: None,
            waits: false,
            refused: Vec::new(),
            panel_name: "Inky Impression 7.3\"".to_owned(),
            calendars: Arc::default(),
            opened: BTreeMap::new(),
            states: BTreeMap::new(),
            photos: BTreeMap::new(),
            due: BTreeMap::new(),
            taken_over: None,
            data: Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-photos"),
        }));
        let is_real = Arc::new(AtomicBool::new(false));
        let (makes, board) = (is_real.clone(), state.clone());
        let (enters, its_state, its_time) = (is_real.clone(), state.clone(), now.clone());
        let its_result = entered.clone();
        let (adds, wall, name) = (is_real.clone(), state.clone(), uploaded.clone());
        let (removes, its_wall) = (is_real.clone(), state.clone());
        let links = Links {
            now: Box::new(move || *time.lock().unwrap()),
            send: Box::new(move |event| send(Call::Send(event))),
            change: Box::new(move |(edit, answer)| {
                change(Call::Change(edit.clone()));
                let mut result = result.lock().unwrap().clone();
                if result.is_ok() && makes.load(Ordering::SeqCst) {
                    let setup = &mut board.lock().unwrap().setup;
                    match edit.apply(setup, &langs(), &themes::names()) {
                        Ok(settings) => setup.settings = settings,
                        Err(refusal) => result = Err(refusal),
                    }
                }
                answer(result);
            }),
            enter: Box::new(move |(id, entry, answer)| {
                enter(Call::Enter(id.clone(), entry.clone()));
                let mut result = its_result.lock().unwrap().clone();
                if result.is_ok() && enters.load(Ordering::SeqCst) {
                    let now = its_time.lock().unwrap().wall.unwrap();
                    let state = &mut *its_state.lock().unwrap();
                    let (screen, manifest) = state.setup.screen(&id).unwrap();
                    let settings = manifest.settings_with(&screen.settings);
                    let its = state.states.entry(id).or_default();
                    let done = input::enter(its, manifest, &settings, entry, now);
                    result = done.and(result);
                }
                enter_later(Box::new(move || answer(result)));
            }),
            upload: Box::new(move |(id, _, answer)| {
                upload(Call::Upload(id.clone()));
                let result = name.lock().unwrap().clone();
                if let Ok(name) = &result
                    && adds.load(Ordering::SeqCst)
                {
                    let photos = &mut wall.lock().unwrap().photos;
                    photos.entry(id).or_default().push(name.clone());
                }
                upload_later(Box::new(move || answer(result)));
            }),
            remove_photo: Box::new(move |(id, name, answer)| {
                remove(Call::RemovePhoto(id.clone(), name.clone()));
                if removes.load(Ordering::SeqCst) {
                    let photos = &mut its_wall.lock().unwrap().photos;
                    photos.entry(id).or_default().retain(|its| *its != name);
                }
                answer(Ok(()));
            }),
            draw: Box::new(move |draft| {
                if draft.photo.is_some() || draft.entry.is_some() {
                    draw(Call::With {
                        photo: draft.photo,
                        entry: draft.entry,
                    });
                }
                draw(Call::Draw {
                    settings: draft.settings,
                    of: draft.of,
                });
                (draft.answer)(Ok(drawing.lock().unwrap().clone()));
            }),
            find: Box::new(move |(text, lang, answer)| {
                find(Call::Find(text, lang));
                answer(found.lock().unwrap().clone());
            }),
            locate: Box::new(move |(lang, answer)| {
                locate(Call::Locate(lang));
                answer(here.lock().unwrap().clone());
            }),
            phones: Box::new(move |all: Vec<Phone>| {
                phones(Call::Phones(
                    all.into_iter().map(|phone| phone.name).collect(),
                ));
            }),
            set_clock: Box::new(move |time| clock(Call::Clock(time))),
            again: Box::new(move |answer| {
                again(Call::Again);
                answer(());
            }),
            newest: Box::new(move |answer| {
                newest(Call::Newest);
                match is_known.load(Ordering::SeqCst) {
                    true => answer("9.0.0".parse().ok()),
                    false => newest_answers.lock().unwrap().push(answer),
                }
            }),
            save_again: Box::new(move || save(Call::SaveAgain)),
            try_link: Box::new(move |(link, answer)| {
                tries(Call::Try(link.url().to_owned()));
                answer(behind.lock().unwrap().clone());
            }),
        };

        let live = Arc::new(Mutex::new(Live::new(setup.panel.clone(), Vec::new())));
        let auth = Arc::new(Mutex::new(auth));
        let router = router(state.clone(), live.clone(), auth.clone(), links);
        World {
            router: for_phones(router, "inkberry", false),
            state,
            live,
            auth,
            calls,
            now,
            saved,
            entered,
            uploaded,
            is_real,
            places,
            located,
            trial,
            drawn,
            token: token.unwrap(),
            accepts: "en".to_owned(),
            origin: "http://192.0.2.10:8080".to_owned(),
            kind: "text/html".to_owned(),
            knows_newest,
            is_slow,
            late,
        }
    }

    /// What a phone sees at this address, without its first `/`: for the words and parts of pages.
    pub fn visit(&self, path: &str) -> Visit {
        let state = self.state.lock().unwrap().clone();
        let live = self.live.lock().unwrap();
        let phones = self.auth.lock().unwrap().phones().to_vec();
        Visit {
            lang: state.setup.settings.language().to_owned(),
            wanted: None,
            state,
            page: live.page.clone(),
            status: live.status.clone(),
            phone: phones.first().cloned(),
            phones,
            code: None,
            now: *self.now.lock().unwrap(),
            path: path.to_owned(),
            address: format!("/{path}"),
            query: Form::default(),
            found: None,
            located: None,
            refused: None,
            carried: None,
            newest: None,
        }
    }

    /// What has been asked for since the last look.
    pub fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }

    pub fn get(&self, address: &str) -> Answer {
        self.ask("GET", address, &format!("inkberry={}", self.token), "")
    }

    /// Sends a form.
    pub fn post(&self, address: &str, form: &str) -> Answer {
        self.ask("POST", address, &format!("inkberry={}", self.token), form)
    }

    pub fn ask(&self, method: &str, address: &str, cookies: &str, body: &str) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(address)
            .header(HOST, "192.0.2.10:8080")
            .header(ORIGIN, &self.origin)
            .header(ACCEPT, &self.kind)
            .header(ACCEPT_LANGUAGE, &self.accepts)
            .header(COOKIE, cookies)
            .body(Body::from(body.to_owned()))
            .unwrap();
        let from = IpAddr::from([192, 0, 2, 20]);
        let to = SocketAddr::from(([192, 0, 2, 10], 8080));
        let connection = MockConnectInfo(Connection::new(from, to, Limits::default()));
        let router = self.router.clone().layer(connection);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let answer = router.oneshot(request).await.unwrap();
            let (parts, body) = answer.into_parts();
            Answer {
                status: parts.status,
                headers: parts.headers,
                body: to_bytes(body, usize::MAX).await.unwrap().to_vec(),
            }
        })
    }
}

/// Plugins that nobody has written, with something to type or to upload.
const MADE_UP: [&str; 3] = [
    r#"
        id = "note"
        api = 0
        name = "Note"
        update = "1d"
        [[input]]
        key = "message"
        type = "text"
        label = "Message"
        takes_over = "at_once"
        [[settings]]
        key = "at_once"
        type = "bool"
        default = true
    "#,
    r#"
        id = "tasks"
        api = 0
        name = "Tasks"
        update = "1d"
        [[input]]
        key = "tasks"
        type = "list"
        label = "Tasks"
    "#,
    r#"
        id = "photos"
        api = 0
        name = "Photos"
        update = "1d"
        uses = ["photos"]
    "#,
];

/// The board has Note, Tasks and Photos beside the usual ones. Photos has two, and nothing is typed
/// yet. The photos lie in an empty folder for this test.
pub fn with_inputs(test: &str) -> World {
    let world = World::new(setup());
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("site-{test}"));
    let _ = std::fs::remove_dir_all(&data); // an error means that there was none
    let mut state = world.state.lock().unwrap();
    for manifest in MADE_UP {
        let mut plugin = state.plugins["card"].clone();
        plugin.manifest = Manifest::parse(manifest).unwrap();
        let id = plugin.manifest.id.clone();
        let manifest = plugin.manifest.clone();
        state.setup.plugins.insert(id.clone(), manifest);
        Arc::make_mut(&mut state.plugins).insert(id.clone(), plugin);
        state.setup.settings.screens.push(Screen {
            id: id.clone(),
            plugin: id,
            ..Screen::default()
        });
    }
    let names = ["1767000000.png", "1767000001.png"].map(str::to_owned);
    state.photos.insert("photos".to_owned(), names.to_vec());
    state.data = data;
    drop(state);
    world
}

pub const FAMILY: &str = "https://calendar.google.com/calendar/ical/x/private-family/basic.ics";
pub const WORK: &str = "https://outlook.live.com/owa/calendar/secret-work/calendar.ics";
pub const CLUB: &str = "https://club.example/feeds/secret-club.ics";

/// An event of an hour in Berlin; without a time it lasts for the whole day.
pub fn event(calendar: &str, title: &str, day: &str, time: Option<&str>) -> CalendarEvent {
    let start = time.map(|time| format!("{day}T{time}:00+01:00").parse().unwrap());
    CalendarEvent {
        calendar: calendar.to_owned(),
        title: title.to_owned(),
        location: None,
        first: day.parse().unwrap(),
        last: day.parse().unwrap(),
        start,
        end: start.map(|start: jiff::Timestamp| start + Duration::from_secs(3600)),
    }
}

/// What is behind a link: six events, of which a page shows five.
pub fn trial(name: Option<&str>) -> Trial {
    let days = [
        ("Training", "2026-12-29", Some("17:00")),
        ("Match", "2026-12-30", Some("11:00")),
        ("", "2027-01-05", Some("17:00")),
        ("Fair", "2027-01-09", None),
        ("Trip", "2027-03-01", Some("08:00")),
        ("Sixth", "2027-03-02", Some("08:00")),
    ];
    let events = days.map(|(title, day, time)| event("", title, day, time));
    Trial {
        name: name.map(str::to_owned),
        events: events.to_vec(),
        last: None,
    }
}

pub fn screen(plugin: &str, calendars: Value) -> Screen {
    let settings = json!({ "calendar": calendars, "trips": calendars });
    let mut settings: inkberry_core::Map = serde_json::from_value(settings).unwrap();
    settings.retain(|key, _| (key == "trips") == (plugin == "ferries"));
    Screen {
        id: plugin.to_owned(),
        plugin: plugin.to_owned(),
        settings,
        ..Screen::default()
    }
}

/// Weather; Calendar, which shows all; and Today, which shows only Family. Family is on, and Work
/// has not opened since yesterday. Changes are made as the loop makes them.
pub fn with_calendars() -> World {
    let world = World::new(setup());
    world.is_real.store(true, Ordering::SeqCst);
    let mut state = world.state.lock().unwrap();
    for id in ["calendar", "today"] {
        let plugin = open_beside(Path::new(""), id).unwrap();
        let manifest = plugin.manifest.clone();
        state.setup.plugins.insert(id.to_owned(), manifest);
        Arc::make_mut(&mut state.plugins).insert(id.to_owned(), plugin);
    }
    let calendar = |name: &str, link| Calendar {
        name: name.to_owned(),
        link: Link::new(link).unwrap(),
    };
    let settings = &mut state.setup.settings;
    settings.calendars = vec![calendar("Family", FAMILY), calendar("Work", WORK)];
    settings.screens.truncate(1);
    settings.screens.push(screen("calendar", json!([])));
    settings.screens.push(screen("today", json!(["Family"])));
    let family = vec![
        event("Family", "Over", "2026-12-29", Some("06:00")),
        event("Family", "Dentist", "2026-12-29", Some("10:00")),
        event("Family", "New Year", "2027-01-01", None),
    ];
    let work = vec![event("Work", "Meeting", "2026-12-30", Some("09:30"))];
    state.calendars = Arc::new(Calendars::new(vec![
        ("Family".to_owned(), Some(family)),
        ("Work".to_owned(), Some(work)),
    ]));
    let seven = "2026-12-29T07:00:00Z".parse().unwrap();
    state.opened = [("Family".to_owned(), seven)].into();
    state.problems = vec![broken("Work", Kind::Gone)];
    drop(state);
    world
}

pub fn broken(name: &str, kind: Kind) -> Problem {
    Problem {
        topic: Topic::Calendar(name.to_owned()),
        cause: Cause::new(kind, "in English"),
        since: Some("2026-12-28T20:40:00Z".parse().unwrap()),
        kept: None,
    }
}
