//! The main loop: it carries out what `App` decides, and turns every result into the next event.

mod data;
mod drafts;
mod load;
mod photos;
mod request;

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, Scope};
use std::time::{Duration, Instant};

use inkberry_core::Map;
use inkberry_core::app::{
    App, Blink, Command, Done, Drawn, Effect, Event, Feed, Job, Now, Obstacle, Page, Setup, feeds,
};
use inkberry_core::change::Refusal;
use inkberry_core::data::Calendars;
use inkberry_core::image::Frame;
use inkberry_core::input::Entry;
use inkberry_core::job::{JobError, JobReply, JobRequest, Part};
use inkberry_core::load::Secrets;
use inkberry_core::manifest::Format;
use inkberry_core::schedule::Step;
use inkberry_core::settings::{Settings, Turn};
use jiff::Timestamp;
use serde::Serialize;
use serde_json::Value;

use crate::display::Display;
use crate::fetch::calendars::{Around, load_all};
use crate::fetch::holidays::Known;
use crate::fetch::{Fetch, air, for_source, ical, open_meteo, spellings};
use crate::job::{self, Shown};
use crate::photos::{Held, Refusal as PhotoRefusal};
use crate::pictures::Kept;
use crate::plugins::{self, Plugin, Plugins};
use crate::problems::{Cause, Kind, Topic, misfit};
use crate::web::auth::Auth;
use crate::web::live::lock;
use crate::web::site::Answer;
use data::{Data, MOST_VALUES, OBJECT, step};
pub(crate) use drafts::png;
use drafts::{Drafts, Tile, fingerprint};
pub use load::Workshop;
pub(crate) use load::load;
use photos::{Album, Upload};
pub(crate) use request::{of_sample, screen_title};

/// Everything that reaches the loop comes through its one queue.
pub enum Message {
    /// Buttons, commands and ticks.
    Event(Event),
    /// `Event::Setup` with the files of the plugins, by the names that the screens use.
    Setup {
        setup: Box<Setup>,
        plugins: Plugins,
        states: Option<BTreeMap<String, Map>>,
        /// Hears whether the picture on the panel changes.
        answer: Option<Asker>,
    },
    /// From the thread of a job.
    Drawn {
        page: Page,
        /// None for Home and notices.
        step: Option<Step>,
        request: Arc<JobRequest>,
        result: Result<(JobReply, Vec<u8>), JobError>,
        took: Duration,
    },
    /// From the display's thread: the refresh is over.
    Shown {
        fast: bool,
        /// How long it took.
        result: Result<Duration, String>,
    },
    /// From the thread of a fetch.
    Fetched {
        feed: Feed,
        /// How many `Setup`s there had been when it began.
        setup: u64,
        delivery: Delivery,
    },
    /// What somebody has typed or chosen for a screen.
    Entry {
        screen: String,
        entry: Entry,
        /// For a program, which hears by it whether the panel draws after all. Dropped if `answer`
        /// says that it does not.
        drawn: Option<Word>,
        /// Takes whether the panel is to draw, once the entry is saved.
        answer: Answer<Result<bool, Refusal>>,
    },
    /// What a program wants.
    Ask {
        command: Command,
        /// Takes what comes of it, once that is known: its data may have to come first.
        answer: Answer<Result<Done, Obstacle>>,
    },
    /// A photo for a screen.
    Upload {
        screen: String,
        held: Held,
        /// As for `Entry`.
        drawn: Option<Word>,
        /// Takes its name.
        answer: Answer<Result<String, PhotoRefusal>>,
    },
    /// From the thread that takes in an upload.
    Taken(Result<String, PhotoRefusal>),
    RemovePhoto {
        screen: String,
        name: String,
        /// As for `Entry`.
        drawn: Option<Word>,
        answer: Answer<Result<(), String>>,
    },
    Draft(Draft),
    /// From the thread that fetches for a draft.
    Supplied {
        /// Its number.
        draft: u64,
        /// As for `Fetched`.
        setup: u64,
        deliveries: Vec<(Feed, Delivery)>,
    },
    /// From the thread of a draft's job: a PNG file, or no bytes if there is nothing to show.
    Drafted(Result<Vec<u8>, String>),
    /// From the thread of a job for the panel, after `Drawn`: the same picture for the pages.
    Tile {
        screen: String,
        print: u64,
        png: Vec<u8>,
    },
    Stop,
}

/// Takes whether the panel draws. Dropped if nobody knows.
pub type Word = Box<dyn FnOnce(bool) + Send>;

/// Who waits to hear whether a change has the panel draw.
pub enum Asker {
    /// Hears it as soon as another picture is to be made, see `draws`.
    Page(Word),
    /// Hears it when the picture is made, which can be the same as before.
    Program(Word),
}

/// How long a page waits to hear whether its change draws.
const PAGE_WAITS: Duration = Duration::from_secs(2);

/// The `answer` of `Message::Setup`. `then` gets what the loop says, or None after 2 seconds and if
/// the loop does not know.
pub fn draws(then: impl FnOnce(Option<bool>) + Send + 'static) -> Asker {
    let (answer, answered) = channel();
    let then = Arc::new(Mutex::new(Some(then)));
    let its = then.clone();
    let wait = move || {
        let draws = answered.recv_timeout(PAGE_WAITS).ok();
        if let Some(then) = lock(&its).take() {
            then(draws);
        }
    };
    if thread::Builder::new().spawn(wait).is_err()
        && let Some(then) = lock(&then).take()
    {
        then(None); // the change counts all the same
    }
    Asker::Page(Box::new(move |draws| {
        let _ = answer.send(draws); // it may be too late
    }))
}

/// A picture that does not go to the panel.
pub struct Draft {
    /// None: as they are.
    pub settings: Option<Box<Settings>>,
    pub of: Subject,
    /// The name of another photo than the one that is due.
    pub photo: Option<String>,
    /// What somebody has typed and not sent yet.
    pub entry: Option<Entry>,
    /// Takes a PNG file, or no bytes if there is nothing to show.
    pub answer: Answer<Result<Vec<u8>, String>>,
}

/// What a draft shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    /// By its id. As long as its user has not given what it needs, it has the data of a sample.
    Screen(String),
    /// The same with the data of a sample in any case.
    Look(String),
    /// The first sample of a plugin, by its id. The list need not have it.
    Sample(String),
}

/// How a phone reaches the pages.
pub struct Door {
    /// With its port. None: the board has none.
    pub address: Option<String>,
    /// The board's name in the home network.
    pub name: String,
    /// Eight digits.
    pub code: String,
}

