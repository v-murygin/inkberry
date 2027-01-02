//! `inkberry dev`: a virtual panel in the browser, for work on plugins.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use std::{env, fs};

use axum::body::Bytes;
use inkberry_core::Map;
use inkberry_core::app::{Feed, Meaning, Now, Setup};
use inkberry_core::buttons::{Press, meaning};
use inkberry_core::data::{Place, Sample};
use inkberry_core::image::Palette;
use inkberry_core::load::PICTURE;
use inkberry_core::manifest::{InputKind, Manifest};
use inkberry_core::panel::{Panel, known};
use inkberry_core::settings::{Calendar, Role, Screen, Secret, Settings, Source, Turn, look};
use jiff::{SignedDuration, Timestamp};
use serde_json::Value;

use crate::fetch::{self, Reach, TIME_LIMIT};
use crate::job::{confine::CONFINES, own_program};
use crate::photos::MOST_PIXELS;
use crate::pictures::{self, Kept};
use crate::plugins::{self, Plugin, Plugins, open_beside, read_sample, title};
use crate::problems::{Cause, Kind};
use crate::run::{Delivery, Message, Outside, Report, Supply, Workshop, screen_title};
use crate::themes::{self, THEMES};
use crate::watch::Watch;
use crate::web::auth::Auth;
use crate::web::dev::{Field, Input, Page, Status, Switches, router};
use crate::web::live::{self, Live, VirtualPanel, lock};
use crate::web::{Limits, for_this_computer, serve};

/// Has the place for the live data of a single plugin.
pub(crate) const STARTER: &str = include_str!("../starter/list.toml");
/// How often to look for changed files.
const LOOK: Duration = Duration::from_millis(250);
const LOG_LINES: usize = 100;

/// Serves the page for a plugin, or for a list of screens in a `.toml` file. Returns only if that
/// is impossible.
pub fn run(name: &str, port: u16) -> Result<(), String> {
    let files = Files::open(name)?;
    let explain = |error| format!("port {port}: {error}");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|error| explain(error) + ". Choose another with --port")?;
    let port = listener.local_addr().map_err(explain)?.port(); // the real one instead of 0
    let address = format!("localhost:{port}");

    let mut plugins = files.plugins.values().map(|opened| &opened.plugin);
    let is_open = !CONFINES && plugins.any(|plugin| !plugin.is_ours && plugin.manifest.has_code());
    let dev = Dev::start(files, address.clone());
    let page = dev.page.clone();
    let (sender, inputs) = channel();
    thread::spawn(move || dev.follow(inputs));
    println!("Open http://{address}");
    if is_open {
        eprintln!("This computer does not shut plugins in. Run only scripts that you trust.");
    }
    let send = move |input| drop(sender.send(input)); // it fails only when the program ends
    let router = for_this_computer(router(page, send), port);
    serve(listener, router, Limits::default()).map_err(explain)
}

/// The list and the plugins as they were when they could last be read.
struct Files {
    /// None: a single plugin.
    list: Option<PathBuf>,
    /// Where plugins are looked for.
    folder: PathBuf,
    settings: Settings,
    /// By the names that the screens use.
    plugins: BTreeMap<String, Opened>,
    /// The plugins that are folders. No built-in one may take their place while an editor replaces
    /// a file.
    own: BTreeSet<String>,
}

struct Opened {
    plugin: Plugin,
    /// By their names.
    recordings: BTreeMap<String, Recording>,
}

#[derive(Clone, PartialEq)]
struct Recording {
    sample: Sample,
    place: Place,
    /// All that the samples of its plugin name.
    pictures: Vec<(String, Bytes)>,
}

/// The chosen recording of each plugin that has it.
type Recordings = BTreeMap<String, Recording>;

