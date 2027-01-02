//! Everything on a board together: panel, buttons, light, folder and log.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use std::{env, fs, io, mem};

use axum::Router;
use axum::body::Bytes;
use inkberry_core::Map;
use inkberry_core::app::{Blink, Event, Now, Setup};
use inkberry_core::image::{Edge, Frame};
use inkberry_core::job::{JobError, JobRequest, Output, PluginEvent, PluginText, Surface};
use inkberry_core::panel::{Description, Plan, eeprom_number, known};
use inkberry_core::settings::{Account, Document, Settings, Source};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP};
use signal_hook::iterator::Signals;

use crate::display::{Display, UNPLUGGED, Unplugged, Wires, carry_out};
use crate::fetch::calendars;
use crate::fetch::holidays::{self, Known};
use crate::fetch::ical::Fault;
use crate::fetch::{Fetch, caldav, places, whereabouts};
use crate::job::{own_program, run_job};
use crate::keeper::{Keeper, Order, all, manifests, titles};
use crate::light::{self, Signal};
use crate::others::{self, Around, Look, Offer, Wanted, catalog, disk, look};
use crate::photos::{MOST_PIXELS, Photos};
use crate::plugins::{self, Refused, cut};
use crate::problems::{self, Cause, Kind, Topic};
use crate::release::{PLUGINS, PROJECT, newest, own_version};
use crate::run::{self, Message, Outside, Report, Workshop};
use crate::store::{Store, Told};
use crate::system::System;
use crate::themes::THEMES;
use crate::web::auth::Auth;
use crate::web::live::{self, Input, Live, Mirror, lock, panel_alone};
use crate::web::site::{self, Answer, Drawing, Links, State};
use crate::web::{Limits, for_phones, for_this_computer, serve};

/// The most letters of a problem in the log.
const LONGEST_LINE: usize = 300;

/// Takes a line of the log.
pub type Write = Box<dyn FnMut(&str) + Send>;

/// What a board brings, and what tests replace.
pub struct Board {
    pub description: Description,
    /// What shows the pictures, or why there is nothing. Then `description` is the panel that is
    /// expected.
    pub display: Result<Box<dyn Display>, Missing>,
    pub light: Option<SetLight>,
    pub fetch: Arc<dyn Fetch>,
    pub clock: Clock,
    /// Makes the pictures: Inkberry itself.
    pub program: PathBuf,
    /// Where phones reach the pages, or why they cannot.
    pub listener: Result<TcpListener, String>,
    /// The board's name in the home network.
    pub name: String,
    /// Its address there, if it has one.
    pub address: Box<dyn FnMut() -> Option<Ipv4Addr> + Send>,
    /// Another one each time that the board is switched on. None: nobody knows.
    pub boot: Option<String>,
    /// For the page with the panel alone, on this computer.
    pub alone: Option<TcpListener>,
    /// If the board can be switched off from the pages.
    pub system: Option<System>,
    pub log: Write,
}

/// Switches the light of the panel.
pub type SetLight = Box<dyn FnMut(bool) + Send>;

/// A panel that is not there, is not known, or cannot be opened.
pub struct Missing {
    pub cause: Cause,
    /// Whether the panel is there now. It changes nothing on the wires.
    pub look: Box<dyn FnMut() -> Result<(), Cause> + Send>,
    /// Until the first look, and between the others.
    pub first: Duration,
    pub every: Duration,
}

/// Between two looks for a panel that is missing.
const LOOK_EVERY: Duration = Duration::from_secs(10);
/// Before the first look if the last one has found the panel, but the new start has not opened it.
/// Otherwise the pages would vanish every few seconds.
const LOOK_LATER: Duration = Duration::from_secs(60);

impl Missing {
    pub fn new(
        cause: Cause,
        look: impl FnMut() -> Result<(), Cause> + Send + 'static,
        is_started_anew: bool,
    ) -> Missing {
        Missing {
            cause,
            look: Box::new(look),
            first: match is_started_anew {
                true => LOOK_LATER,
                false => LOOK_EVERY,
            },
            every: LOOK_EVERY,
        }
    }

    /// Looks until the panel is there, which ends the loop, or until the loop has ended.
    fn look(mut self, shared: &Shared, sender: &Sender<Message>, ended: &Receiver<()>) -> End {
        let mut pause = self.first;
        while ended.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
            pause = self.every;
            match (self.look)() {
                Ok(()) => {
                    shared.log.line("the panel is there, Inkberry starts anew");
                    let _ = sender.send(Message::Stop); // the loop may have ended
                    return End::Found;
                }
                Err(cause) if cause != self.cause => {
                    self.cause = cause;
                    self.tell(shared);
                }
                Err(_) => {}
            }
        }
        End::Stopped
    }

    fn tell(&self, shared: &Shared) {
        shared.log.line(&self.cause.text);
        shared.trouble(Topic::Panel, Some(self.cause.clone()));
    }
}

/// Why `run` has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Stopped,
    /// The panel that was missing is there. `start_anew` takes it.
    Found,
}

/// What the loop, the keeper and the server have in common. Nobody waits for another one while
/// holding a part of it.
#[derive(Clone)]
pub(crate) struct Shared {
    pub state: Arc<Mutex<State>>,
    pub live: Arc<Mutex<Live>>,
    pub clock: Arc<Clock>,
    pub log: Arc<Log>,
}