/// What others want to know about.
pub enum Report<'a> {
    /// A button of the panel went down or up.
    Button {
        /// In the row, from 0.
        place: usize,
        down: bool,
    },
    /// What is on the panel has been drawn, perhaps without a change.
    Drawn {
        page: &'a Page,
        plugin: &'a Plugin,
        request: &'a JobRequest,
        reply: &'a JobReply,
        /// How long the job took.
        took: Duration,
    },
    /// The state of a screen has changed.
    State {
        screen: &'a str,
        state: &'a Map,
    },
    /// The panel begins to refresh.
    Showing {
        fast: bool,
        /// Home or a notice, which have the code.
        is_own: bool,
    },
    /// The panel shows the picture.
    Shown {
        fast: bool,
        took: Duration,
    },
    /// A line for the log.
    Problem(String),
    /// A job for the panel has failed.
    Failed {
        page: &'a Page,
        error: &'a JobError,
    },
    /// A line for the log: a job has nothing to show, which is no failure.
    Empty(String),
    /// Every feed whose data a screen waits for in vain, with the reason.
    Missing(&'a BTreeMap<Feed, String>),
    Light(bool),
    Blink(Blink),
    Trouble {
        topic: Topic,
        /// None: it is over.
        cause: Option<Cause>,
        /// For `Topic::Data`: when the data were fetched that are still there.
        kept: Option<Timestamp>,
    },
    /// The events of the user's calendars that are not over, and when each calendar last opened, if
    /// it is something new. Both are empty while there are no data that fit the setup.
    Calendars {
        calendars: Calendars,
        opened: &'a BTreeMap<String, Timestamp>,
    },
    /// What `App::by_hand`, `App::taken_over` and `App::waits` say now, and each button with its
    /// label, if it is something new.
    List {
        by_hand: Option<Option<Duration>>,
        taken_over: Option<(String, Timestamp)>,
        waits: bool,
        buttons: Vec<(String, String)>,
    },
    /// What `App::is_busy` says now, if it is something new. Before anything that comes of it.
    Busy(bool),
    /// What has come of an entry, for whoever waits for it. After the `State` that belongs to it.
    Entered {
        answer: Answer<Result<bool, Refusal>>,
        result: Result<bool, Refusal>,
    },
    /// The names of the photos on every screen that uses some, in the order of adding.
    Photos(&'a BTreeMap<String, Vec<String>>),
    /// What `App::photo` says now of every screen, if it is something new.
    Due(&'a BTreeMap<String, String>),
    /// The ids of the screens of which `App::rests` says so now, if it is something new.
    Rest(&'a BTreeSet<String>),
    /// The panel is about to show this address. Only if `Outside::tells`.
    Told(&'a str),
}

/// What comes of a fetch. One calendar can fail beside the events of the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery {
    /// None if nothing came.
    pub value: Option<Value>,
    /// Those from the network that `value` names.
    pub pictures: Vec<Kept>,
    /// What did not come.
    pub problems: Vec<(Topic, Cause)>,
}

impl Delivery {
    /// Of data that come as a whole or not at all.
    pub fn of(feed: &Feed, result: Result<Value, Cause>) -> Delivery {
        let topic = || Topic::Data(feed.clone());
        let (value, problem) = match result {
            Ok(value) => (Some(value), None),
            Err(cause) => (None, Some((topic(), cause))),
        };
        let problems = problem.into_iter().collect();
        Delivery {
            value,
            pictures: Vec::new(),
            problems,
        }
    }
}

/// Gives the data of a feed in the form that templates see, before old hours are cut, at this time
/// of the loop's clock. It is no third trait beside `Fetch` and `Display`: a sample holds finished
/// data, not bytes of a site.
pub type Supply = Arc<dyn Fn(&Feed, &Setup, Option<Timestamp>) -> Delivery + Send + Sync>;

pub struct Outside {
    /// Makes the pictures: Inkberry itself.
    pub program: PathBuf,
    pub display: Box<dyn Display>,
    pub supply: Supply,
    pub clock: Box<dyn FnMut() -> Now + Send>,
    pub report: Box<dyn FnMut(Report) + Send>,
    /// Gives the code for the pictures of Home and notices.
    pub auth: Arc<Mutex<Auth>>,
    /// The board's name in the home network.
    pub name: String,
    /// Where a phone reaches the pages now, with the port.
    pub address: Box<dyn FnMut() -> Option<String> + Send>,
    /// Whether Home opens by itself for a new address, because nobody can ask for it at the panel.
    pub tells: bool,
    /// The one that the panel has shown last since the board was switched on.
    pub told: Option<String>,
    /// The folder with the photos of the screens. None: a screen has the pictures of its plugin.
    pub data: Option<PathBuf>,
    /// What the colours of the panel look like in photos, in the order of its palette.
    pub colors: Vec<[u8; 3]>,
    /// Also look for what goes wrong in silence, like ignored CSS.
    pub check: bool,
}

/// Runs until `Message::Stop`. `sender` belongs to `messages`: the threads of the loop answer
/// through it. However it ends, it first lets the display finish: a panel must not be left in the
/// middle of a refresh. It does not wait for a job or a fetch.
pub fn run(
    setup: Setup,
    plugins: Plugins,
    states: BTreeMap<String, Map>,
    outside: Outside,
    sender: Sender<Message>,
    messages: Receiver<Message>,
) {
    thread::scope(|scope| {
        // Dropped in here, even by a panic. That ends the display's thread, and the scope waits.
        let mut main = Loop {
            app: App::new(setup, states),
            plugins,
            own: plugins::own(),
            setups: 0,
            data: Data::default(),
            missing: BTreeMap::new(),
            troubles: BTreeMap::new(),
            list: Default::default(),
            resting: BTreeSet::new(),
            is_drawing_soon: false,
            is_working: false,
            next: None,
            album: Album::new(outside.data),
            colors: outside.colors,
            entries: BTreeMap::new(),
            asks: BTreeMap::new(),
            last_number: 0,
            drafts: Drafts::default(),
            frame: None,
            shown: None,
            is_busy: false,
            askers: Vec::new(),
            frames: start_display(scope, outside.display, sender.clone()),
            auth: outside.auth,
            host: outside.name,
            address: None,
            find_address: outside.address,
            tells: outside.tells,
            is_untold: false,
            showing: None,
            told: outside.told,
            program: outside.program,
            supply: outside.supply,
            clock: outside.clock,
            report: outside.report,
            check: outside.check,
            sender,
        };
        if main.told.is_some() {
            main.app.has_told((main.clock)());
        }
        // A screen whose photos `App` does not know yet would count as empty.
        let effects = main.renew_photos();
        main.carry_out(effects);
        main.take(Message::Event(Event::Tick));
        loop {
            let now = (main.clock)();
            match messages.recv_timeout(main.app.wait(now)) {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(message) => main.take(message),
                Err(RecvTimeoutError::Timeout) => main.take(Message::Event(Event::Tick)),
            }
        }
    });
}

type List = (
    Option<Option<Duration>>,
    Option<(String, Timestamp)>,
    bool,
    Vec<(String, String)>,
);

/// `drawn` and `answer` of an entry.
type Writer = (Option<Word>, Answer<Result<bool, Refusal>>);

struct Loop {
    app: App,
    plugins: Plugins,
    /// Home and the notices.
    own: Vec<Plugin>,
    /// How many there have been since the start.
    setups: u64,
    /// Only those that `App::has_data` knows.
    data: Data,
    /// Why data have not arrived since the last setup.
    missing: BTreeMap<Feed, String>,
    /// Those that are not over.
    troubles: BTreeMap<Topic, Kind>,
    /// The content of the last `Report::List`.
    list: List,
    /// As they were reported last, like the next.
    resting: BTreeSet<String>,
    is_drawing_soon: bool,
    /// Whether a short process runs, for the panel, an upload or a draft. There is never a second
    /// one.
    is_working: bool,
    /// A job for the panel that waits for the end of an upload or a draft.
    next: Option<PanelJob>,
    album: Album,
    /// What the colours of the panel look like in photos.
    colors: Vec<[u8; 3]>,
    /// Who waits for what comes of an entry, by its number.
    entries: BTreeMap<u64, Writer>,
    /// The same for the commands of programs.
    asks: BTreeMap<u64, Answer<Result<Done, Obstacle>>>,
    /// Of an entry or a command.
    last_number: u64,
    drafts: Drafts,
    /// The picture of the last job, until it is shown.
    frame: Option<Frame>,
    /// The hash of the picture on the panel, its `fingerprint` and how the panel hung; none if
    /// nobody knows.
    shown: Option<(u64, u64, Turn)>,
    /// From the decision to draw something for the panel until that is there.
    is_busy: bool,
    /// Want to know whether what has changed changes the picture on the panel.
    askers: Vec<Asker>,
    /// To the display, each with how the panel hangs and whether to use the fast mode.
    frames: Sender<(Frame, Turn, bool)>,
    auth: Arc<Mutex<Auth>>,
    /// The board's name in the home network.
    host: String,
    /// As it was at the last look.
    address: Option<String>,
    find_address: Box<dyn FnMut() -> Option<String> + Send>,
    /// See `Outside`.
    tells: bool,
    /// Whether `App` knows that the panel has not shown the address yet.
    is_untold: bool,
    /// The address in the picture that the panel is drawing. Only if it `tells`.
    showing: Option<String>,
    /// The last one that it has shown.
    told: Option<String>,
    program: PathBuf,
    supply: Supply,
    clock: Box<dyn FnMut() -> Now + Send>,
    report: Box<dyn FnMut(Report) + Send>,
    check: bool,
    sender: Sender<Message>,
}

/// It is complete, because the settings can change while it waits.
struct PanelJob {
    page: Page,
    /// None for Home and notices.
    step: Option<Step>,
    request: Arc<JobRequest>,
    shown: Option<Shown>,
}

impl Loop {
    fn take(&mut self, message: Message) {
        match message {
            Message::Event(event) => {
                match event {
                    Event::Button { place, down } => {
                        (self.report)(Report::Button { place, down });
                    }
                    Event::Tick => self.look_for_address(),
                    _ => {}
                }
                self.tell(event);
            }
            Message::Setup {
                setup,
                plugins,
                states,
                answer,
            } => {
                self.plugins = plugins;
                self.setups += 1;
                self.missing.clear(); // everything that is missing is fetched again
                (self.report)(Report::Missing(&self.missing));
                self.askers.extend(answer);
                let mut effects = self.decide(Event::Setup { setup, states });
                effects.extend(self.renew_photos());
                let had_calendars = self.data.calendars.is_some();
                self.data.retain(|feed| self.app.has_data(feed)); // before a job gets them
                if had_calendars && self.data.calendars.is_none() {
                    self.report_calendars();
                }
                self.carry_out(effects);
                self.end_old_troubles();
            }
            Message::Drawn {
                page,
                step,
                request,
                result,
                took,
            } => {
                (self.is_working, self.is_busy) = (false, false);
                self.drawn(&page, step, &request, result, took);
                self.go_on();
            }
            Message::Shown { fast, result } => {
                self.is_busy = false;
                self.shown(fast, result);
            }
            Message::Fetched {
                feed,
                setup,
                delivery,
            } if setup == self.setups => self.fetched(feed, delivery),
            // `App` has asked again since then.
            Message::Fetched { .. } => {}
            Message::Entry {
                screen,
                entry,
                drawn,
                answer,
            } => {
                self.last_number += 1;
                let number = self.last_number;
                self.entries.insert(number, (drawn, answer));
                self.tell(Event::Entry {
                    number,
                    screen,
                    entry,
                });
            }
            Message::Ask { command, answer } => {
                self.last_number += 1;
                let number = self.last_number;
                self.asks.insert(number, answer);
                self.tell(Event::Ask { number, command });
            }
            Message::Upload {
                screen,
                held,
                drawn,
                answer,
            } => self.upload(Upload {
                screen,
                held,
                drawn,
                answer,
            }),
            Message::Taken(result) => {
                self.is_working = false;
                self.taken(result);
                self.go_on();
            }
            Message::RemovePhoto {
                screen,
                name,
                drawn,
                answer,
            } => self.remove_photo(&screen, &name, drawn, answer),
            Message::Draft(draft) => self.draft(draft),
            Message::Supplied {
                draft,
                setup,
                deliveries,
            } => self.supplied(draft, setup, deliveries),
            Message::Drafted(result) => {
                self.is_working = false;
                self.drafted(result);
                self.go_on();
            }
            Message::Tile { screen, print, png } => self.drafts.keep(Tile {
                screen: Some(screen),
                print,
                png,
            }),
            Message::Stop => {}
        }
        self.answer_askers();
    }

    /// Starts the next short process if none runs: the panel's first, then uploads, then drafts.
    fn go_on(&mut self) {
        if !self.is_working
            && let Some(job) = self.next.take()
        {
            self.start_job(job);
        }
        self.next_upload();
        self.next_draft();
    }

    fn tell(&mut self, event: Event) {
        let effects = self.decide(event);
        self.carry_out(effects);
    }

    fn decide(&mut self, event: Event) -> Vec<Effect> {
        let now = (self.clock)();
        let effects = self.app.handle(now, event);
        self.report_list();
        self.report_due();
        self.report_rest();
        if mem::replace(&mut self.is_drawing_soon, self.app.is_busy()) != self.app.is_busy() {
            (self.report)(Report::Busy(self.app.is_busy()));
        }
        effects
    }

    fn report_list(&mut self) {
        let taken_over = self.app.taken_over();
        let taken_over = taken_over.map(|(screen, until)| (screen.to_owned(), until));
        let waits = self.app.waits();
        let list = (self.app.by_hand(), taken_over, waits, self.buttons());
        if self.list != list {
            self.list = list.clone();
            let (by_hand, taken_over, waits, buttons) = list;
            (self.report)(Report::List {
                by_hand,
                taken_over,
                waits,
                buttons,
            });
        }
    }

    fn report_rest(&mut self) {
        let ids = self.app.setup().settings.screens.iter().map(|its| &its.id);
        let resting: BTreeSet<_> = ids.filter(|id| self.app.rests(id)).cloned().collect();
        if self.resting != resting {
            self.resting = resting;
            (self.report)(Report::Rest(&self.resting));
        }
    }

    /// Each with its label, which is empty if it does nothing.
    fn buttons(&self) -> Vec<(String, String)> {
        let plugin = self.app.on_panel().and_then(|page| self.plugin(page));
        let Some(plugin) = plugin else {
            return Vec::new();
        };
        let labels = self.app.buttons().into_iter().map(|label| {
            let text = self.label(self.app.setup(), &label.meaning, plugin, self.app.view());
            (label.button, text)
        });
        labels.collect()
    }

    fn look_for_address(&mut self) {
        let address = (self.find_address)();
        let is_told = address == self.told || address == self.showing;
        let tell = self.tells && address.is_some() && !is_told;
        let is_new = mem::replace(&mut self.address, address) != self.address;
        let was_untold = mem::replace(&mut self.is_untold, tell);
        if is_new || tell && !was_untold {
            self.tell(Event::Door { tell });
        }
    }

    fn carry_out(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Run(job) => {
                    self.is_busy = true;
                    self.job(*job);
                }
                Effect::Show { fast } => {
                    if let Some(frame) = self.frame.take() {
                        self.is_busy = true;
                        let is_own = self
                            .app
                            .on_panel()
                            .is_some_and(|page| page.screen().is_none());
                        let tells = self.tells && is_own;
                        self.showing = self.address.clone().filter(|_| tells);
                        if let Some(address) = &self.showing {
                            // Not afterwards: what ends the program meanwhile could do so each time.
                            (self.report)(Report::Told(address));
                        }
                        (self.report)(Report::Showing { fast, is_own });
                        let turn = self.app.setup().settings.rotation;
                        let _ = self.frames.send((frame, turn, fast)); // its thread lives as long as the loop
                        for asker in self.askers.drain(..) {
                            asker.hear(true);
                        }
                    }
                }
                Effect::Light(on) => (self.report)(Report::Light(on)),
                Effect::Blink(blink) => (self.report)(Report::Blink(blink)),
                Effect::Fetch(feed) => self.start_fetch(feed),
                Effect::Entered { number, result } => {
                    if let Some((drawn, answer)) = self.entries.remove(&number) {
                        let drawn = drawn.filter(|_| result == Ok(true));
                        self.askers.extend(drawn.map(Asker::Program));
                        (self.report)(Report::Entered { answer, result });
                    }
                }
                Effect::Answered { number, result } => {
                    if let Some(answer) = self.asks.remove(&number) {
                        answer(result);
                    }
                }
                Effect::Save { screen, state } => (self.report)(Report::State {
                    screen: &screen,
                    state: &state,
                }),
            }
        }
    }

    /// Has a new thread do `work`, which answers through the sender; the loop may have ended by then.
    /// If the system refuses a thread, `failed` makes the answer from the reason.
    fn start(
        &self,
        work: impl FnOnce(&Sender<Message>) + Send + 'static,
        failed: impl FnOnce(String) -> Message,
    ) {
        let sender = self.sender.clone();
        let thread = thread::Builder::new().spawn(move || work(&sender));
        if let Err(error) = thread {
            let message = failed(format!("no new thread: {error}"));
            let _ = self.sender.send(message); // the loop holds the other end
        }
    }

    fn job(&mut self, job: Job) {
        let page = job.page.clone();
        let setup = self.app.setup();
        let screen = page.screen().and_then(|id| setup.screen(id));
        let step = screen.map(|(screen, manifest)| step(setup, screen, manifest, job.now));
        let name = job.photo.clone().unwrap_or_default();
        let (request, shown) = match self.request(job) {
            Ok(request) => request,
            Err(error) => return self.photo_failed(&page, &name, &error),
        };
        let job = PanelJob {
            page,
            step,
            request: Arc::new(request),
            shown,
        };
        let is_page = |asker: &mut Asker| matches!(asker, Asker::Page(_));
        let pages: Vec<_> = self.askers.extract_if(.., is_page).collect();
        if !pages.is_empty() {
            let print = fingerprint(&job.request, step);
            let turn = self.app.setup().settings.rotation;
            let is_same = |(_, shown, before): (u64, u64, Turn)| (shown, before) == (print, turn);
            let draws = !self.shown.is_some_and(is_same);
            pages.into_iter().for_each(|asker| asker.hear(draws));
        }
        match self.is_working {
            true => self.next = Some(job),
            false => self.start_job(job),
        }
    }

    fn start_job(&mut self, job: PanelJob) {
        self.is_working = true;
        let PanelJob {
            page,
            step,
            request,
            shown,
        } = job;
        let program = self.program.clone();
        let screen = page.name().to_owned();
        let drawn = {
            let request = request.clone();
            let page = page.clone();
            move |result, took| Message::Drawn {
                page,
                step,
                request,
                result,
                took,
            }
        };
        let failed = drawn.clone();
        self.start(
            move |sender| {
                let alone = job::alone();
                let start = Instant::now();
                let result = catch_unwind(AssertUnwindSafe(|| draw(&program, &request, shown)));
                let result = result.unwrap_or(Err(JobError::Crashed));
                let took = start.elapsed();
                drop(alone);
                let picture = result.clone().ok().zip(step);
                let _ = sender.send(drawn(result, took));
                if let Some(((reply, pixels), step)) = picture {
                    let _ = sender.send(tile(screen, &request, step, reply, pixels));
                }
            },
            |error| failed(Err(JobError::NotStarted(error)), Duration::ZERO),
        );
    }

    fn drawn(
        &mut self,
        page: &Page,
        step: Option<Step>,
        request: &JobRequest,
        result: Result<(JobReply, Vec<u8>), JobError>,
        took: Duration,
    ) {
        let (reply, pixels) = match result {
            Ok(picture) => picture,
            Err(error) => return self.failed(page, error),
        };
        let name = page
            .screen()
            .map_or(page.name().to_owned(), |id| self.name(id));
        if let Some(screen) = page.screen() {
            // With a wrong value it is drawn, but not as the person wants it.
            let misfit = misfit(self.app.setup(), screen).map(|(_, cause)| cause);
            self.trouble(Topic::Screen(screen.to_owned()), misfit);
        }
        for problem in &reply.problems {
            (self.report)(Report::Problem(format!("{name}: {problem}")));
        }
        self.frame = (!pixels.is_empty()).then(|| {
            let page = Frame {
                width: reply.width,
                height: reply.height,
                palette: request.surface.palette,
                pixels,
            };
            page.with_edge(request.edge)
        });
        if self.frame.is_none() {
            (self.report)(Report::Empty(format!("{name}: nothing to show")));
        }
        let turn = self.app.setup().settings.rotation;
        let picture = self.frame.as_ref().map(|frame| hash(frame, turn));
        let effects = self.decide(Event::Job(Ok(Drawn {
            picture,
            state: reply.state.clone(),
            items: reply.items.clone(),
            page: reply.page,
            pages: reply.pages,
        })));
        let is_shown = self.shown.is_some_and(|(shown, ..)| Some(shown) == picture);
        let will_be = effects
            .iter()
            .any(|effect| matches!(effect, Effect::Show { .. }));
        if let Some(picture) = picture.filter(|_| is_shown || will_be) {
            self.shown = Some((picture, print_of(request, &reply, step), turn));
        }
        if self.frame.is_some()
            && self.app.on_panel() == Some(page)
            && let Some(plugin) = self.plugin(page).cloned()
        {
            (self.report)(Report::Drawn {
                page,
                plugin: &plugin,
                request,
                reply: &reply,
                took,
            });
        }
        self.carry_out(effects);
    }

    /// A job for the panel has failed.
    fn failed(&mut self, page: &Page, error: JobError) {
        if let Some(screen) = page.screen() {
            let topic = Topic::Screen(screen.to_owned());
            self.trouble(topic, Some((&error).into()));
        }
        (self.report)(Report::Failed {
            page,
            error: &error,
        });
        self.tell(Event::Job(Err(error)));
    }

    fn shown(&mut self, fast: bool, result: Result<Duration, String>) {
        (self.report)(match &result {
            Ok(took) => Report::Shown { fast, took: *took },
            Err(error) => Report::Problem(format!("panel: {error}")),
        });
        let ok = result.is_ok();
        let cause = result.err().map(|error| Cause::new(Kind::Plain, error));
        self.trouble(Topic::Panel, cause);
        if ok {
            // After a failure nobody knows what the panel shows.
            let page = self.app.on_panel();
            let has_code = page.is_some_and(|page| page.screen().is_none());
            lock(&self.auth).on_panel(has_code);
            if self.showing.is_some() {
                self.told = self.showing.take();
            }
        } else {
            self.shown = None;
        }
        self.tell(Event::Shown { ok });
    }

    /// Without another job the picture stays, unless something is still on its way.
    fn answer_askers(&mut self) {
        if self.is_busy || self.askers.is_empty() {
            return;
        }
        let has_clock = (self.clock)().wall.is_some();
        let may_draw = self.app.is_busy() || self.app.awaits_page();
        let setup = self.app.setup();
        let screens = setup.settings.screens.iter();
        let screens = screens.filter_map(|screen| setup.screen(&screen.id));
        let mut needed =
            screens.flat_map(|(screen, manifest)| feeds(&setup.settings, screen, manifest));
        let awaits = needed.any(|(feed, _)| {
            let has_come = self.app.has_data(&feed) || self.missing.contains_key(&feed);
            !has_come
        });
        for asker in mem::take(&mut self.askers) {
            match &asker {
                _ if !has_clock => {}
                // It has the time to wait for the data of the picture.
                Asker::Program(_) if may_draw => self.askers.push(asker),
                Asker::Page(_) if awaits => {}
                _ => asker.hear(false),
            }
        }
    }

    /// Without a cause it is over.
    fn trouble(&mut self, topic: Topic, cause: Option<Cause>) {
        let is_known = match &cause {
            Some(cause) => self.troubles.insert(topic.clone(), cause.kind).is_some(),
            None => self.troubles.remove(&topic).is_some(),
        };
        if cause.is_some() || is_known {
            let kept = match &topic {
                Topic::Data(feed) => self.data.fetched.get(feed).copied(),
                _ => None,
            };
            (self.report)(Report::Trouble { topic, cause, kept });
        }
    }

    /// Those of screens, data and calendars that no longer belong to the list, and values that fit
    /// now: the panel need not show their screen soon.
    fn end_old_troubles(&mut self) {
        let setup = self.app.setup();
        let screens = setup.settings.screens.iter();
        let screens = screens.filter_map(|screen| setup.screen(&screen.id));
        let mut topics = BTreeSet::new();
        for (screen, manifest) in screens {
            topics.insert(Topic::Screen(screen.id.clone()));
            let feeds = feeds(&setup.settings, screen, manifest).into_iter();
            topics.extend(feeds.map(|(feed, _)| Topic::Data(feed)));
        }
        if topics.contains(&Topic::Data(Feed::Calendars)) {
            let calendars = setup.settings.calendars.iter();
            topics.extend(calendars.map(|its| Topic::Calendar(its.name.clone())));
        }
        let is_old = |(topic, kind): &(&Topic, &Kind)| {
            if let (Topic::Screen(screen), Kind::Setting) = (topic, kind) {
                return misfit(setup, screen).is_none();
            }
            let belongs = matches!(
                topic,
                Topic::Screen(_) | Topic::Data(_) | Topic::Calendar(_)
            );
            belongs && !topics.contains(topic)
        };
        let old = self.troubles.iter().filter(is_old);
        let old: Vec<_> = old.map(|(topic, _)| topic.clone()).collect();
        old.into_iter().for_each(|topic| self.trouble(topic, None));
    }

    fn start_fetch(&mut self, feed: Feed) {
        let (supply, setup) = (self.supply.clone(), self.app.setup().clone());
        let (setups, now) = (self.setups, (self.clock)().wall);
        let fetched = move |feed, delivery| Message::Fetched {
            feed,
            setup: setups,
            delivery,
        };
        let same = feed.clone();
        self.start(
            move |sender| {
                let delivery = supply_one(&supply, &feed, &setup, now);
                let _ = sender.send(fetched(feed, delivery));
            },
            move |error| {
                let cause = Cause::new(Kind::NoAnswer, error);
                let delivery = Delivery::of(&same, Err(cause));
                fetched(same, delivery)
            },
        );
    }

    fn fetched(&mut self, feed: Feed, delivery: Delivery) {
        let now = (self.clock)().wall;
        let Delivery {
            value,
            pictures,
            mut problems,
        } = delivery;
        let kept = value.map(|value| self.data.keep_with(&feed, value, pictures, now));
        let ok = matches!(kept, Some(Ok(())));
        if ok && feed == Feed::Calendars {
            self.report_calendars();
        }
        if let Some(Err(cause)) = kept {
            problems.push((Topic::Data(feed.clone()), cause));
        }
        self.missing.remove(&feed);
        let is_over = |topic: &&Topic| {
            let belongs = match topic {
                Topic::Data(its) => *its == feed,
                Topic::Calendar(_) => feed == Feed::Calendars,
                _ => false,
            };
            belongs && problems.iter().all(|(other, _)| other != *topic)
        };
        let over: Vec<_> = self.troubles.keys().filter(is_over).cloned().collect();
        over.into_iter().for_each(|topic| self.trouble(topic, None));
        let reasons = self.reasons(&feed, &problems);
        if !ok && !self.app.has_data(&feed) {
            self.missing.insert(feed.clone(), reasons.join("; "));
        }
        for ((topic, cause), reason) in problems.into_iter().zip(reasons) {
            self.trouble(topic, Some(cause));
            (self.report)(Report::Problem(reason));
        }
        (self.report)(Report::Missing(&self.missing));
        self.tell(Event::Data { feed, ok });
    }

    fn report_calendars(&mut self) {
        let (now, zone) = ((self.clock)().wall, self.app.setup().zone());
        (self.report)(Report::Calendars {
            calendars: self.data.coming_events(now, &zone),
            opened: &self.data.calendars_fetched,
        });
    }

    /// What did not come of a feed, in lines for the log.
    fn reasons(&self, feed: &Feed, problems: &[(Topic, Cause)]) -> Vec<String> {
        let reason = |(topic, cause): &(Topic, Cause)| {
            let name = match (topic, feed) {
                (Topic::Calendar(name), _) => format!("calendar `{name}`"),
                (_, Feed::Weather(None)) => "weather".to_owned(),
                (_, Feed::Weather(Some(screen))) => format!("weather of `{screen}`"),
                (_, Feed::Air(None)) => "air".to_owned(),
                (_, Feed::Air(Some(screen))) => format!("air of `{screen}`"),
                (_, Feed::Calendars) => "calendars".to_owned(),
                (_, Feed::Source { screen, name }) => {
                    format!("{}: source `{name}`", self.name(screen))
                }
            };
            format!("{name}: {}", cause.text)
        };
        problems.iter().map(reason).collect()
    }

    /// The plugin of a screen, with the screen's id if it is another.
    fn name(&self, screen: &str) -> String {
        match self.app.setup().screen(screen) {
            Some((_, manifest)) if manifest.id != screen => format!("{} `{screen}`", manifest.id),
            _ => screen.to_owned(),
        }
    }
}

impl Asker {
    fn hear(self, draws: bool) {
        let (Asker::Page(word) | Asker::Program(word)) = self;
        word(draws);
    }
}

/// Shows one picture after the other on a thread of its own, which ends with the loop.
fn start_display<'scope>(
    scope: &'scope Scope<'scope, '_>,
    mut display: Box<dyn Display>,
    sender: Sender<Message>,
) -> Sender<(Frame, Turn, bool)> {
    let (frames, receiver) = channel::<(Frame, Turn, bool)>();
    scope.spawn(move || {
        for (frame, turn, fast) in receiver {
            let start = Instant::now();
            let result = catch_unwind(AssertUnwindSafe(|| display.show(&frame, turn, fast)));
            let result = result.unwrap_or_else(|panic| Err(reason(panic)));
            let result = result.map(|()| start.elapsed());
            let _ = sender.send(Message::Shown { fast, result }); // the loop may have ended
        }
    });
    frames
}

