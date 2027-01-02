#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::connect_info::MockConnectInfo;
use axum::http::header::{
    ACCEPT, ACCEPT_LANGUAGE, CONTENT_TYPE, COOKIE, HOST, HeaderMap, HeaderName, LOCATION, ORIGIN,
    REFERER,
};
use axum::http::{Request, StatusCode};
use inkberry::display::png;
use inkberry::fetch::caldav::{self, Unfound};
use inkberry::fetch::holidays::Region;
use inkberry::fetch::ical::{Fault, Trial};
use inkberry::fetch::places::Found;
use inkberry::languages::LOCALES;
use inkberry::others::disk::Aside;
use inkberry::others::{self, Follow, From, Host, Offer, Place, Repo, Source, Staged, Wanted};
use inkberry::photos;
use inkberry::plugins::{Plugin, Plugins, open_beside};
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::run::{Subject, Word};
use inkberry::system::System;
use inkberry::themes;
use inkberry::web::auth::{Auth, Phone};
use inkberry::web::live::Live;
use inkberry::web::pages::Visit;
use inkberry::web::pages::form::Form;
use inkberry::web::site::{Links, Saved, State, router};
use inkberry::web::{Connection, Limits, for_phones};
use inkberry_core::app::{Command, Done, Event, Now, Obstacle, Page, Setup};
use inkberry_core::change::{Edit, Refusal};
use inkberry_core::data::{CalendarEvent, Calendars};
use inkberry_core::image::{Edge, Frame, Palette};
use inkberry_core::input::{self, Entry};
use inkberry_core::manifest::{Category, Manifest};
use inkberry_core::panel::Panel;
use inkberry_core::rights::Rights;
use inkberry_core::settings::{self, Account, Calendar, Link, Screen, Settings};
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
    "/setup/hangs",
    "/setup/ready",
    "/setup/done",
    "/install",
    "/catalog",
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
    Ask(Command),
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
    /// With its password, which nothing else prints.
    SignIn(Account, String),
    /// A link, `listed ID`, `newer ID`, or `file NAME` with what is in it.
    Check(String),
    /// The place of an offer.
    DrawOffer(usize),
    /// The id of a plugin by somebody else.
    Install(String, others::Seen),
    Uninstall(String),
    Look(others::Look),
    ListPicture(String),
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
    /// Whether the panel draws after entries and photos for which it is to do so. None: nobody says it.
    pub draws: Arc<Mutex<Option<bool>>>,
    /// What comes of the next commands of programs.
    pub done: Arc<Mutex<Result<Done, Obstacle>>>,
    /// What comes of the next photos: their name.
    pub uploaded: Arc<Mutex<Result<String, photos::Refusal>>>,
    /// Whether changes are made as the loop makes them, unless `saved` and its neighbours are errors.
    pub is_real: Arc<AtomicBool>,
    pub places: Arc<Mutex<Result<Vec<Found>, String>>>,
    /// Where the board seems to be.
    pub located: Arc<Mutex<Result<Vec<Found>, String>>>,
    /// What a sign-in finds.
    pub server: Arc<Mutex<Result<caldav::Listed, Unfound>>>,
    /// What is behind every link.
    pub trial: Arc<Mutex<Result<Trial, Fault>>>,
    /// What every plugin looks like.
    pub drawn: Arc<Mutex<Vec<u8>>>,
    /// What is behind the next link to a plugin, or in its file.
    pub offers: Arc<Mutex<Result<Vec<Offered>, others::Fault>>>,
    /// What comes of drawing the next offers, and of installing and deleting. No picture: false.
    pub offer_drawn: Arc<Mutex<Result<bool, others::Fault>>>,
    pub installed: Arc<Mutex<Result<(), others::Fault>>>,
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
    /// Whether changes, entries, commands of programs, photos, checks and looks are answered only by what is in `late`.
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

    /// Where it leads.
    pub fn next(&self) -> &str {
        assert_eq!(self.status, StatusCode::SEE_OTHER, "{}", self.text());
        self.header(LOCATION)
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
        plugins: plugins
            .map(|(id, plugin)| (id, plugin.manifest.clone()))
            .collect(),
        panel: Panel {
            width: 800,
            height: 480,
            edge: Edge::default(),
            dot_um: 199,
            most_margin: 15,
            palette: Palette::Spectra6,
            buttons: ["A", "B", "C", "D"].map(str::to_owned).to_vec(),
            normal: Duration::from_secs(19),
            fast: Some(Duration::from_secs(10)),
            min_interval: Duration::from_secs(180),
            light: true,
        },
    }
}