impl Shared {
    /// Without a cause it is over.
    pub fn trouble(&self, topic: Topic, cause: Option<Cause>) {
        let now = self.clock.now().wall;
        problems::note(&mut lock(&self.state).problems, topic, cause, None, now);
    }

    /// The copied plugins that cannot be used now.
    pub fn note_refused(&self, refused: &[Refused]) {
        for its in refused {
            self.log.line(&its.cause.text);
            self.trouble(Topic::Plugin(its.id.clone()), Some(its.cause.clone()));
        }
        let is_over = |topic: &Topic| match topic {
            Topic::Plugin(id) => refused.iter().all(|its| its.id != *id),
            _ => false,
        };
        let problems = &mut lock(&self.state).problems;
        // The keeper knows when a plugin is no longer withdrawn.
        problems.retain(|its| its.cause.kind == Kind::Withdrawn || !is_over(&its.topic));
    }

    /// Tells the pages whether the clock is set, and by whom.
    fn look_at_clock(&self) {
        let is_set = self.clock.now().wall.is_some();
        let is_borrowed = is_set && !self.clock.system_is_set();
        lock(&self.state).clock = is_set;
        for (topic, is_so, text) in [
            (Topic::Clock, !is_set, "nobody has set the clock"),
            (
                Topic::PhoneClock,
                is_borrowed,
                "the system's clock is not set",
            ),
        ] {
            self.trouble(topic, is_so.then(|| Cause::new(Kind::Plain, text)));
        }
    }

    fn look_at_network(&self) {
        let is_offline = {
            let state = lock(&self.state);
            state.door.0.is_some() && problems::is_offline(&state.problems, &state.setup)
        };
        let cause = || Cause::new(Kind::Plain, "no site has answered");
        self.trouble(Topic::Network, is_offline.then(cause));
    }
}

/// Stops the keeper, also when the loop fails.
struct Last(Sender<Order>);

impl Drop for Last {
    fn drop(&mut self) {
        let _ = self.0.send(Order::Stop); // it may have ended
    }
}