/// Home has something of every screen, and one that takes too much must not spoil it: then there are
/// only the titles.
fn draw(
    program: &Path,
    request: &JobRequest,
    shown: Option<Shown>,
) -> Result<(JobReply, Vec<u8>), JobError> {
    let result = job::run(program, request, shown);
    let Err(error) = &result else {
        return result;
    };
    if request.parts.is_empty() {
        return result;
    }
    let mut request = request.clone();
    for part in &mut request.parts {
        *part = Part {
            title: mem::take(&mut part.title),
            button: part.button.take(),
            presses: part.presses,
            ..Part::default()
        };
    }
    let (mut reply, picture) = job::run(program, &request, None)?;
    let problem = format!("only the titles are there: {error}");
    reply.problems.push(problem);
    Ok((reply, picture))
}

/// A panic is a problem too.
fn supply_one(supply: &Supply, feed: &Feed, setup: &Setup, now: Option<Timestamp>) -> Delivery {
    let delivery = catch_unwind(AssertUnwindSafe(|| supply(feed, setup, now)));
    delivery.unwrap_or_else(|panic| {
        let cause = Cause::new(Kind::Stopped, reason(panic));
        Delivery::of(feed, Err(cause))
    })
}

fn reason(panic: Box<dyn Any + Send>) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| text.to_string());
    let text = text.or_else(|| panic.downcast_ref::<String>().cloned());
    format!("stopped unexpectedly: {}", text.unwrap_or_default())
}