fn plugins() -> Plugins {
    let ids = ["weather", "card"].into_iter();
    let open = |id| Arc::new(open_beside(Path::new(STARTER), id).unwrap());
    ids.map(|id| (id.to_owned(), open(id))).collect()
}

/// A plugin by somebody else, or why it cannot be one, and where it comes from.
pub type Offered = (Result<Arc<Plugin>, others::Fault>, Source);

/// The plugin of a manifest that no folder has, with its texts by language.
pub fn plugin(manifest: &str, texts: &[(&str, &str)]) -> Plugin {
    let texts = texts.iter();
    Plugin {
        manifest: Manifest::parse(manifest)
            .map(Arc::new)
            .unwrap_or_else(|error| panic!("{error}: {manifest}")),
        texts: texts
            .map(|(lang, json)| (lang.to_string(), json.to_string()))
            .collect(),
        ..open_beside(Path::new(STARTER), "card").unwrap()
    }
}

/// Asks one site for what stands in two of its settings.
pub const RATES: &str = r#"
id = "rates"
api = 1
name = "t:name"
about = "t:about"
version = "1.2.0"
author = "Mila Brandt"
update = "6h"

[[settings]]
key = "base"
label = "t:base"
type = "text"
default = "EUR"

[[settings]]
key = "quotes"
label = "t:quotes"
type = "text"
default = "USD"

[[sources]]
name = "rates"
url = "https://api.frankfurter.dev/v1/latest?base={{base}}&symbols={{quotes}}"
format = "json"
every = "6h"
"#;
pub const RATES_TEXTS: &[(&str, &str)] = &[
    (
        "en",
        r#"{ "name": "Rates", "about": "What your money costs in other currencies.",
             "base": "One unit of", "quotes": "Costs in, with commas" }"#,
    ),
    (
        "ru",
        r#"{ "name": "Курсы", "about": "Сколько стоят деньги в других валютах.",
             "base": "Единица", "quotes": "Стоит, через запятую" }"#,
    ),
];
pub const RATES_PLACE: &str = "github.com/mila-example/inkberry-rates";

/// `place`: with its host, like `RATES_PLACE`.
pub fn from_link(place: &str, sha256: &str) -> Source {
    let (host, path) = place.split_once('/').unwrap();
    let host = Host::ALL.into_iter().find(|its| its.name() == host);
    Source {
        format: 1,
        sha256: sha256.to_owned(),
        date: Some("2026-12-14".parse().unwrap()),
        listed: false,
        from: From::Link {
            place: Place {
                repo: Repo {
                    host: host.unwrap(),
                    path: path.to_owned(),
                },
                follow: Follow::Head,
                folder: String::new(),
            },
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        },
    }
}