/// Runs what the folder says until `Message::Stop`. `sender` belongs to `messages`. However it
/// ends, the panel finishes its refresh, everything is saved and the light is off. The server goes
/// on until the program ends, but nobody carries out what it is asked for. A panel that is missing
/// gets nothing, and once it is there `run` ends.
pub fn run(
    folder: &Path,
    board: Board,
    sender: Sender<Message>,
    messages: Receiver<Message>,
) -> Result<End, String> {
    let log = Arc::new(Log::new(board.log));
    let store = Store::open(folder)?;
    let damaged = |problem| (Document::default(), vec![problem]);
    let (document, settings_problems) = store.settings().unwrap_or_else(damaged);
    log.lines(&settings_problems);
    let (states, states_problems) = store.states();
    log.lines(&states_problems);
    let (phones, problems) = store.phones();
    log.lines(&problems);
    let is_real = board.display.is_ok() && board.alone.is_none();
    if is_real
        && store.panel().as_ref() != Some(&board.description.id)
        && let Err(error) = store.save_panel(&board.description.id)
    {
        log.line(&error);
    }
    let boot = board.boot;
    let told = store
        .told()
        .filter(|told| Some(&told.boot) == boot.as_ref());
    let copied = folder.join("plugins");
    if let Err(error) = disk::tidy_up(&copied) {
        log.line(&format!("{}: {error}", copied.display()));
    }
    let settings = document.settings.clone();
    // Older settings do not know every file that belongs to those that someone may still repair.
    if store.has_good_settings()
        && let Err(error) = calendars::tidy_up(folder, &settings)
    {
        log.line(&format!("calendars: {error}"));
    }
    let (plugins, refused) = plugins::all(&copied, settings.language());
    let panel = board.description.panel(settings.rotation);
    let panel = panel.with_margins(&settings.margins);
    let setup = Setup {
        settings,
        plugins: manifests(&plugins),
        panel: panel.clone(),
    };
    let shared = Shared {
        live: Arc::new(Mutex::new(Live::new(panel, titles(&setup, &plugins)))),
        state: Arc::new(Mutex::new(State {
            setup: setup.clone(),
            plugins: Arc::new(plugins.clone()),
            sources: disk::sources(&copied),
            news: Arc::default(),
            problems: Vec::new(),
            door: (None, board.name.clone()),
            clock: false,
            by_hand: None,
            waits: false,
            refused: refused.clone(),
            panel_name: board.description.name.clone(),
            calendars: Arc::default(),
            opened: BTreeMap::new(),
            states: states.clone(),
            photos: photos(folder, &setup),
            due: BTreeMap::new(),
            resting: BTreeSet::new(),
            taken_over: None,
            data: folder.to_owned(),
            system: board.system,
        })),
        clock: Arc::new(board.clock),
        log,
    };
    shared.trouble(Topic::Settings, all(&settings_problems));
    shared.trouble(Topic::States, all(&states_problems));
    shared.note_refused(&refused);
    drop(refused); // the pages have them
    for screen in &setup.settings.screens {
        if !plugins.contains_key(&screen.plugin) {
            let text = format!("screen `{}`: its plugin was not found", screen.id);
            shared.log.line(&text);
        }
    }

    let mut auth = Auth::new(phones.clone());
    let (display, missing): (Box<dyn Display>, _) = match board.display {
        Ok(display) => {
            let live = shared.live.clone();
            (Box::new(Mirror { display, live }), None)
        }
        Err(missing) => {
            missing.tell(&shared);
            auth = auth.without_panel();
            (Box::new(Unplugged), Some(missing))
        }
    };
    let is_missing = missing.is_some();
    let auth = Arc::new(Mutex::new(auth));
    let (signals, light) = channel();
    let (orders, ordered) = channel();
    let colors = board.description.colors().to_vec();
    let keeper = Keeper {
        store,
        plugins: copied.clone(),
        description: board.description,
        document,
        states: states.clone(),
        // A damaged file says nothing.
        written: match states_problems.is_empty() {
            true => states.clone(),
            false => BTreeMap::new(),
        },
        phones,
        is_behind: false,
        due: None,
        oversized: BTreeSet::new(),
        refused: None,
        shared: shared.clone(),
        light: signals.clone(),
        sender: sender.clone(),
    };
    let ways = Ways {
        shared: shared.clone(),
        orders: orders.clone(),
        sender: sender.clone(),
        fetch: board.fetch.clone(),
        folder: folder.to_owned(),
        plugins: copied,
        program: board.program.clone(),
        colors: colors.clone(),
    };
    let known = ways.around(&*board.fetch, |around| look::known(around, folder));
    ways.order(Order::News(Arc::new(known), Box::new(|()| {})));
    let links = ways.links();
    let router = site::router(
        shared.state.clone(),
        shared.live.clone(),
        auth.clone(),
        links,
    );
    let router = for_phones(router, &board.name, board.alone.is_some());
    let port = open(board.listener, router, &shared.log);
    if let Some(listener) = board.alone {
        let sender = sender.clone();
        let send = move |input: Input| {
            let _ = sender.send(Message::Event(input.into())); // the loop may have ended
        };
        let page = panel_alone(shared.live.clone(), send);
        let port = listener.local_addr().map_or(0, |address| address.port());
        open(Ok(listener), for_this_computer(page, port), &shared.log);
    }

    let set_light = board.light.unwrap_or_else(|| Box::new(|_| {}));
    let (clock, own) = (shared.clone(), shared.clone());
    let mut find_address = board.address;
    let address = move || {
        let address = port.zip(find_address());
        let address = address.map(|(port, address)| format!("{address}:{port}"));
        if mem::replace(&mut lock(&own.state).door.0, address.clone()) != address
            && let Some(address) = &address
        {
            own.log.line(&format!("the pages are at http://{address}"));
        }
        address
    };
    thread::scope(|scope| {
        scope.spawn(|| light::run(light, set_light));
        scope.spawn(move || keeper.run(&ordered));
        // Both are dropped after the loop, which waits for the panel: until then the light stays as
        // it is, and the keeper saves what the loop tells it.
        let signals = signals;
        let _last = Last(orders.clone());
        let (running, ended) = channel();
        let looks = missing.map(|missing| {
            let (shared, sender) = (shared.clone(), sender.clone());
            scope.spawn(move || missing.look(&shared, &sender, &ended))
        });
        let workshop = Workshop {
            program: board.program.clone(),
            folder: folder.to_owned(),
            pixels: MOST_PIXELS,
        };
        let outside = Outside {
            program: board.program,
            display,
            supply: run::live(board.fetch, workshop),
            clock: Box::new(move || {
                clock.look_at_clock();
                clock.clock.now()
            }),
            report: reporter(shared, signals.clone(), orders, boot, is_missing),
            auth,
            name: board.name,
            address: Box::new(address),
            tells: setup.panel.buttons.is_empty() && !is_missing,
            told: told.map(|told| told.address),
            data: Some(folder.to_owned()),
            colors,
            check: false,
        };
        run::run(setup, plugins, states, outside, sender, messages);
        drop(running);
        let end = looks.map(|looks| looks.join().expect("looking for a panel does not fail"));
        Ok(end.unwrap_or(End::Stopped))
    })
}

/// The names of the photos on the card, until the loop reports them. It also names what goes wrong.
fn photos(folder: &Path, setup: &Setup) -> BTreeMap<String, Vec<String>> {
    let with_photos = setup
        .list()
        .filter(|(_, manifest)| manifest.uses.contains(&inkberry_core::data::Shared::Photos));
    let names = |screen: &str| Photos::new(folder, screen).ok()?.names().ok();
    with_photos
        .map(|(screen, _)| (screen.id.clone(), names(&screen.id).unwrap_or_default()))
        .collect()
}

/// Serves these pages on a thread of its own. Gives the port; none if nobody can reach them, which
/// the log says.
fn open(listener: Result<TcpListener, String>, router: Router, log: &Arc<Log>) -> Option<u16> {
    let explain = |error: io::Error| format!("the pages cannot be reached: {error}");
    let opened = listener.and_then(|listener| {
        let port = listener.local_addr().map_err(explain)?.port();
        let its = log.clone();
        let work = move || {
            if let Err(error) = serve(listener, router, Limits::default()) {
                its.line(&explain(error));
            }
        };
        thread::Builder::new().spawn(work).map_err(explain)?;
        Ok(port)
    });
    opened.map_err(|error| log.line(&error)).ok()
}