impl Files {
    fn open(name: &str) -> Result<Files, String> {
        let path = Path::new(name);
        let is_list = path.extension() == Some(OsStr::new("toml"));
        let mut settings =
            Settings::parse(STARTER, &themes::names()).expect("the starter's list is tested");
        if !is_list {
            settings.by_hand_minutes = 0; // a view stays while someone works on it
            settings.screens = vec![Screen {
                id: plugins::open(name)?.manifest.id.clone(),
                plugin: name.to_owned(),
                ..Screen::default()
            }];
        }
        let folder = match path.parent() {
            Some(parent) if is_list && parent == Path::new("") => Path::new("."),
            Some(parent) if is_list => parent,
            _ => Path::new(""),
        };
        let mut files = Files {
            list: is_list.then(|| path.to_owned()),
            folder: folder.to_owned(),
            settings,
            plugins: BTreeMap::new(),
            own: BTreeSet::new(),
        };
        match files.read() {
            errors if errors.is_empty() => Ok(files),
            errors => Err(errors.join("\n")),
        }
    }

    /// Reads everything again and gives the errors. What cannot be read stays as it was.
    fn read(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        match self.list.as_deref().map(read_list) {
            Some(Ok(settings)) => self.settings = settings,
            Some(Err(error)) => errors.push(error),
            None => {}
        }
        let mut plugins = BTreeMap::new();
        for Screen { plugin: id, .. } in &self.settings.screens {
            if plugins.contains_key(id) {
                continue;
            }
            if self.folder.join(id).join("plugin.toml").is_file() {
                self.own.insert(id.clone());
            }
            let old = self.plugins.remove(id);
            match open(&self.folder, id, self.own.contains(id)) {
                Ok(opened) => drop(plugins.insert(id.clone(), opened)),
                Err(error) => {
                    errors.push(error);
                    plugins.extend(old.map(|old| (id.clone(), old)));
                }
            }
        }
        self.plugins = plugins;
        errors
    }

    /// What the list sets in vain. The board would use the defaults without a word.
    fn misfits(&self) -> Vec<String> {
        let mut misfits = Vec::new();
        for screen in &self.settings.screens {
            let (Some(list), Some(opened)) = (&self.list, self.plugins.get(&screen.plugin)) else {
                continue;
            };
            let place = format!("{}, screen `{}`", list.display(), screen.id);
            let found = opened.plugin.manifest.misfits(&screen.settings);
            misfits.extend(found.iter().map(|misfit| format!("{place}: {misfit}")));
        }
        misfits
    }

    /// Those that have to be watched, also for plugins that cannot be read yet.
    fn folders(&self) -> Vec<PathBuf> {
        let screens = self.settings.screens.iter();
        let ids: BTreeSet<_> = screens.map(|screen| &screen.plugin).collect();
        let plugins = ids.into_iter().map(|id| self.folder.join(id));
        let list = self.list.iter().map(|_| self.folder.clone());
        list.chain(plugins).collect()
    }

    fn recordings(&self, name: &str) -> Recordings {
        let found = self.plugins.iter().filter_map(|(id, opened)| {
            let recording = opened.recordings.get(name)?;
            Some((id.clone(), recording.clone()))
        });
        found.collect()
    }

    /// Those to begin with: a single plugin has its first sample, a list has live data.
    fn switches(&self) -> Switches {
        let mut plugins = self.plugins.values();
        let sample = plugins.find_map(|opened| opened.recordings.keys().next());
        Switches {
            width: 800,
            height: 480,
            palette: Palette::Spectra6,
            lang: self.settings.language().to_owned(),
            theme: self.theme(),
            buttons: 4,
            slow: false,
            time: None,
            sample: sample.filter(|_| self.list.is_none()).cloned(),
        }
    }

    /// That of the first screen.
    fn theme(&self) -> String {
        let first = self.settings.screens.first();
        let first = first.and_then(|screen| {
            let opened = self.plugins.get(&screen.plugin)?;
            Some(look(screen, &opened.plugin.manifest, &themes::names()))
        });
        first.unwrap_or(THEMES[0].name).to_owned()
    }