/// The same picture upside down is another one for the panel.
fn hash(frame: &Frame, turn: Turn) -> u64 {
    let mut hasher = DefaultHasher::new();
    let kind = (frame.palette as u8, turn as u8);
    (frame.width, frame.height, kind, &frame.pixels).hash(&mut hasher);
    hasher.finish()
}

fn tile(
    screen: String,
    request: &JobRequest,
    step: Step,
    reply: JobReply,
    pixels: Vec<u8>,
) -> Message {
    Message::Tile {
        screen,
        print: print_of(request, &reply, Some(step)),
        png: png(&reply, pixels, request),
    }
}

/// The `fingerprint` of a picture that is there. The job may have changed the state.
fn print_of(request: &JobRequest, reply: &JobReply, step: Option<Step>) -> u64 {
    let request = JobRequest {
        state: reply.state.clone(),
        ..request.clone()
    };
    fingerprint(&request, step)
}

fn json(data: &impl Serialize) -> Value {
    serde_json::to_value(data).expect("shared data always become JSON")
}

const NO_CLOCK: &str = "the clock is not set";

/// Held while the reply of a source is read. That can take many times the memory of what comes of it,
/// and a plugin can ask all of its sources at once.
static READING: Mutex<()> = Mutex::new(());

/// Data from the network. Scripts of plugins ask in the `workshop`.
pub fn live(fetch: Arc<dyn Fetch>, workshop: Workshop) -> Supply {
    let kept = Known::default();
    Arc::new(move |feed, setup, now| match (feed, now) {
        (Feed::Calendars, Some(now)) => {
            let around = Around {
                fetch: &*fetch,
                accounts: &setup.settings.accounts,
                data: &workshop.folder,
                lang: setup.settings.language(),
                place: &setup.zone(),
                now,
                kept: &kept,
            };
            let (calendars, broken) = load_all(&around, &setup.settings.calendars);
            let problems = broken.into_iter();
            Delivery {
                value: calendars.map(|calendars| json(&calendars)),
                pictures: Vec::new(),
                problems: problems
                    .map(|(name, broken)| (Topic::Calendar(name), broken.into()))
                    .collect(),
            }
        }
        (Feed::Source { screen, name }, Some(now)) if is_script(setup, screen, name) => {
            let silent = &mut |_: &str| ();
            let loaded = load(&*fetch, &workshop, setup, (screen, name), now, silent);
            let (loaded, pictures) = match loaded {
                Ok(loaded) => (Ok(loaded.value), loaded.pictures),
                Err(cause) => (Err(cause), Vec::new()),
            };
            Delivery {
                pictures,
                ..Delivery::of(feed, loaded)
            }
        }
        (Feed::Source { screen, name }, None) if is_script(setup, screen, name) => {
            Delivery::of(feed, Err(Cause::new(Kind::Plain, NO_CLOCK)))
        }
        _ => Delivery::of(feed, ask(&*fetch, feed, setup, now)),
    })
}