/// How the pages reach everything else.
struct Ways {
    shared: Shared,
    orders: Sender<Order>,
    sender: Sender<Message>,
    fetch: Arc<dyn Fetch>,
    /// With the settings.
    folder: PathBuf,
    /// With the copied plugins.
    plugins: PathBuf,
    /// That draws.
    program: PathBuf,
    /// Those of the panel for photos.
    colors: Vec<[u8; 3]>,
}

/// When the loop and the keeper have ended, what is sent to them is dropped, and with it the answer.
impl Ways {
    /// Gives what the functions of `others` need, as it is now.
    fn around<T>(&self, fetch: &dyn Fetch, go: impl FnOnce(&Around) -> T) -> T {
        let (installed, news, lang) = {
            let state = lock(&self.shared.state);
            let lang = state.setup.settings.language().to_owned();
            (state.sources.clone(), state.news.clone(), lang)
        };
        go(&Around {
            plugins: &self.plugins,
            installed: &installed,
            news: &news,
            program: own_version(),
            lang: &lang,
            now: self.shared.clock.now(),
            fetch,
            draw: &|offer| self.draw(offer),
        })
    }

    fn draw(&self, offer: &Offer) -> Result<Option<Bytes>, others::Fault> {
        let setup = lock(&self.shared.state).setup.clone();
        let drawn = others::draw(offer, &setup, &self.colors, &self.program);
        self.note(&drawn);
        drawn
    }

    /// The page only says that something went wrong on the board.
    fn note<T>(&self, done: &Result<T, others::Fault>) {
        if let Err(others::Fault::Failed(text) | others::Fault::NotDrawn(text)) = done {
            let text = format!("a plugin cannot be installed: {text}");
            self.shared.log.line(&cut(&text, LONGEST_LINE));
        }
    }

    fn links(self) -> Links {
        fn link<A: 'static>(
            ways: &Arc<Ways>,
            go: fn(&Arc<Ways>, A),
        ) -> Box<dyn Fn(A) + Send + Sync> {
            let ways = ways.clone();
            Box::new(move |asked| go(&ways, asked))
        }
        let ways = &Arc::new(self);
        let (clock, again) = (ways.shared.clock.clone(), ways.clone());
        Links {
            now: Box::new(move || clock.now()),
            send: link(ways, |ways, event| ways.tell(Message::Event(event))),
            change: link(ways, |ways, (edits, drawn, answer)| {
                ways.order(Order::Edit(edits, drawn, answer));
            }),
            enter: link(ways, |ways, (screen, entry, drawn, answer)| {
                ways.tell(Message::Entry {
                    screen,
                    entry,
                    drawn,
                    answer,
                });
            }),
            ask: link(ways, |ways, (command, answer)| {
                ways.tell(Message::Ask { command, answer });
            }),
            upload: link(ways, |ways, (screen, held, drawn, answer)| {
                ways.tell(Message::Upload {
                    screen,
                    held,
                    drawn,
                    answer,
                });
            }),
            remove_photo: link(ways, |ways, (screen, name, drawn, answer)| {
                ways.tell(Message::RemovePhoto {
                    screen,
                    name,
                    drawn,
                    answer,
                });
            }),
            draw: link(ways, |ways, draft| ways.tell(Message::Draft(draft))),
            find: link(ways, |ways, (text, lang, answer): (String, String, _)| {
                ways.aside(answer, move |fetch| {
                    let reply = fetch.fetch(&places::request(&text, &lang));
                    places::read(&reply.map_err(|error| error.text)?)
                });
            }),
            locate: link(ways, |ways, (lang, answer): (String, _)| {
                ways.aside(answer, move |fetch| whereabouts::find(&lang, fetch));
            }),
            phones: link(ways, |ways, phones| ways.order(Order::Phones(phones))),
            set_clock: link(ways, |ways, time| {
                if ways.shared.clock.from_phone(time) {
                    ways.shared.look_at_clock();
                    ways.tell(Message::Event(Event::Tick)); // it need not wait for the next one
                }
            }),
            again: link(ways, |ways, answer| ways.order(Order::Again(answer))),
            newest: link(ways, |ways, answer: Answer<_>| {
                let Some(project) = PROJECT else {
                    return answer(None);
                };
                let (folder, now) = (ways.folder.clone(), ways.shared.clock.now().wall);
                ways.aside(answer, move |fetch| {
                    newest(project, &Store::open(&folder).ok()?, now, fetch)
                });
            }),
            save_again: Box::new(move || again.order(Order::SaveAgain)),
            try_calendar: link(ways, |ways, (source, answer): (Source, _)| {
                let its = ways.clone();
                ways.aside(answer, move |fetch| {
                    let setup = lock(&its.shared.state).setup.clone();
                    let around = calendars::Around {
                        fetch,
                        accounts: &setup.settings.accounts,
                        data: &its.folder,
                        lang: setup.settings.language(),
                        place: &setup.zone(),
                        // Without a clock nothing can be loaded.
                        now: its.shared.clock.now().wall.ok_or(Fault::NoAnswer)?,
                        kept: &Known::default(),
                    };
                    calendars::try_one(&around, &source)
                });
            }),
            find_calendars: link(ways, |ways, (account, answer): (Account, _)| {
                ways.aside(answer, move |fetch| caldav::find(fetch, &account));
            }),
            regions: link(ways, |ways, (country, answer): (String, _)| {
                let lang = lock(&ways.shared.state)
                    .setup
                    .settings
                    .language()
                    .to_owned();
                ways.aside(answer, move |fetch| {
                    holidays::regions(fetch, &country, &lang)
                });
            }),
            check_plugin: link(ways, |ways, (wanted, answer): (Wanted, _)| {
                let its = ways.clone();
                ways.aside(answer, move |fetch| {
                    let done = its.around(fetch, |around| others::check(wanted, around));
                    its.note(&done);
                    done
                });
            }),
            draw_offer: link(ways, |ways, (staged, offer, answer): Drawing| {
                let its = ways.clone();
                ways.aside(answer, move |_| {
                    let offer = staged.offers.get(offer);
                    its.draw(offer.ok_or(others::Fault::Expired)?)
                });
            }),
            install: link(ways, |ways, (staged, offer, seen, answer)| {
                ways.order(Order::Install {
                    staged,
                    offer,
                    seen,
                    answer,
                });
            }),
            uninstall: link(ways, |ways, (plugin, answer)| {
                ways.order(Order::Uninstall { plugin, answer });
            }),
            look: link(ways, |ways, (what, answer): (Look, Answer<()>)| {
                let its = ways.clone();
                let tell = Box::new(move |news| its.order(Order::News(Arc::new(news), answer)));
                let its = ways.clone();
                ways.aside(tell, move |fetch| {
                    if PLUGINS.is_some() && !matches!(what, Look::One(_)) {
                        Arc::make_mut(&mut lock(&its.shared.state).news).is_asking = true;
                    }
                    let (news, before) = its.around(fetch, |around| {
                        let news = look::look(what, around, &its.folder, PLUGINS);
                        (news, around.installed.clone())
                    });
                    let is_as_before = lock(&its.shared.state).sources == before;
                    match is_as_before {
                        true => news,
                        // Something was installed or deleted meanwhile.
                        false => its.around(fetch, |around| look::known(around, &its.folder)),
                    }
                });
            }),
            list_picture: link(ways, |ways, (name, answer): (String, Answer<_>)| {
                let Some(repo) = PLUGINS else {
                    return answer(None);
                };
                let folder = ways.folder.clone();
                ways.aside(answer, move |fetch| {
                    catalog::picture(&name, &folder, repo, fetch)
                });
            }),
        }
    }

    fn tell(&self, message: Message) {
        let _ = self.sender.send(message);
    }

    fn order(&self, order: Order) {
        let _ = self.orders.send(order);
    }

    /// Asks the internet on a thread of its own. If the system refuses one, nobody answers.
    fn aside<T: 'static>(
        &self,
        answer: Answer<T>,
        ask: impl FnOnce(&dyn Fetch) -> T + Send + 'static,
    ) {
        let fetch = self.fetch.clone();
        let _ = thread::Builder::new().spawn(move || answer(ask(&*fetch)));
    }
}