    /// `recorded`: absent with live data.
    fn setup(&self, switches: &Switches, recorded: Option<&Recordings>) -> Setup {
        let mut settings = self.settings.clone();
        settings.lang = Some(switches.lang.clone());
        settings.rotation = Turn::None; // the page has a switch for the size
        if switches.theme != self.theme() {
            for screen in &mut settings.screens {
                screen.theme = Some(switches.theme.clone());
            }
        }
        let recording = recorded.and_then(|recorded| first(recorded, &settings.screens));
        if let Some(recording) = recording {
            settings.place = Some(recording.place.clone());
        }
        let recorded = recorded.and_then(|recorded| of_any(recorded, &settings, "calendars"));
        if let Some(calendars) = recorded {
            settings.calendars = same_names(&calendars);
        }
        let panel = switches.panel();
        if self.list.is_some() {
            use_last_button(&mut settings, &panel);
        } else {
            let mut plugins = self.plugins.values();
            let any = plugins.find_map(|opened| opened.recordings.values().next());
            if let Some(Recording { sample, .. }) = recording.or(any) {
                settings.screens[0].settings.clone_from(&sample.settings);
            }
        }
        for screen in &mut settings.screens {
            let Some(opened) = self.plugins.get(&screen.plugin) else {
                continue;
            };
            let mut secrets = secrets(&opened.plugin.manifest);
            secrets.append(&mut screen.secrets); // what the list says comes first
            screen.secrets = secrets;
        }
        let plugins = self.plugins.iter();
        Setup {
            settings,
            plugins: plugins
                .map(|(id, opened)| (id.clone(), opened.plugin.manifest.clone()))
                .collect(),
            panel,
        }
    }

    /// The files of the plugins, for the main loop. Of the photos only that of the chosen sample
    /// stays: a screen shows all that its plugin has.
    fn copies(&self, sample: Option<&str>) -> Plugins {
        let plugins = self.plugins.iter().map(|(id, opened)| {
            let recording = sample.and_then(|name| opened.recordings.get(name));
            let photo = recording.and_then(|recording| recording.sample.photo.as_ref());
            let mut plugin = opened.plugin.clone();
            plugin.pictures.retain(|(name, _)| Some(name) == photo);
            (id.clone(), Arc::new(plugin))
        });
        plugins.collect()
    }
}

fn read_list(path: &Path) -> Result<Settings, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Settings::parse(&text, &themes::names()).map_err(|error| format!("{}, {error}", path.display()))
}

fn open(folder: &Path, id: &str, is_own: bool) -> Result<Opened, String> {
    let plugin = match is_own {
        true => plugins::read(&folder.join(id)),
        false => open_beside(folder, id),
    }?;
    let samples = plugin.samples.iter();
    let recordings = samples.map(|(name, json)| {
        let recording = read_recording(name, json).map(|recording| Recording {
            pictures: plugin.pictures.clone(),
            ..recording
        });
        let recording = recording.map_err(|error| format!("{id}: {error}"))?;
        Ok((name.clone(), recording))
    });
    let recordings = recordings.collect::<Result<_, String>>()?;
    Ok(Opened { plugin, recordings })
}

fn read_recording(name: &str, json: &str) -> Result<Recording, String> {
    let sample = read_sample(name, json)?;
    let place = match sample.data.get("place") {
        Some(place) => serde_json::from_value(place.clone())
            .map_err(|error| format!("sample `{name}`, place: {error}"))?,
        None => Place {
            name: String::new(),
            latitude: 0.0,
            longitude: 0.0,
            time_zone: sample.time_zone.clone(),
        },
    };
    Ok(Recording {
        sample,
        place,
        pictures: Vec::new(),
    })
}

/// The recording that decides about the place and the time.
fn first<'a>(recorded: &'a Recordings, screens: &[Screen]) -> Option<&'a Recording> {
    let mut screens = screens.iter();
    screens.find_map(|screen| recorded.get(&screen.plugin))
}