/// Whether the source of this screen is a function `load`.
fn is_script(setup: &Setup, screen: &str, name: &str) -> bool {
    let sources = setup.screen(screen).map(|(_, manifest)| &manifest.sources);
    let source = sources.and_then(|sources| sources.iter().find(|its| its.name == name));
    source.is_some_and(|source| source.load().is_some())
}

/// What comes as a whole or not at all.
pub(crate) fn ask(
    fetch: &dyn Fetch,
    feed: &Feed,
    setup: &Setup,
    now: Option<Timestamp>,
) -> Result<Value, Cause> {
    let unreadable = |error: String| Cause::new(Kind::Unreadable, error);
    let no_clock = || Cause::new(Kind::Plain, NO_CLOCK);
    let no_place = || Cause::new(Kind::Setting, "the settings have no place");
    match feed {
        Feed::Weather(screen) => {
            let place = setup.place(screen.as_deref()).ok_or_else(no_place)?;
            let reply = fetch.fetch(&open_meteo::request(place))?;
            let weather = open_meteo::read(&reply, place).map_err(unreadable)?;
            Ok(json(&weather))
        }
        Feed::Air(screen) => {
            let place = setup.place(screen.as_deref()).ok_or_else(no_place)?;
            let reply = fetch.fetch(&air::request(place))?;
            let air = air::read(&reply, place).map_err(unreadable)?;
            Ok(json(&air))
        }
        Feed::Calendars => Err(no_clock()),
        Feed::Source { screen, name } => {
            let gone = || Cause::new(Kind::Plain, "its screen is not in the list");
            let (screen, manifest) = setup.screen(screen).ok_or_else(gone)?;
            let locale = setup.settings.locale_of(screen, manifest);
            let secrets = Secrets::of(screen, spellings);
            let read = || {
                let request = for_source(manifest, name, screen, &locale)?;
                let reply = fetch.fetch(&request)?;
                let _alone = lock(&READING);
                match request.format {
                    Format::Json if count_values(&reply) > MOST_VALUES => {
                        Err(unreadable(data::too_large()))
                    }
                    Format::Json => serde_json::from_slice(&reply)
                        .map_err(|error| unreadable(format!("no JSON: {error}"))),
                    Format::Text => Ok(String::from_utf8_lossy(&reply).into()),
                    Format::Calendar => {
                        let zone = setup.zone_of(screen, manifest);
                        let now = now.ok_or_else(no_clock)?;
                        let events = ical::coming(&reply, name, &zone, now).map_err(unreadable)?;
                        Ok(json(&events))
                    }
                }
            };
            match read() {
                Ok(mut value) => {
                    secrets.hide_in(&mut value);
                    Ok(value)
                }
                Err(cause) => Err(Cause {
                    text: secrets.hide(cause.text),
                    ..cause
                }),
            }
        }
    }
}