/// Asks for the test card, in the panel's own position.
pub fn card(description: &Description, mode: &str) -> JobRequest {
    let palette = description.palette;
    let colors = palette.names().iter().zip(palette.colors());
    let colors: Vec<_> = colors
        .map(|(name, [r, g, b])| json!({ "name": name, "css": format!("rgb({r}, {g}, {b})") }))
        .collect();
    let settings = [
        ("panel", json!(description.name)),
        ("mode", json!(mode)),
        ("colors", json!(colors)),
    ];
    JobRequest {
        plugin: PluginText {
            id: "test-card".to_owned(),
            is_ours: true,
            file: "test-card.html".to_owned(),
            template: include_str!("../templates/test-card.html").to_owned(),
            script: None,
            script_file: None,
            texts: Vec::new(),
        },
        title: String::new(),
        event: PluginEvent::Draw,
        now: Timestamp::UNIX_EPOCH, // the card shows no time
        locale: Settings::default().locale(),
        surface: Surface {
            width: description.width,
            height: description.height,
            palette: description.palette,
        },
        edge: Edge::default(),
        theme: THEMES[0].name.to_owned(), // the card has a look of its own
        view: None,
        page: 0,
        line: Vec::new(),
        settings: Map::from_iter(settings.map(|(key, value)| (key.to_owned(), value))),
        state: Map::new(),
        data: Map::new(),
        data_from: None,
        parts: Vec::new(),
        output: Output::Frame,
        check: true,
    }
}

/// What `inkberry panel test` works with.
pub struct Bench {
    pub description: Description,
    pub wires: Wires,
    pub light: Option<SetLight>,
    /// As for `Board`.
    pub program: PathBuf,
}

/// Draws the test card and gives a line with the times for a report. A `Message::Stop` counts only
/// until the panel is sent something.
pub fn draw_card(bench: Bench, fast: bool, messages: &Receiver<Message>) -> Result<String, String> {
    let mut test = Test::new(bench, messages);
    test.lit(|test| {
        let fast = fast && test.description.refresh.fast.is_some();
        let (frame, made) = test.picture(mode(fast))?;
        let plan = test.description.plan(&frame, fast)?;
        test.show(&plan, made, mode(fast))
    })
}