pub fn from_file(name: &str, sha256: &str) -> Source {
    let name = name.to_owned();
    Source {
        from: From::File { name },
        ..from_link(RATES_PLACE, sha256)
    }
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

/// As the loop does it. None: it does not know.
fn tell(drawn: Option<Word>, draws: Option<bool>) {
    if let (Some(drawn), Some(draws)) = (drawn, draws) {
        drawn(draws);
    }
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
        let server = Arc::new(Mutex::new(Ok(caldav::Listed {
            calendars: Vec::new(),
            is_all: true,
        })));
        let mut auth = Auth::new(Vec::new());
        let code = auth.code(Duration::ZERO, true, false);
        let (from, today) = (IpAddr::V4(Ipv4Addr::LOCALHOST), "2026-12-29".parse().ok());
        let token = auth.sign_in(&code, from, "iPhone", None, Duration::ZERO, today);

        let log = |calls: &Arc<Mutex<Vec<Call>>>| {
            let calls = calls.clone();
            move |call| calls.lock().unwrap().push(call)
        };
        let entered = Arc::new(Mutex::new(Ok(true)));
        let draws = Arc::new(Mutex::new(Some(true)));
        let (draws_entry, draws_photo) = (draws.clone(), draws.clone());
        let draws_removal = draws.clone();
        let done = Arc::new(Mutex::new(Ok(Done {
            page: Page::Screen("weather".to_owned()),
            draws: true,
            stays: Some(Some(Duration::from_millis(599_800))),
        })));
        let (asks, comes_of_it) = (log(&calls), done.clone());
        let uploaded = Arc::new(Mutex::new(Ok("1767000000.png".to_owned())));
        let (enter, upload, remove) = (log(&calls), log(&calls), log(&calls));
        let (send, change, draw) = (log(&calls), log(&calls), log(&calls));
        let (find, phones, clock) = (log(&calls), log(&calls), log(&calls));
        let (locate, here) = (log(&calls), located.clone());
        let drawing = drawn.clone();
        let (tries, behind) = (log(&calls), trial.clone());
        let (signs, at_server) = (log(&calls), server.clone());
        let (again, newest, save) = (log(&calls), log(&calls), log(&calls));
        let knows_newest = Arc::new(AtomicBool::new(true));
        let is_known = knows_newest.clone();
        let newest_answers = Mutex::new(Vec::new());
        let is_slow = Arc::new(AtomicBool::new(false));
        let late = Late::default();
        let rates = Arc::new(plugin(RATES, RATES_TEXTS));
        let offers = Ok(vec![(Ok(rates), from_link(RATES_PLACE, "1a"))]);
        let offers = Arc::new(Mutex::new(offers));
        let offer_drawn = Arc::new(Mutex::new(Ok(true)));
        let installed = Arc::new(Mutex::new(Ok(())));
        let later = || {
            let (is_slow, late) = (is_slow.clone(), late.clone());
            move |answer: Box<dyn FnOnce() + Send>| match is_slow.load(Ordering::SeqCst) {
                true => late.lock().unwrap().push(answer),
                false => answer(),
            }
        };
        let (enter_later, upload_later, ask_later) = (later(), later(), later());
        let (check_later, look_later, change_later) = (later(), later(), later());
        let (time, result, found) = (now.clone(), saved.clone(), places.clone());
        let state = Arc::new(Mutex::new(State {
            setup: setup.clone(),
            plugins: Arc::new(plugins()),
            sources: BTreeMap::new(),
            news: Arc::default(),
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
            resting: BTreeSet::new(),
            taken_over: None,
            data: Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-photos"),
            system: None,
        }));
        let is_real = Arc::new(AtomicBool::new(false));
        let (makes, board) = (is_real.clone(), state.clone());
        let (enters, its_state, its_time) = (is_real.clone(), state.clone(), now.clone());
        let its_result = entered.clone();
        let (adds, wall, name) = (is_real.clone(), state.clone(), uploaded.clone());
        let (removes, its_wall) = (is_real.clone(), state.clone());
        let (check, draw_offer, list_picture) = (log(&calls), log(&calls), log(&calls));
        let (put, take, look) = (log(&calls), log(&calls), log(&calls));
        let (behind_it, looks_like, list_drawn) =
            (offers.clone(), offer_drawn.clone(), drawn.clone());
        let (offer_picture, its_folder) = (drawn.clone(), state.clone());
        let (comes, goes) = (installed.clone(), installed.clone());
        let (puts, takes) = (is_real.clone(), is_real.clone());
        let (with_it, without_it) = (state.clone(), state.clone());
        let links = Links {
            now: Box::new(move || *time.lock().unwrap()),
            send: Box::new(move |event| send(Call::Send(event))),
            change: Box::new(move |(edits, drawn, answer)| {
                let mut result = result.lock().unwrap().clone();
                for edit in &edits {
                    change(Call::Change(edit.clone()));
                }
                if result.is_ok() && makes.load(Ordering::SeqCst) {
                    let setup = &mut board.lock().unwrap().setup;
                    let made = edits.into_iter().try_fold(setup.clone(), |mut made, edit| {
                        made.settings = edit.apply(&made, &langs(), &themes::names())?;
                        Ok(made)
                    });
                    match made {
                        Ok(made) => {
                            let old = mem::replace(&mut setup.settings, made.settings).screens;
                            let mut ids = setup.settings.screens.iter().map(|its| &its.id);
                            let new = ids.find(|id| old.iter().all(|its| its.id != **id)).cloned();
                            result = result.map(|saved| Saved {
                                screen: saved.screen.or(new),
                                ..saved
                            });
                        }
                        Err(refusal) => result = Err(refusal),
                    }
                }
                let draws = result.as_ref().ok().and_then(|saved| saved.draws);
                change_later(Box::new(move || {
                    answer(result);
                    tell(drawn, draws);
                }));
            }),
            enter: Box::new(move |(id, entry, drawn, answer)| {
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
                let draws = *draws_entry.lock().unwrap();
                let draws = draws.filter(|_| result == Ok(true));
                enter_later(Box::new(move || {
                    answer(result);
                    tell(drawn, draws);
                }));
            }),
            ask: Box::new(move |(command, answer)| {
                asks(Call::Ask(command));
                let result = comes_of_it.lock().unwrap().clone();
                ask_later(Box::new(move || answer(result)));
            }),
            upload: Box::new(move |(id, _, drawn, answer)| {
                upload(Call::Upload(id.clone()));
                let result = name.lock().unwrap().clone();
                if let Ok(name) = &result
                    && adds.load(Ordering::SeqCst)
                {
                    let photos = &mut wall.lock().unwrap().photos;
                    photos.entry(id).or_default().push(name.clone());
                }
                let draws = draws_photo.lock().unwrap().filter(|_| result.is_ok());
                upload_later(Box::new(move || {
                    answer(result);
                    tell(drawn, draws);
                }));
            }),
            remove_photo: Box::new(move |(id, name, drawn, answer)| {
                remove(Call::RemovePhoto(id.clone(), name.clone()));
                if removes.load(Ordering::SeqCst) {
                    let photos = &mut its_wall.lock().unwrap().photos;
                    photos.entry(id).or_default().retain(|its| *its != name);
                }
                answer(Ok(()));
                tell(drawn, *draws_removal.lock().unwrap());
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
            try_calendar: Box::new(move |(source, answer)| {
                tries(Call::Try(match source {
                    settings::Source::Link(link) => link.url().to_owned(),
                    other => format!("{other:?}"),
                }));
                answer(behind.lock().unwrap().clone());
            }),
            find_calendars: Box::new(move |(account, answer)| {
                let password = account.password.reveal().to_owned();
                signs(Call::SignIn(account, password));
                answer(at_server.lock().unwrap().clone());
            }),
            regions: Box::new(|(country, answer)| {
                answer(Ok(match &*country {
                    "DE" => vec![Region {
                        code: Some("DE-BY".to_owned()),
                        group: None,
                        name: "Bavaria".to_owned(),
                    }],
                    // Only its schools differ.
                    "NL" => vec![Region {
                        code: None,
                        group: Some("NL-NO".to_owned()),
                        name: "North".to_owned(),
                    }],
                    _ => Vec::new(),
                }));
            }),
            check_plugin: Box::new(move |(wanted, answer)| {
                check(Call::Check(match wanted {
                    Wanted::Link(link) => link,
                    Wanted::Listed(id) => format!("listed {id}"),
                    Wanted::Newer(id) => format!("newer {id}"),
                    Wanted::File { name, aside } => {
                        let content = std::fs::read(aside.archive()).unwrap();
                        format!("file {name}: {}", String::from_utf8_lossy(&content))
                    }
                }));
                let staged = behind_it.lock().unwrap().clone().map(|offers| {
                    let plugins = its_folder.lock().unwrap().data.join("plugins");
                    let aside = Aside::new(&plugins).unwrap();
                    let folder = aside.folder().to_owned();
                    let offers = offers.into_iter().enumerate();
                    let offers = offers.map(|(place, (plugin, source))| Offer {
                        plugin,
                        folder: folder.join(place.to_string()),
                        source,
                        picture: OnceLock::new(),
                    });
                    Staged::new(aside, offers.collect())
                });
                check_later(Box::new(move || answer(staged)));
            }),
            draw_offer: Box::new(move |(staged, offer, answer)| {
                draw_offer(Call::DrawOffer(offer));
                let picture = offer_picture.lock().unwrap().clone();
                let has_one = looks_like.lock().unwrap().clone();
                let drawn = has_one.map(|has_one| has_one.then(|| picture.into()));
                answer(staged.offers[offer].picture.get_or_init(|| drawn).clone());
            }),
            install: Box::new(move |(staged, offer, seen, answer)| {
                let offer = &staged.offers[offer];
                let plugin = offer.plugin.clone().unwrap();
                let id = plugin.manifest.id.clone();
                put(Call::Install(id.clone(), seen));
                let result = comes.lock().unwrap().clone();
                if result.is_ok() && puts.load(Ordering::SeqCst) {
                    let state = &mut *with_it.lock().unwrap();
                    let manifest = plugin.manifest.clone();
                    state.setup.plugins.insert(id.clone(), manifest);
                    Arc::make_mut(&mut state.plugins).insert(id.clone(), plugin);
                    state.sources.insert(id, Some(offer.source.clone()));
                }
                answer(result);
            }),
            uninstall: Box::new(move |(id, answer)| {
                take(Call::Uninstall(id.clone()));
                let result = goes.lock().unwrap().clone();
                if result.is_ok() && takes.load(Ordering::SeqCst) {
                    let state = &mut *without_it.lock().unwrap();
                    state.setup.settings.screens.retain(|its| its.plugin != id);
                    state.setup.plugins.remove(&id);
                    Arc::make_mut(&mut state.plugins).remove(&id);
                    state.refused.retain(|its| its.id != id);
                    state.sources.remove(&id);
                }
                answer(result);
            }),
            look: Box::new(move |(what, answer)| {
                look(Call::Look(what));
                look_later(Box::new(move || answer(())));
            }),
            list_picture: Box::new(move |(name, answer)| {
                list_picture(Call::ListPicture(name.clone()));
                let folder = std::env::var_os("LIST").map(PathBuf::from);
                let drawn = match folder {
                    Some(folder) => fs::read(folder.join("pictures").join(name)).unwrap(),
                    None => list_drawn.lock().unwrap().clone(),
                };
                answer(Some(drawn.into()));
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
            draws,
            done,
            uploaded,
            is_real,
            places,
            located,
            server,
            trial,
            drawn,
            offers,
            offer_drawn,
            installed,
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
            check: None,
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

    /// Sends a file as a browser does.
    pub fn send_file(&self, name: &str, content: &str) -> Answer {
        self.send_file_to("/install/file", name, content)
    }

    pub fn send_file_to(&self, address: &str, name: &str, content: &str) -> Answer {
        let body = format!(
            "--edge\r\nContent-Disposition: form-data; name=\"archive\"; filename=\"{name}\"\r\n\
             Content-Type: application/zip\r\n\r\n{content}\r\n--edge--\r\n"
        );
        let kind = "multipart/form-data; boundary=edge";
        let cookies = format!("inkberry={}", self.token);
        self.ask_with("POST", address, &cookies, kind, &body)
    }

    pub fn ask(&self, method: &str, address: &str, cookies: &str, body: &str) -> Answer {
        self.ask_with(method, address, cookies, "text/plain", body)
    }

    fn ask_with(
        &self,
        method: &str,
        address: &str,
        cookies: &str,
        kind: &str,
        body: &str,
    ) -> Answer {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(self.answer(method, address, cookies, kind, body))
    }

    /// Like `ask`, in a runtime that goes on.
    pub async fn send(&self, method: &str, address: &str, body: &str) -> Answer {
        let cookies = format!("inkberry={}", self.token);
        self.answer(method, address, &cookies, "text/plain", body)
            .await
    }

    /// Sends the file of a calendar as a browser does, in a runtime that goes on.
    pub async fn send_calendar(&self, address: &str, content: &str) -> Answer {
        let body = format!(
            "--edge\r\nContent-Disposition: form-data; name=\"calendar\"; filename=\"club.ics\"\r\n\r\n\
             {content}\r\n--edge--\r\n"
        );
        let kind = "multipart/form-data; boundary=edge";
        let cookies = format!("inkberry={}", self.token);
        self.answer("POST", address, &cookies, kind, &body).await
    }

    async fn answer(
        &self,
        method: &str,
        address: &str,
        cookies: &str,
        kind: &str,
        body: &str,
    ) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(address)
            .header(HOST, "192.0.2.10:8080")
            .header(ORIGIN, &self.origin)
            .header(REFERER, format!("{}/", self.origin))
            .header(ACCEPT, &self.kind)
            .header(ACCEPT_LANGUAGE, &self.accepts)
            .header(COOKIE, cookies)
            .header(CONTENT_TYPE, kind)
            .body(Body::from(body.to_owned()))
            .unwrap();
        let from = IpAddr::from([192, 0, 2, 20]);
        let to = SocketAddr::from(([192, 0, 2, 10], 8080));
        let connection = MockConnectInfo(Connection::new(from, to, Limits::default()));
        let router = self.router.clone().layer(connection);
        let answer = router.oneshot(request).await.unwrap();
        let (parts, body) = answer.into_parts();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body: to_bytes(body, usize::MAX).await.unwrap().to_vec(),
        }
    }
}

/// Lets the pages switch the board off. Gives the folder for the wishes and the file for the word of
/// root.
pub fn with_system(world: &World) -> (PathBuf, PathBuf) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::SeqCst);
    let name = format!("system-{}-{number}", env!("CARGO_CRATE_NAME"));
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder); // an error means that there was none
    let (wishes, word) = (folder.join("wishes"), folder.join("word"));
    std::fs::create_dir_all(&wishes).unwrap();
    world.state.lock().unwrap().system = Some(System::new(wishes.clone(), word.clone()));
    (wishes, word)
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
        let mut plugin = (*state.plugins["card"]).clone();
        plugin.manifest = Arc::new(Manifest::parse(manifest).unwrap());
        let id = plugin.manifest.id.clone();
        let manifest = plugin.manifest.clone();
        state.setup.plugins.insert(id.clone(), manifest);
        Arc::make_mut(&mut state.plugins).insert(id.clone(), Arc::new(plugin));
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
        Arc::make_mut(&mut state.plugins).insert(id.to_owned(), Arc::new(plugin));
    }
    let calendar = |name: &str, link| Calendar {
        name: name.to_owned(),
        source: settings::Source::Link(Link::new(link).unwrap()),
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

/// The program runs without its panel.
pub fn lose_panel(world: &World, kind: Kind) {
    world.state.lock().unwrap().problems = vec![Problem {
        topic: Topic::Panel,
        cause: Cause::new(kind, "pin 8 is in use"),
        since: Some("2026-12-28T20:40:00Z".parse().unwrap()),
        kept: None,
    }];
}

/// Which plugins the list has: this many, called `Plugin 1` and so on.
pub fn listed(count: usize) -> Vec<others::Entry> {
    let words = |text: String| [("en".to_owned(), text)].into();
    let entry = |number| others::Entry {
        id: format!("plugin-{number}"),
        category: Category::ALL[number % 3],
        place: match from_link(&format!("github.com/ana-example/plugin-{number}"), "").from {
            From::Link { place, .. } => place,
            From::File { .. } => unreachable!("it is a link"),
        },
        commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        sha256: format!("a{number}"),
        version: "1.0.0".parse().unwrap(),
        author: "Ana Ferreira".to_owned(),
        name: words(format!("Plugin {number}")),
        about: words(format!("What number {number} shows.")),
        may: Rights::default(),
        key: None,
        picture: format!("plugin-{number}.png"),
    };
    (1..=count).map(entry).collect()
}

/// Gives the board a plugin by somebody else, and a screen with it.
pub fn have(world: &World, plugin: Plugin, source: Option<Source>) {
    let state = &mut *world.state.lock().unwrap();
    let id = plugin.manifest.id.clone();
    let manifest = plugin.manifest.clone();
    state.setup.plugins.insert(id.clone(), manifest);
    Arc::make_mut(&mut state.plugins).insert(id.clone(), Arc::new(plugin));
    state.sources.insert(id.clone(), source);
    state.setup.settings.screens.push(Screen {
        id: id.clone(),
        plugin: id,
        ..Screen::default()
    });
}

/// A page as text, with the slashes that the templates write as codes.
pub fn page(answer: &Answer) -> String {
    answer.text().replace("&#x2f;", "/")
}

/// The words of a page, without its tags.
pub fn words(html: &str) -> String {
    let html = html.split("<script type=").next().unwrap();
    let (before, html) = html.split_once('<').unwrap_or((html, ""));
    let parts = html.split('<').map(|part| match part.split_once('>') {
        Some((_, words)) => words,
        None => "",
    });
    let parts = [before].into_iter().chain(parts);
    plain(&parts.collect::<Vec<_>>().join(""))
}

/// What stands between two pieces of a page.
pub fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let rest = html.split_once(from);
    let (_, rest) = rest.unwrap_or_else(|| panic!("no {from} in {html}"));
    let (part, _) = rest
        .split_once(to)
        .unwrap_or_else(|| panic!("no {to} in {rest}"));
    part
}

pub fn plain(html: &str) -> String {
    let pairs = [
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&#x2f;", "/"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let pairs = pairs.into_iter();
    pairs.fold(html.to_owned(), |text, (code, letter)| {
        text.replace(code, letter)
    })
}

pub fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    Some(plain(rest.split_once('"')?.0))
}

/// What a browser would send if one pressed the first button of this form.
pub fn sent(html: &str, form: &str) -> Vec<(String, String)> {
    let start = html.split_once(form).unwrap_or_else(|| panic!("no {form}"));
    let body = start.1.split("</form>").next().unwrap();
    let mut fields = Vec::new();
    let mut select = String::new();
    for tag in body.split('<').filter_map(|tag| tag.split('>').next()) {
        let name = attribute(tag, "name").unwrap_or_default();
        let value = attribute(tag, "value").unwrap_or_default();
        let is = |word: &str| tag.split(' ').any(|part| part == word);
        match tag.split(' ').next().unwrap() {
            "input" => {
                let is_box = tag.contains("\"radio\"") || tag.contains("\"checkbox\"");
                if !name.is_empty() && (!is_box || is("checked")) {
                    fields.push((name, value));
                }
            }
            "select" => select = name,
            "option" if is("selected") => fields.push((select.clone(), value)),
            _ => {}
        }
    }
    fields
}

pub const EDIT: &str = "id=\"edit\"";

pub fn encoded(fields: &[(String, String)]) -> String {
    let mut text = form_urlencoded::Serializer::new(String::new());
    text.extend_pairs(fields).finish()
}

pub fn with(fields: &[(String, String)], changes: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut fields = fields.to_vec();
    fields.retain(|(name, _)| changes.iter().all(|(change, _)| name != change));
    let changes = changes.iter();
    fields.extend(changes.map(|(name, value)| (name.to_string(), value.to_string())));
    fields
}

/// What a program gets.
pub fn json(answer: &Answer) -> Value {
    assert_eq!(
        answer.header(CONTENT_TYPE),
        "application/json",
        "{}",
        answer.text()
    );
    serde_json::from_slice(&answer.body).unwrap()
}

/// Its text has to say something, and may be any.
pub fn expect_error(answer: &Answer, status: u16, error: &str) -> String {
    let body = json(answer);
    assert_eq!(answer.status.as_u16(), status, "{body}");
    assert_eq!(body["error"], error, "{body}");
    let text = body["text"].as_str().unwrap();
    assert!(text.ends_with('.'), "{text}");
    text.to_owned()
}