/// What `data::size` says of some JSON, without reading it. Letters are not counted, and an empty list
/// or object has one too many.
fn count_values(json: &[u8]) -> usize {
    let (mut count, mut in_text, mut is_escaped) = (1, false, false);
    for byte in json {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = true,
            b'"' => in_text = !in_text,
            b',' | b'[' if !in_text => count += 1,
            b'{' if !in_text => count += OBJECT,
            _ => {}
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process::Command;

    use inkberry_core::data::{Place, Shared};
    use inkberry_core::image::{Edge, Palette};
    use inkberry_core::panel::Panel;
    use inkberry_core::settings::{Calendar, Link, Source};
    use serde_json::json;

    use super::*;
    use crate::plugins::open;
    use crate::themes;
    use inkberry_core::app;
    use jiff::Timestamp;

    const LIST: &str = include_str!("../starter/list.toml");

    /// Weather alone, with a source of its own in place of the air.
    fn setup() -> (Setup, Plugins) {
        let mut plugin = open("weather").unwrap();
        let manifest = Arc::make_mut(&mut plugin.manifest);
        manifest.uses.retain(|shared| *shared == Shared::Weather);
        manifest.sources = serde_json::from_value(serde_json::json!([
            { "name": "rates", "url": "https://example.com", "format": "json", "every": "1h" }
        ]))
        .unwrap();
        let mut settings = Settings::parse(LIST, &themes::names()).unwrap();
        settings.screens.truncate(1);
        let setup = Setup {
            settings,
            plugins: [("weather".to_owned(), plugin.manifest.clone())].into(),
            panel: Panel {
                width: 800,
                height: 480,
                edge: Edge::default(),
                dot_um: 199,
                most_margin: 15,
                palette: Palette::Mono,
                buttons: Vec::new(),
                normal: Duration::ZERO,
                fast: None,
                min_interval: Duration::ZERO,
                light: false,
            },
        };
        (setup, [("weather".to_owned(), Arc::new(plugin))].into())
    }

    /// A loop that nobody runs, with its queue.
    fn main_loop() -> (Loop, Receiver<Message>) {
        let (setup, plugins) = setup();
        let (sender, messages) = channel();
        let main = Loop {
            app: App::new(setup, BTreeMap::new()),
            plugins,
            own: plugins::own(),
            setups: 0,
            data: Data::default(),
            missing: BTreeMap::new(),
            troubles: BTreeMap::new(),
            list: Default::default(),
            resting: BTreeSet::new(),
            is_drawing_soon: false,
            is_working: false,
            next: None,
            album: Album::new(None),
            colors: Vec::new(),
            entries: BTreeMap::new(),
            asks: BTreeMap::new(),
            last_number: 0,
            drafts: Drafts::default(),
            frame: None,
            shown: None,
            is_busy: false,
            askers: Vec::new(),
            frames: channel().0,
            auth: Arc::new(Mutex::new(Auth::new(Vec::new()))),
            host: "inkberry".to_owned(),
            address: None,
            find_address: Box::new(|| None),
            tells: false,
            is_untold: false,
            showing: None,
            told: None,
            program: PathBuf::from("no such program"),
            supply: Arc::new(|feed, _, _| {
                let value = match feed {
                    Feed::Weather(_) | Feed::Air(_) => sample(),
                    Feed::Calendars => json!(Calendars::default()),
                    Feed::Source { .. } => 5.into(),
                };
                Delivery::of(feed, Ok(value))
            }),
            clock: Box::new(|| Now {
                steady: Duration::ZERO,
                wall: Some("2026-12-29T05:15:00Z".parse().unwrap()),
            }),
            report: Box::new(|_| {}),
            check: false,
            sender,
        };
        (main, messages)
    }

    /// The recorded weather.
    fn sample() -> Value {
        let sample = &open("weather").unwrap().samples[0].1;
        let mut sample: Value = serde_json::from_str(sample).unwrap();
        sample["data"]["weather"].take()
    }

    /// Brings both kinds of data, which starts the first job.
    fn fetch_all(main: &mut Loop) {
        let rates = Feed::Source {
            screen: "weather".to_owned(),
            name: "rates".to_owned(),
        };
        main.tell(Event::Tick);
        for (feed, value) in [(Feed::Weather(None), sample()), (rates, 5.into())] {
            main.take(arrived(main.setups, feed, value));
        }
    }

    fn arrived(setup: u64, feed: Feed, value: Value) -> Message {
        let delivery = Delivery::of(&feed, Ok(value));
        Message::Fetched {
            feed,
            setup,
            delivery,
        }
    }

    #[test]
    fn data_that_no_screen_needs_are_dropped() {
        let (mut main, _messages) = main_loop();
        fetch_all(&mut main);
        let renew = |main: &mut Loop, setup: Setup| {
            main.take(Message::Setup {
                setup: Box::new(setup),
                plugins: self::setup().1,
                states: None,
                answer: None,
            });
            (main.data.weather.len(), main.data.sources.len())
        };
        assert_eq!(renew(&mut main, setup().0), (1, 1));
        let mut empty = setup().0;
        empty.settings.screens.clear();
        assert_eq!(renew(&mut main, empty), (0, 0));
    }

    /// They stay in the memory together, and every picture has copies of all of them.
    #[test]
    fn the_sources_of_a_screen_have_one_limit() {
        let of = |screen: &str, name: &str| Feed::Source {
            screen: screen.to_owned(),
            name: name.to_owned(),
        };
        let numbers = |count: usize| Value::from(vec![0; count - 1]);
        let mut data = Data::default();
        let mut keep = |feed: &Feed, value: Value| data.keep(feed, value, None).is_ok();
        assert!(keep(&of("one", "a"), numbers(20_000)));
        assert!(!keep(&of("one", "b"), numbers(10_001)));
        assert!(keep(&of("one", "b"), numbers(10_000)));
        assert!(
            keep(&of("one", "a"), numbers(20_000)),
            "it takes its own place"
        );
        assert!(keep(&of("two", "a"), numbers(30_000)));
        // Letters and objects count as what they take.
        let mut data = Data::default();
        let mut keep = |value: Value| data.keep(&of("one", "a"), value, None).is_ok();
        assert!(keep("a".repeat(1 << 20).into()));
        assert!(!keep("a".repeat(2 << 20).into()));
        assert!(keep(json!(vec![json!({ "a": 0 }); 2727])));
        assert!(!keep(json!(vec![json!({ "a": 0 }); 2728])));
        assert_eq!(count_values(b"[{\"a\":0},{\"b\":[1,\"{,[\"]}]"), 25);
    }

    #[test]
    fn each_place_has_its_weather() {
        let (mut main, _messages) = main_loop();
        let mut setup = setup().0;
        let mut there = setup.settings.screens[0].clone();
        there.id = "there".to_owned();
        there.place = Some(Place {
            name: "Tokyo".to_owned(),
            latitude: 35.69,
            longitude: 139.69,
            time_zone: "Asia/Tokyo".to_owned(),
        });
        setup.settings.screens.push(there);
        main.app = App::new(setup.clone(), BTreeMap::new());
        fetch_all(&mut main);
        let mut elsewhere = sample();
        elsewhere["place"] = "Tokyo".into();
        let there = Feed::Weather(Some("there".to_owned()));
        main.take(arrived(main.setups, there.clone(), elsewhere));

        // In Tokyo it is the next day already.
        let now = "2026-12-29T16:00:00Z".parse().unwrap();
        let seen = |screen: &str| {
            let (screen, manifest) = setup.screen(screen).unwrap();
            let weather = main.data.of(&setup, screen, manifest, now)["weather"].clone();
            let first = weather["days"][0]["date"].as_str().unwrap().to_owned();
            (weather["place"].as_str().unwrap().to_owned(), first)
        };
        let expected = |place: &str, day: &str| (place.to_owned(), day.to_owned());
        assert_eq!(seen("weather"), expected("Berlin", "2026-12-29"));
        assert_eq!(seen("there"), expected("Tokyo", "2026-12-30"));

        main.data.retain(|feed| *feed != there);
        assert!(main.data.has(&Feed::Weather(None)) && !main.data.has(&there));
    }

    #[test]
    fn one_calendar_fails_beside_the_others() {
        let (mut main, _messages) = main_loop();
        let (seen, reports) = channel();
        main.report = Box::new(move |report| {
            let text = match report {
                Report::Trouble { topic, cause, .. } => {
                    format!(
                        "{topic:?} {}",
                        cause.map_or(String::new(), |cause| cause.text)
                    )
                }
                Report::Problem(text) => text,
                Report::Missing(missing) => format!("{} missing", missing.len()),
                _ => return,
            };
            seen.send(text).unwrap();
        });
        let mut deliver = |value: Option<Calendars>, failed: &[&str]| {
            let cause = || Cause::new(Kind::Gone, "404");
            let failed = failed.iter().map(|&name| Topic::Calendar(name.to_owned()));
            main.take(Message::Fetched {
                feed: Feed::Calendars,
                setup: 0,
                delivery: Delivery {
                    value: value.map(|value| json!(value)),
                    pictures: Vec::new(),
                    problems: failed.map(|topic| (topic, cause())).collect(),
                },
            });
            reports.try_iter().collect::<Vec<_>>()
        };
        let work = ["Calendar(\"Work\") 404", "calendar `Work`: 404"];
        let some = deliver(Some(Calendars::default()), &["Work"]);
        assert_eq!(some, [&work[..], &["0 missing"]].concat());
        let home = ["Calendar(\"Home\") 404", "calendar `Home`: 404"];
        let over = ["Calendar(\"Work\") "];
        let none = deliver(None, &["Home"]);
        assert_eq!(none, [&over[..], &home, &["1 missing"]].concat());
        let all = deliver(Some(Calendars::default()), &[]);
        assert_eq!(all, ["Calendar(\"Home\") ", "0 missing"]);
    }

    #[test]
    fn calendars_are_kept_like_weather() {
        let (mut main, _messages) = main_loop();
        let mut setup = setup().0;
        let link = Link::new("https://a.example/secret").unwrap();
        let name = "Work".to_owned();
        setup.settings.calendars = vec![Calendar {
            name,
            source: Source::Link(link),
        }];
        let weather = setup.plugins.get_mut("weather").unwrap();
        Arc::make_mut(weather).uses.push(Shared::Calendars);
        main.app = App::new(setup.clone(), BTreeMap::new());
        fetch_all(&mut main);
        let event = |title: &str, day: &str| json!({ "calendar": "Work", "title": title, "first": day, "last": day });
        let events = [event("Over", "2026-12-28"), event("Today", "2026-12-29")];
        let calendars = json!({ "names": ["Work"], "missing": [], "events": events });
        main.take(arrived(main.setups, Feed::Calendars, calendars));
        assert!(main.data.has(&Feed::Calendars));

        let now = "2026-12-29T05:15:00Z".parse().unwrap();
        let (screen, manifest) = setup.screen("weather").unwrap();
        let of = |data: &Data| data.of(&setup, screen, manifest, now);
        let seen = of(&main.data)["calendars"].clone();
        assert_eq!(seen["names"], json!(["Work"]));
        assert_eq!(seen["events"].as_array().unwrap().len(), 1);
        assert_eq!(seen["events"][0]["title"], "Today");

        let mut copy = Data::default();
        copy.copy(&Feed::Calendars, &main.data);
        assert_eq!(of(&copy)["calendars"], seen);
        copy.retain(|feed| *feed != Feed::Calendars);
        assert!(!copy.has(&Feed::Calendars));
    }

    #[test]
    fn the_oldest_feed_counts() {
        let rates = || Feed::Source {
            screen: "weather".to_owned(),
            name: "rates".to_owned(),
        };
        let time = |time: &str| -> Timestamp { format!("2026-12-{time}:00Z").parse().unwrap() };
        let fetched_at = |main: &mut Loop, feed: Feed, value: Value, at: &str| {
            let wall = Some(time(at));
            main.clock = Box::new(move || Now {
                steady: Duration::ZERO,
                wall,
            });
            main.take(arrived(0, feed, value));
        };
        let expect = |main: &Loop, now: &str, from: Option<&str>| {
            let (screen, manifest) = main.app.setup().screen("weather").unwrap();
            let settings = &main.app.setup().settings;
            let found = main.data.old_since(settings, screen, manifest, time(now));
            assert_eq!(found, from.map(time), "{now}");
        };

        // Rates come every hour, the weather every half.
        let (mut main, _messages) = main_loop();
        fetched_at(&mut main, rates(), 5.into(), "29T07:40");
        fetched_at(&mut main, Feed::Weather(None), sample(), "29T08:15");
        expect(&main, "29T09:15", None);
        expect(&main, "29T09:20", Some("29T08:15"));
        expect(&main, "29T09:50", Some("29T07:40"));

        let (mut main, _messages) = main_loop();
        let mut setup = setup().0;
        let weather = setup.plugins.get_mut("weather").unwrap();
        Arc::make_mut(weather).sources[0].every_minutes = 6 * 60;
        main.app = App::new(setup, BTreeMap::new());
        fetched_at(&mut main, rates(), 5.into(), "29T07:40");
        expect(&main, "29T18:40", None);
        expect(&main, "29T20:40", Some("29T07:40"));
    }

    #[test]
    fn states_and_times_are_reported() {
        let (mut main, _messages) = main_loop();
        let (seen, reports) = channel();
        main.report = Box::new(move |report| {
            let text = match report {
                Report::State { screen, state } => format!("{screen}: {}", json(state)),
                Report::Showing { fast, .. } => format!("showing, fast: {fast}"),
                Report::Shown { fast, took } => format!("fast: {fast}, {took:?}"),
                _ => return,
            };
            seen.send(text).unwrap();
        });
        let state = Map::from_iter([("n".to_owned(), 1.into())]);
        let screen = "weather".to_owned();
        main.carry_out(vec![Effect::Save { screen, state }]);
        main.frame = Some(Frame {
            width: 1,
            height: 1,
            palette: Palette::Mono,
            pixels: vec![0],
        });
        main.carry_out(vec![Effect::Show { fast: true }]);
        main.take(Message::Shown {
            fast: true,
            result: Ok(Duration::from_secs(10)),
        });
        main.take(Message::Shown {
            fast: true,
            result: Err("no panel".to_owned()),
        });
        let reports: Vec<_> = reports.try_iter().collect();
        let expected = [
            "weather: {\"n\":1}",
            "showing, fast: true",
            "fast: true, 10s",
        ];
        assert_eq!(reports, expected);
    }

    /// Whoever hears what has come of a press finds it in `Live` already.
    #[test]
    fn a_picture_on_its_way_is_reported_first() {
        let (mut main, messages) = main_loop();
        let (seen, reports) = channel();
        main.report = Box::new(move |report| {
            let text = match report {
                Report::Busy(is_busy) => format!("busy: {is_busy}"),
                Report::Light(on) => format!("light: {on}"),
                Report::Blink(_) => "blink".to_owned(),
                _ => return,
            };
            seen.send(text).unwrap();
        });
        fetch_all(&mut main);
        let drawn = messages
            .iter()
            .find(|its| matches!(its, Message::Drawn { .. }));
        main.take(drawn.unwrap()); // there is no program that could draw
        main.tell(Event::Command(app::Command::Refresh));
        let reports: Vec<_> = reports.try_iter().collect();
        let expected = [
            "busy: true",
            "busy: false",
            "blink",
            "busy: true",
            "light: true",
        ];
        assert_eq!(reports, expected);
    }

    #[test]
    fn a_refresh_is_timed() {
        struct Slow;
        impl Display for Slow {
            fn show(&mut self, _: &Frame, _: Turn, _: bool) -> Result<(), String> {
                thread::sleep(Duration::from_millis(50));
                Ok(())
            }
        }
        let (sender, messages) = channel();
        let frame = Frame {
            width: 1,
            height: 1,
            palette: Palette::Mono,
            pixels: vec![0],
        };
        thread::scope(|scope| {
            let frames = start_display(scope, Box::new(Slow), sender);
            frames.send((frame, Turn::None, true)).unwrap();
        });
        let Ok(Message::Shown {
            fast: true,
            result: Ok(took),
        }) = messages.recv()
        else {
            panic!("the refresh is over");
        };
        assert!(took >= Duration::from_millis(50), "{took:?}");
    }

    /// Asks for the only screen of the list, with a theme so that no other draft gives the same.
    fn draft(main: &mut Loop, theme: &str) -> Receiver<Result<Vec<u8>, String>> {
        let (answer, answers) = channel();
        let mut settings = main.app.setup().settings.clone();
        settings.screens[0].theme = Some(theme.to_owned());
        main.take(Message::Draft(Draft {
            settings: Some(Box::new(settings)),
            of: Subject::Screen("weather".to_owned()),
            photo: None,
            entry: None,
            answer: Box::new(move |result| answer.send(result).unwrap()),
        }));
        answers
    }

    /// Goes on until the first job runs.
    fn start_first_job(main: &mut Loop, messages: &Receiver<Message>) {
        main.tell(Event::Tick);
        while !main.is_working {
            main.take(messages.recv_timeout(Duration::from_secs(20)).unwrap());
        }
    }

    /// Hands over the end of the only job that runs. Every job ends at once, because there is no
    /// such program.
    fn end_job(main: &mut Loop, messages: &Receiver<Message>) -> &'static str {
        let mut job = None;
        // A second job would have ended by the end of the shorter time.
        while let Ok(message) = messages.recv_timeout(match job {
            None => Duration::from_secs(20),
            Some(_) => Duration::from_millis(100),
        }) {
            match message {
                Message::Drawn { .. } | Message::Drafted(_) => {
                    assert!(job.replace(message).is_none(), "two jobs at once");
                }
                _ => main.take(message),
            }
        }
        let job = job.expect("no job runs");
        let kind = match job {
            Message::Drawn { .. } => "panel",
            _ => "draft",
        };
        main.take(job);
        kind
    }

    #[test]
    fn the_panel_goes_first() {
        let (mut main, messages) = main_loop();
        start_first_job(&mut main, &messages);
        let drafts: Vec<_> = (0..4).map(|_| draft(&mut main, "board")).collect();
        assert_eq!(end_job(&mut main, &messages), "panel");
        // The refresh asks for a job while the first draft is drawn.
        main.take(Message::Event(Event::Command(app::Command::Refresh)));
        for expected in ["draft", "panel", "draft", "draft", "draft"] {
            assert_eq!(end_job(&mut main, &messages), expected);
        }
        assert!(drafts.iter().all(|draft| draft.try_recv().is_ok()));
    }

    /// Its samples are read here and not in a process of their own.
    #[test]
    fn a_draft_that_panics_leaves_the_loop_alone() {
        let (mut main, _messages) = main_loop();
        main.is_working = true;
        main.clock = Box::new(|| panic!("no such time"));
        let answer = draft(&mut main, "board").try_recv().unwrap();
        assert_eq!(answer.unwrap_err(), "stopped unexpectedly: no such time");
    }

    #[test]
    fn too_many_drafts_are_refused() {
        let (mut main, messages) = main_loop();
        start_first_job(&mut main, &messages);
        let drafts: Vec<_> = (0..13).map(|_| draft(&mut main, "board")).collect();
        let refused = drafts[12].try_recv().unwrap().unwrap_err();
        assert_eq!(refused, "too many pictures are waiting");
        assert!(drafts[..12].iter().all(|draft| draft.try_recv().is_err()));
        for expected in ["panel"].into_iter().chain(["draft"; 12]) {
            assert_eq!(end_job(&mut main, &messages), expected);
        }
    }

    #[test]
    fn the_picture_on_the_panel_is_a_tile() {
        let (mut main, _messages) = main_loop();
        fetch_all(&mut main);
        let setup = main.app.setup().clone();
        let job = main.app.draft(setup.clone(), "weather", (main.clock)());
        let (request, _) = main.request(job.unwrap()).unwrap();
        let reply = JobReply {
            width: 1,
            height: 1,
            picture_bytes: 1,
            state: Map::new(),
            items: Map::new(),
            page: 0,
            pages: 1,
            problems: Vec::new(),
        };
        let (screen, manifest) = setup.screen("weather").unwrap();
        let step = step(&setup, screen, manifest, request.now);
        let made = tile("weather".to_owned(), &request, step, reply, vec![0]);
        main.take(made);
        let (answer, answers) = channel();
        main.take(Message::Draft(Draft {
            settings: None,
            of: Subject::Screen("weather".to_owned()),
            photo: None,
            entry: None,
            answer: Box::new(move |result| answer.send(result).unwrap()),
        }));
        let png = answers.try_recv().unwrap().unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }

    /// Its time and its data are over, so nobody would ever ask for the older one.
    #[test]
    fn a_new_tile_of_a_screen_takes_the_place_of_the_old_one() {
        let (mut main, _messages) = main_loop();
        for print in 0..8 {
            main.take(Message::Tile {
                screen: ["weather", "card"][print as usize % 2].to_owned(),
                print,
                png: Vec::new(),
            });
        }
        assert_eq!(main.drafts.prints(), [6, 7]);
    }

    /// Starts itself again in a process that gets no new threads, because none has room for such a
    /// stack.
    #[test]
    fn without_a_thread_jobs_and_fetches_fail() {
        const STACK: &str = "RUST_MIN_STACK";
        const TOO_MUCH: &str = "1152921504606846976";
        if env::var(STACK).as_deref() != Ok(TOO_MUCH) {
            let name = "run::tests::without_a_thread_jobs_and_fetches_fail";
            let mut again = Command::new(env::current_exe().unwrap());
            let output = again
                .args([name, "--exact", "--nocapture"])
                .env(STACK, TOO_MUCH)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && text.contains("1 passed"),
                "{output:?}"
            );
            return;
        }
        let (mut main, messages) = main_loop();
        fetch_all(&mut main);
        let failed: Vec<_> = messages.try_iter().collect();
        assert!(
            matches!(
                failed[..],
                [
                    Message::Fetched {
                        delivery: Delivery { value: None, .. },
                        ..
                    },
                    Message::Fetched {
                        delivery: Delivery { value: None, .. },
                        ..
                    },
                    Message::Drawn { result: Err(_), .. },
                ]
            ),
            "{} answers",
            failed.len()
        );
        let (said, hears) = channel();
        let _answer = draws(move |draws| said.send(draws).unwrap());
        assert_eq!(hears.try_recv(), Ok(None));
    }
}