/// Draws the test card, and then changes the name of the mode in it by a partial refresh.
pub fn draw_partial(bench: Bench, messages: &Receiver<Message>) -> Result<String, String> {
    let mut test = Test::new(bench, messages);
    test.lit(|test| {
        const PARTIAL: &str = "partial";
        let (card, made) = test.picture(mode(false))?;
        let (changed, made_too) = test.picture(PARTIAL)?;
        let plan = test.description.plan(&card, false)?;
        let partial_plan = test.description.partial_plan(&card, &changed)?;
        let first = test.show(&plan, made, mode(false))?;
        let second = test.show(&partial_plan, made_too, PARTIAL)?;
        Ok(format!("{first}\n{second}"))
    })
}

/// A bench with a test on it.
struct Test<'a> {
    description: Description,
    wires: Wires,
    light: SetLight,
    program: PathBuf,
    messages: &'a Receiver<Message>,
}

impl Test<'_> {
    fn new(bench: Bench, messages: &Receiver<Message>) -> Test<'_> {
        Test {
            description: bench.description,
            wires: bench.wires,
            light: bench.light.unwrap_or_else(|| Box::new(|_| {})),
            program: bench.program,
            messages,
        }
    }

    fn lit(
        &mut self,
        draw: impl FnOnce(&mut Self) -> Result<String, String>,
    ) -> Result<String, String> {
        (self.light)(true);
        let report = draw(self);
        (self.light)(false);
        report
    }

    /// The card, and how long it took to make.
    fn picture(&self, mode: &str) -> Result<(Frame, Duration), String> {
        let start = Instant::now();
        let picture = run_job(&self.program, &card(&self.description, mode));
        let (reply, pixels) = picture.map_err(|error| error.to_string())?;
        let frame = Frame {
            width: reply.width,
            height: reply.height,
            palette: self.description.palette,
            pixels,
        };
        Ok((frame, start.elapsed()))
    }

    fn show(&mut self, plan: &Plan, made: Duration, mode: &str) -> Result<String, String> {
        if let Ok(Message::Stop) = self.messages.try_recv() {
            return Err("stopped before the refresh".to_owned());
        }
        let times = carry_out(plan, &mut self.wires)?;
        Ok(format!(
            "picture {:.2} s, sent {:.1} s, refreshed {:.1} s, {mode}",
            made.as_secs_f64(),
            times.sending.as_secs_f64(),
            times.refreshing.as_secs_f64(),
        ))
    }
}

/// Passes on what the loop reports: to the light, to the keeper, to the pages and to the log.
fn reporter(
    shared: Shared,
    light: Sender<Signal>,
    orders: Sender<Order>,
    boot: Option<String>,
    is_missing: bool,
) -> Box<dyn FnMut(Report) + Send> {
    let buttons = lock(&shared.state).setup.panel.buttons.clone();
    Box::new(move |report| {
        // The pages and the log know already why there is no panel.
        let is_known = match &report {
            Report::Trouble { topic, .. } => *topic == Topic::Panel,
            Report::Problem(text) => text.ends_with(UNPLUGGED),
            Report::Blink(_) => true, // it has no light
            _ => false,
        };
        if is_missing && is_known {
            return;
        }
        // The keeper has the state already.
        let report = match report {
            Report::Entered { answer, result } => {
                let _ = orders.send(Order::Entered { answer, result }); // as below
                return;
            }
            report => report,
        };
        if !is_missing {
            live::note(&shared.live, &report);
        }
        let is_lit = || lock(&shared.state).setup.settings.light;
        // Both threads live as long as their senders.
        match &report {
            Report::Light(on) if !on || is_lit() => drop(light.send(Signal::Light(*on))),
            Report::Blink(blink) if is_lit() => drop(light.send(Signal::Blink(*blink))),
            Report::State { screen, state } => {
                let (screen, state) = (screen.to_string(), (*state).clone());
                // The pages need not wait for the card.
                lock(&shared.state)
                    .states
                    .insert(screen.clone(), state.clone());
                let _ = orders.send(Order::State { screen, state });
            }
            Report::List {
                by_hand,
                taken_over,
                waits,
                ..
            } => {
                let state = &mut *lock(&shared.state);
                (state.by_hand, state.waits) = (*by_hand, *waits);
                state.taken_over.clone_from(taken_over);
            }
            Report::Photos(photos) => lock(&shared.state).photos = (*photos).clone(),
            Report::Due(due) => lock(&shared.state).due = (*due).clone(),
            Report::Rest(resting) => lock(&shared.state).resting = (*resting).clone(),
            Report::Told(address) => {
                if let Some(boot) = boot.clone() {
                    let address = (*address).to_owned();
                    let _ = orders.send(Order::Told(Told { address, boot }));
                }
            }
            Report::Calendars { calendars, opened } => {
                let state = &mut *lock(&shared.state);
                state.calendars = Arc::new(calendars.clone());
                state.opened = (*opened).clone();
            }
            Report::Trouble { topic, cause, kept } => {
                let now = shared.clock.now().wall;
                let problems = &mut lock(&shared.state).problems;
                problems::note(problems, topic.clone(), cause.clone(), *kept, now);
            }
            _ => {}
        }
        if let Report::Trouble { .. } | Report::Missing(_) = &report {
            shared.look_at_network();
        }
        if let Some(line) = describe(report, &buttons) {
            shared.log.line(&line);
        }
    })
}