/// Lets the last of three or more buttons open the last screen if it would do nothing by itself.
fn use_last_button(settings: &mut Settings, panel: &Panel) {
    let (Some(button), Some(screen)) = (panel.buttons.last(), settings.screens.last()) else {
        return;
    };
    let press = Press::Short(panel.buttons.len() - 1);
    if panel.buttons.len() > 2
        && !settings.buttons.contains_key(button)
        && meaning(press, settings, panel) == Meaning::Nothing
    {
        let role = Role::Screen(screen.id.clone());
        settings.buttons.insert(button.clone(), role);
    }
}

/// Follows the files and the page, and tells the main loop.
struct Dev {
    files: Files,
    folders: Vec<PathBuf>,
    watch: Watch,
    switches: Switches,
    /// What the clock was last set to, and for which sample.
    set_to: (Option<String>, Option<Timestamp>),
    page: Page,
    shared: Shared,
    sender: Sender<Message>,
}

/// What the threads of the main loop read.
#[derive(Clone, Default)]
struct Shared {
    /// Absent with live data.
    recorded: Arc<Mutex<Option<Recordings>>>,
    /// How far the clock is moved from the real time.
    moved: Arc<Mutex<SignedDuration>>,
    /// Always locked after the page's status.
    mistakes: Arc<Mutex<Mistakes>>,
}

/// What is wrong now.
#[derive(Default)]
struct Mistakes {
    /// Files that cannot be read, and settings that do not fit.
    files: Vec<String>,
    /// Data that have not arrived.
    data: Vec<String>,
    /// The last job.
    job: Option<String>,
}

impl Mistakes {
    fn text(&self) -> Option<String> {
        let all = self.files.iter().chain(&self.data).chain(&self.job);
        let all: Vec<_> = all.map(String::as_str).collect();
        (!all.is_empty()).then(|| all.join("\n"))
    }
}

impl Dev {
    /// `address` is that of the page. Home shows it.
    fn start(files: Files, address: String) -> Dev {
        let switches = files.switches();
        let (sender, messages) = channel();
        let folders = files.folders();
        let mut dev = Dev {
            watch: Watch::new(folders.clone()),
            folders,
            files,
            set_to: (None, None),
            page: blank(&switches),
            switches,
            shared: Shared::default(),
            sender: sender.clone(),
        };
        dev.note(dev.files.misfits());
        let (setup, states) = dev.prepare();
        let plugins = dev.files.copies(dev.switches.sample.as_deref());
        let (shared, page) = (dev.shared.clone(), dev.page.clone());
        thread::spawn(move || {
            let start = Instant::now();
            let moved = shared.moved.clone();
            let outside = Outside {
                program: own_program(),
                display: Box::new(VirtualPanel {
                    live: page.live.clone(),
                }),
                supply: supply(shared.recorded.clone()),
                clock: Box::new(move || Now {
                    steady: start.elapsed(),
                    wall: Timestamp::now().checked_add(*lock(&moved)).ok(),
                }),
                report: Box::new(move |report| show(report, &page, &shared)),
                auth: Arc::new(Mutex::new(Auth::new(Vec::new()))),
                name: "inkberry".to_owned(),
                address: Box::new(move || Some(address.clone())),
                tells: false,
                told: None,
                data: None,
                colors: colors(),
                check: true,
            };
            let states = states.unwrap_or_default();
            crate::run::run(setup, plugins, states, outside, sender, messages);
        });
        dev
    }