/// The line of the log, if there is one.
fn describe(report: Report, buttons: &[String]) -> Option<String> {
    Some(match report {
        Report::Button { place, down } => {
            let name = buttons.get(place)?;
            format!("button {name} {}", if down { "down" } else { "up" })
        }
        Report::Drawn { page, took, .. } => {
            format!("{}: picture in {:.3} s", page.name(), took.as_secs_f64())
        }
        Report::Shown { fast, took } => {
            format!("shown in {:.3} s, {}", took.as_secs_f64(), mode(fast))
        }
        Report::Failed { page, error } => format!("{}: {}", page.name(), in_short(error)),
        Report::Problem(text) | Report::Empty(text) => cut(&text, LONGEST_LINE),
        Report::Light(on) => format!("light {}", if on { "on" } else { "off" }),
        Report::Blink(Blink::Refused) => "two blinks".to_owned(),
        Report::Blink(Blink::Failed) => "three blinks".to_owned(),
        // Each missing feed has been a problem already. The others are for the pages.
        Report::State { .. }
        | Report::Missing(_)
        | Report::Showing { .. }
        | Report::Trouble { .. }
        | Report::Calendars { .. }
        | Report::List { .. }
        | Report::Busy(_)
        | Report::Entered { .. }
        | Report::Photos(_)
        | Report::Due(_)
        | Report::Rest(_)
        | Report::Told(_) => return None,
    })
}

/// Without the words of the plugin, because they can hold what a person has written: only the line of
/// its script or template. The page "Problems" has all of it.
fn in_short(error: &JobError) -> String {
    let JobError::Failed(text) = error else {
        return error.to_string();
    };
    let line = |file: String| {
        let (_, rest) = text.rsplit_once(&file)?;
        let end = rest.find(|letter: char| !letter.is_ascii_digit());
        let number = &rest[..end.unwrap_or(rest.len())];
        (!number.is_empty()).then(|| format!(", {file}{number}"))
    };
    let looks = THEMES
        .iter()
        .map(|theme| format!("themes/{}.html", theme.name));
    let templates = ["template.html".to_owned()].into_iter().chain(looks);
    let files = templates.map(|file| file + ", line ");
    let scripts = ["main.js:", "main.py, line "].map(str::to_owned);
    let mut files = scripts.into_iter().chain(files);
    let place = files.find_map(line);
    format!("a mistake in the plugin{}", place.unwrap_or_default())
}

fn mode(fast: bool) -> &'static str {
    if fast { "fast" } else { "normal" }
}

pub(crate) struct Log {
    start: Instant,
    write: Mutex<Write>,
}

impl Log {
    pub fn new(write: Write) -> Log {
        Log {
            start: Instant::now(),
            write: Mutex::new(write),
        }
    }

    /// Adds the seconds since the start. What others have written cannot begin a line of its own
    /// or command the terminal.
    pub fn line(&self, text: &str) {
        let text = text.replace(char::is_control, " ");
        let mut write = self.write.lock().unwrap_or_else(PoisonError::into_inner);
        write(&format!("{:.3} {text}", self.start.elapsed().as_secs_f64()));
    }

    fn lines(&self, texts: &[String]) {
        texts.iter().for_each(|text| self.line(text));
    }
}

/// The panel with this name.
pub fn named(name: &str) -> Result<&'static Description, String> {
    let named = known().iter().find(|panel| panel.id == name);
    named.ok_or_else(|| format!("no panel is called `{name}`; {LIST}"))
}

/// The panel with a name, or without one the panel with this EEPROM.
pub fn choose(
    named: Option<&Description>,
    eeprom: Result<[u8; 29], String>,
) -> Result<Description, Cause> {
    let Some(named) = named else {
        return match eeprom {
            Ok(eeprom) => recognise(&eeprom),
            Err(error) => Err(Cause::new(
                Kind::NotFound,
                format!("{error}. A panel without an EEPROM needs its name, --panel NAME; {LIST}"),
            )),
        };
    };
    let written = eeprom.ok().filter(|eeprom| eeprom_number(eeprom).is_some());
    let Some(eeprom) = written else {
        return Ok(named.clone());
    };
    // With the pins of another panel, two outputs could meet on one wire.
    let found = recognise(&eeprom)?;
    if found.id != named.id {
        let text = format!(
            "`{}` is not the connected panel, which is {} by its EEPROM",
            named.id, found.name
        );
        return Err(Cause::new(Kind::OtherPanel, text));
    }
    Ok(found)
}

/// The panel for which the pages are open while it is missing: the chosen one if it only could not
/// be opened, or the one with a name, or the last that was there. None: nobody could open the pages,
/// or nobody knows which panel it is, or this version `is_tried` and has to fail.
pub fn without_panel(
    chosen: Option<Description>,
    named: Option<&Description>,
    last: Option<&str>,
    has_phone: bool,
    is_tried: bool,
) -> Option<Description> {
    if !has_phone || is_tried {
        return None;
    }
    let last = || known().iter().find(|panel| Some(&*panel.id) == last);
    chosen.or_else(|| named.or_else(last).cloned())
}

/// Where the names of the panels are.
const LIST: &str = "`inkberry panel list` shows the names";

/// The panel with this EEPROM. Nothing may be sent to an unknown one.
pub fn recognise(eeprom: &[u8; 29]) -> Result<Description, Cause> {
    let empty = || Cause::new(Kind::NotFound, "the EEPROM of the panel is empty");
    let number = eeprom_number(eeprom).ok_or_else(empty)?;
    let mut panels = known().iter();
    let found = panels.find(|panel| panel.eeprom.contains(&number));
    found.cloned().ok_or_else(|| {
        let text = format!("a panel with the number {number} is not known yet");
        Cause::new(Kind::OtherPanel, text)
    })
}

/// The kernel's driver for SPI has the pins of its chip selects under a name like `spi0 CS0`.
pub fn pin_in_use(pin: u32, consumer: &str) -> String {
    let way_out = if consumer.starts_with("spi0") {
        "/boot/firmware/config.txt needs dtoverlay=spi0-0cs"
    } else {
        "If this is another program, stop it first"
    };
    format!("pin {pin} is in use by `{consumer}`. {way_out}")
}

/// One clock for the loop, the server and the keeper.
pub struct Clock {
    start: Instant,
    /// See `clock_is_set`.
    folder: PathBuf,
    system: Box<dyn Fn() -> Timestamp + Send + Sync>,
    /// Once the system's time has been set, it counts as set.
    is_set: AtomicBool,
    /// A phone's time, and when it came.
    phone: Mutex<Option<(Instant, Timestamp)>>,
}

impl Clock {
    pub fn new(folder: PathBuf) -> Clock {
        Clock::with(folder, Timestamp::now)
    }

    /// `system`: the system's time.
    pub fn with(folder: PathBuf, system: impl Fn() -> Timestamp + Send + Sync + 'static) -> Clock {
        Clock {
            start: Instant::now(),
            folder,
            system: Box::new(system),
            is_set: AtomicBool::new(false),
            phone: Mutex::new(None),
        }
    }

    /// The system's time; before it is set, the phone's.
    pub fn now(&self) -> Now {
        let wall = match self.system_is_set() {
            true => Some((self.system)()),
            false => self.phone().and_then(|(came, time)| {
                let passed = SignedDuration::try_from(came.elapsed()).ok()?;
                time.checked_add(passed).ok()
            }),
        };
        Now {
            steady: self.start.elapsed(),
            wall,
        }
    }

    /// Takes a phone's time. False: the system's is set, or this one is before 2026 or after 2100.
    pub fn from_phone(&self, time: Timestamp) -> bool {
        let year = TimeZone::UTC.to_datetime(time).year();
        let counts = !self.system_is_set() && (2026..=2100).contains(&year);
        if counts {
            *self.phone() = Some((Instant::now(), time));
        }
        counts
    }

    fn system_is_set(&self) -> bool {
        let is_set = self.is_set.load(Ordering::Relaxed) || clock_is_set(&self.folder);
        self.is_set.fetch_or(is_set, Ordering::Relaxed);
        is_set
    }

    fn phone(&self) -> MutexGuard<'_, Option<(Instant, Timestamp)>> {
        self.phone.lock().expect("nobody fails while holding it")
    }
}

/// The address of the way out, found without sending anything.
pub fn address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // One that is reserved for examples. Only the system's own table of ways is asked.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !address.is_loopback() => Some(address),
        _ => None,
    }
}

/// Changes only when the computer starts anew, not with the program.
pub fn boot() -> Option<String> {
    let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    Some(id.trim().to_owned())
}

/// The name of this computer, without what the network adds. Empty if it has none.
pub fn host_name() -> String {
    let name = Command::new("uname").arg("-n").output();
    let name = name.map_or(Vec::new(), |output| output.stdout);
    let name = String::from_utf8_lossy(&name);
    name.trim().split('.').next().unwrap_or_default().to_owned()
}

/// `folder` is /run/systemd/timesync. After power-on the system restores the time of the last
/// shutdown, which looks right. Without the folder another service keeps the time.
pub fn clock_is_set(folder: &Path) -> bool {
    !folder.exists() || folder.join("synchronized").exists()
}

/// Ctrl-C, Ctrl-\, Ctrl-Z, `kill` and a lost terminal become `Message::Stop`, however often they come.
/// A program that Ctrl-Z puts to sleep would leave the high voltage on. Gives whether one has come.
pub fn stop_on_signals(sender: Sender<Message>) -> Result<Arc<AtomicBool>, String> {
    let explain = |error| format!("signals: {error}");
    let mut signals = Signals::new([SIGINT, SIGTERM, SIGHUP, SIGQUIT, SIGTSTP]).map_err(explain)?;
    let has_come = Arc::new(AtomicBool::new(false));
    let comes = has_come.clone();
    let pass_on = move || {
        for _ in signals.forever() {
            comes.store(true, Ordering::SeqCst);
            let _ = sender.send(Message::Stop); // the loop may have ended
        }
    };
    let thread = thread::Builder::new().spawn(pass_on);
    thread.map(|_| has_come).map_err(explain)
}

/// Set for a program that `start_anew` has started.
const ANEW: &str = "INKBERRY_STARTED_ANEW";

/// Puts a new start of this program in its place, with the same arguments and the same process id,
/// so that systemd sees no end. A signal for the end that has come meanwhile counts.
pub fn start_anew(has_signal: &AtomicBool) -> Result<(), String> {
    let mut program = Command::new(own_program());
    program.args(env::args_os().skip(1)).env(ANEW, "1");
    if has_signal.load(Ordering::SeqCst) {
        return Ok(());
    }
    Err(format!("Inkberry cannot start anew: {}", program.exec()))
}

pub fn is_started_anew() -> bool {
    env::var_os(ANEW).is_some()
}