    fn follow(mut self, inputs: Receiver<Input>) {
        let mut look = Instant::now() + LOOK;
        loop {
            match inputs.recv_timeout(look.saturating_duration_since(Instant::now())) {
                Ok(Input::Panel(input)) => self.send(Message::Event(input.into())),
                Ok(Input::Switches { switches }) => {
                    self.switches = switches;
                    self.renew();
                }
                Ok(Input::Entry { screen, entry }) => self.send(Message::Entry {
                    screen,
                    entry,
                    drawn: None,
                    answer: Box::new(|_| {}), // `show` hears of it too
                }),
                Err(RecvTimeoutError::Timeout) => {
                    if self.watch.changed() {
                        self.read_files();
                        self.renew();
                    }
                    look = Instant::now() + LOOK;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn send(&self, message: Message) {
        let sent = self.sender.send(message);
        sent.expect("the main loop runs as long as the program");
    }

    fn read_files(&mut self) {
        let old = self.files.switches();
        let mut errors = self.files.read();
        let folders = self.files.folders();
        if folders != self.folders {
            self.watch = Watch::new(folders.clone());
            self.folders = folders;
            errors = self.files.read(); // they may have changed before they were watched
        }
        let new = self.files.switches();
        if new.lang != old.lang {
            self.switches.lang = new.lang;
        }
        if new.theme != old.theme {
            self.switches.theme = new.theme;
        }
        errors.extend(self.files.misfits());
        self.note(errors);
    }

    /// Shows what is wrong with the files.
    fn note(&self, errors: Vec<String>) {
        let status = &mut lock(&self.page.status);
        let mistakes = &mut lock(&self.shared.mistakes);
        errors.iter().for_each(|error| log(status, error.clone()));
        mistakes.files = errors;
        mistakes.job = None; // it is tried again
        status.error = mistakes.text();
    }

    fn renew(&mut self) {
        let (setup, states) = self.prepare();
        self.send(Message::Setup {
            setup: Box::new(setup),
            plugins: self.files.copies(self.switches.sample.as_deref()),
            states,
            answer: None,
        });
    }

    /// Sets the page, the clock and the recorded data for the files and switches as they are now.
    /// Gives the setup, and the states if the recorded data are others than before.
    fn prepare(&mut self) -> (Setup, Option<BTreeMap<String, Map>>) {
        let sample = self.switches.sample.clone();
        let recorded = sample.as_deref().map(|name| self.files.recordings(name));
        let setup = self.files.setup(&self.switches, recorded.as_ref());
        let screens = &setup.settings.screens;

        let recording = recorded.as_ref().and_then(|all| first(all, screens));
        let chosen = self.switches.time;
        let chosen = chosen.and_then(|time| setup.zone().to_timestamp(time).ok());
        let time = chosen.or(recording.map(|recording| recording.sample.now));
        if self.set_to != (sample.clone(), time) {
            self.set_to = (sample, time);
            let moved = time.map(|time| time.duration_since(Timestamp::now()));
            *lock(&self.shared.moved) = moved.unwrap_or_default();
        }

        let is_new = recorded != *lock(&self.shared.recorded);
        let states: Option<BTreeMap<_, _>> = is_new.then(|| {
            let recorded = recorded.iter().flatten();
            let states = recorded.flat_map(|(plugin, recording)| {
                let screens = screens
                    .iter()
                    .filter(move |screen| screen.plugin == *plugin);
                screens.map(|screen| (screen.id.clone(), recording.sample.state.clone()))
            });
            states.collect()
        });
        *lock(&self.shared.recorded) = recorded;
        if let Some(states) = &states {
            lock(&self.page.status).states.clone_from(states);
        }
        self.publish(&setup);
        (setup, states)
    }

    fn publish(&self, setup: &Setup) {
        let screens = setup.settings.screens.iter().filter_map(|screen| {
            let opened = self.files.plugins.get(&screen.plugin)?;
            let label = screen_title(setup, screen, &opened.plugin);
            Some((screen.id.clone(), label))
        });
        let looks = setup.settings.screens.iter().filter_map(|screen| {
            let opened = self.files.plugins.get(&screen.plugin)?;
            Some((screen.id.clone(), opened.plugin.looks()))
        });
        let inputs = setup.settings.screens.iter().filter_map(|screen| {
            let plugin = &self.files.plugins.get(&screen.plugin)?.plugin;
            let input = plugin.manifest.inputs.first()?;
            let field = Field {
                kind: match input.kind {
                    InputKind::Text => "text",
                    InputKind::List => "list",
                },
                key: input.key.clone(),
                label: title(plugin, &input.label, setup.settings.language()),
            };
            Some((screen.id.clone(), field))
        });
        let plugins = self.files.plugins.values();
        let samples: BTreeSet<_> = plugins
            .flat_map(|opened| opened.recordings.keys())
            .collect();
        let status = &mut lock(&self.page.status);
        status.switches = self.switches.clone();
        status.samples = samples.into_iter().cloned().collect();
        status.looks = looks.collect();
        status.inputs = inputs.collect();
        lock(&self.page.live).renew(setup.panel.clone(), screens.collect());
    }
}

/// Those of the panel that the page imitates.
fn colors() -> Vec<[u8; 3]> {
    let mut panels = known().iter();
    let panel = panels.find(|panel| panel.palette == Palette::Spectra6);
    panel.map_or_else(Vec::new, |panel| panel.colors().to_vec())
}

/// The page before the first picture.
fn blank(switches: &Switches) -> Page {
    let status = Status {
        error: None,
        samples: Vec::new(),
        looks: BTreeMap::new(),
        inputs: BTreeMap::new(),
        switches: switches.clone(),
        data: Value::Null,
        state: Value::Null,
        states: BTreeMap::new(),
        log: Vec::new(),
    };
    Page {
        status: Arc::new(Mutex::new(status)),
        live: Arc::new(Mutex::new(Live::new(switches.panel(), Vec::new()))),
    }
}

fn show(report: Report, page: &Page, shared: &Shared) {
    let status = &mut lock(&page.status);
    let mistakes = &mut lock(&shared.mistakes);
    live::note(&page.live, &report);
    match report {
        Report::Drawn {
            page,
            request,
            reply,
            ..
        } => {
            status.data = Value::Object(request.data.clone());
            status.state = Value::Object(reply.state.clone());
            if page.screen().is_some() {
                // Home and notices say nothing about the last screen.
                mistakes.job = None;
            }
            log(status, format!("{}: drawn", page.name()));
        }
        Report::Empty(text) => {
            mistakes.job = None;
            log(status, text);
        }
        Report::Problem(text) => log(status, text),
        Report::Failed { page, error } => {
            let text = format!("{}: {error}", page.name());
            mistakes.job = Some(text.clone());
            log(status, text);
        }
        Report::State { screen, state } => {
            status.states.insert(screen.to_owned(), state.clone());
        }
        Report::Entered {
            result: Err(refusal),
            ..
        } => log(status, format!("the entry was refused: {refusal:?}")),
        Report::Missing(feeds) => mistakes.data = feeds.values().cloned().collect(),
        Report::Button { .. }
        | Report::Showing { .. }
        | Report::Shown { .. }
        | Report::Light(_)
        | Report::Blink(_)
        | Report::Trouble { .. }
        | Report::Calendars { .. }
        | Report::List { .. }
        | Report::Busy(_)
        | Report::Entered { .. }
        | Report::Photos(_)
        | Report::Due(_)
        | Report::Rest(_)
        | Report::Told(_) => {}
    }
    status.error = mistakes.text();
}

fn log(status: &mut Status, line: String) {
    status.log.push(line);
    let first = status.log.len().saturating_sub(LOG_LINES);
    status.log.drain(..first);
}

/// Recorded data if there are any, otherwise live ones.
fn supply(recorded: Arc<Mutex<Option<Recordings>>>) -> Supply {
    let fetch = Arc::new(fetch::Live::new(Reach::Home, TIME_LIMIT));
    let live = crate::run::live(fetch, workshop());
    Arc::new(move |feed, setup, now| {
        let found = lock(&recorded).as_ref().map(|recorded| Delivery {
            pictures: pictures(recorded, feed, setup),
            ..Delivery::of(feed, find(recorded, feed, setup))
        });
        found.unwrap_or_else(|| live(feed, setup, now))
    })
}

/// For the scripts of plugins at their author's.
pub(crate) fn workshop() -> Workshop {
    Workshop {
        program: own_program(),
        folder: env::temp_dir(),
        pixels: MOST_PIXELS,
    }
}

/// The keys for a plugin at its author's. They come from the environment, so that they are in no file
/// that others get: `INKBERRY_SECRET_API_KEY` for the setting `api-key`.
pub(crate) fn secrets(manifest: &Manifest) -> BTreeMap<String, Secret> {
    let secrets = manifest.secrets().filter_map(|setting| {
        let typed = env::var(secret_name(&setting.key)).ok()?;
        Some((setting.key.clone(), Secret::new(&typed).ok()?))
    });
    secrets.collect()
}

pub(crate) fn secret_name(key: &str) -> String {
    let key = key.to_uppercase().replace('-', "_");
    format!("INKBERRY_SECRET_{key}")
}

/// Those that the recorded data of a source name.
fn pictures(recorded: &Recordings, feed: &Feed, setup: &Setup) -> Vec<Kept> {
    let Feed::Source { screen, name } = feed else {
        return Vec::new();
    };
    let mut screens = setup.settings.screens.iter();
    let recording = screens
        .find(|its| its.id == *screen)
        .and_then(|screen| recorded.get(&screen.plugin));
    let Some(recording) = recording else {
        return Vec::new();
    };
    let names = recording.sample.data.get(name).map(pictures::names);
    let kept = names.into_iter().flatten().filter_map(|name| {
        let mut files = recording.pictures.iter();
        let (_, file) = files.find(|(its, _)| *its == name[PICTURE.len()..])?;
        Kept::of(name, file, &env::temp_dir()).ok()
    });
    kept.collect()
}

fn recorded_for(recorded: &Recordings, screen: &Screen, name: &str) -> Option<Value> {
    let recording = recorded.get(&screen.plugin)?;
    recording.sample.data.get(name).cloned()
}

/// Shared data: those of the first screen that has them.
fn of_any(recorded: &Recordings, settings: &Settings, name: &str) -> Option<Value> {
    let mut screens = settings.screens.iter();
    screens.find_map(|screen| recorded_for(recorded, screen, name))
}

/// Calendars with the names of recorded ones. Without them nobody would ask for the data. Their
/// source is never asked.
fn same_names(recorded: &Value) -> Vec<Calendar> {
    let names = recorded["names"].as_array().into_iter().flatten();
    let calendar = |name: &Value| Calendar {
        name: name.as_str().unwrap_or_default().to_owned(),
        source: Source::File("recorded.ics".to_owned()),
    };
    names.map(calendar).collect()
}

fn find(recorded: &Recordings, feed: &Feed, setup: &Setup) -> Result<Value, Cause> {
    let found = match feed {
        Feed::Weather(_) => of_any(recorded, &setup.settings, "weather"),
        Feed::Air(_) => of_any(recorded, &setup.settings, "air"),
        Feed::Calendars => of_any(recorded, &setup.settings, "calendars"),
        Feed::Source { screen: id, name } => {
            let mut screens = setup.settings.screens.iter();
            let screen = screens.find(|screen| screen.id == *id);
            screen.and_then(|screen| recorded_for(recorded, screen, name))
        }
    };
    found.ok_or_else(|| Cause::new(Kind::NoAnswer, "not in the chosen sample"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_data_of_a_single_plugin_have_a_place() {
        let files = Files::open("weather").unwrap();
        let mut switches = files.switches();
        assert_eq!(switches.sample.as_deref(), Some("berlin"));
        switches.sample = None;
        let settings = files.setup(&switches, None).settings;
        let place = settings.place.unwrap();
        assert_eq!((place.latitude, place.longitude), (52.52, 13.41));
        assert_eq!((settings.screens.len(), settings.by_hand_minutes), (1, 0));
    }

    #[test]
    fn a_turned_panel_is_not_turned_on_the_page() {
        let mut files = Files::open("weather").unwrap();
        files.settings.rotation = Turn::Right;
        let setup = files.setup(&files.switches(), None);
        assert_eq!(setup.settings.rotation, Turn::None);
    }
}
