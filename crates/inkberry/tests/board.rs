//! The program on a board with a panel, a light and buttons that are not there, but with real jobs.

#[path = "common/panel.rs"]
mod panel;

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use inkberry::board::{Board, Clock, End, clock_is_set, pin_in_use, recognise, run};
use inkberry::display::Wall;
use inkberry::fetch::{Fetch, FetchError, FetchRequest, Live, Reach};
use inkberry::new::create;
use inkberry::run::Message;
use inkberry_core::app::Event;
use inkberry_core::panel::{Description, known};
use jiff::{SignedDuration, Timestamp};
use panel::{Refresh, Seen, commands, is_closed, wires};

const LIST: &str = include_str!("../starter/list.toml");
const YOURS: &str = "\n[buttons]\nD = { screen = \"three\" }\n";
const FORECAST: &str = include_str!("data/open-meteo.json");
const AIR: &str = include_str!("data/open-meteo-air.json");
const LIMIT: Duration = Duration::from_secs(20);
/// Two pixels of red.
const RED: u8 = 0x33;
const WHITE: u8 = 0x11;

struct Recorded;

impl Fetch for Recorded {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        let is_air = request.url.contains("air-quality");
        Ok(if is_air { AIR } else { FORECAST }.as_bytes().to_vec())
    }
}

/// A new folder with these settings and the plugin `card`.
fn folder(test: &str, settings: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("board-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    create(&folder.join("plugins/card")).unwrap();
    fs::write(folder.join("settings.toml"), settings).unwrap();
    folder
}

/// Adds a plugin whose page is `template`.
fn add_plugin(folder: &Path, id: &str, more: &str, template: &str) {
    let folder = folder.join("plugins").join(id);
    fs::create_dir_all(&folder).unwrap();
    let first = format!("id = \"{id}\"\napi = 0\nname = \"{id}\"\nupdate = \"1h\"\n");
    fs::write(folder.join("plugin.toml"), first + more).unwrap();
    fs::write(folder.join("template.html"), template).unwrap();
}

/// Settings with one screen, which has the name of its plugin.
fn only(plugin: &str) -> String {
    format!("[[screens]]\nid = \"{plugin}\"\nplugin = \"{plugin}\"\n")
}

fn inky() -> Description {
    known()[0].clone()
}

struct World {
    sender: Sender<Message>,
    seen: Receiver<Seen>,
    thread: JoinHandle<Result<End, String>>,
}

impl World {
    fn new(folder: &Path, refresh: Refresh) -> World {
        World::with(folder, refresh, Arc::new(Recorded), |_| {})
    }

    /// `on_log` gets every line of the log on the thread that writes it.
    fn with(folder: &Path, refresh: Refresh, fetch: Arc<dyn Fetch>, on_log: fn(&str)) -> World {
        let (see, seen) = channel();
        let [light, log] = [see.clone(), see.clone()];
        let start = Instant::now();
        // Five minutes after the first hour of the recorded forecast.
        let first: Timestamp = "2026-12-29T19:05:00Z".parse().unwrap();
        let board = Board {
            description: inky(),
            display: Ok(Box::new(Wall {
                description: inky(),
                wires: wires(refresh, see),
            })),
            light: Some(Box::new(move |on| drop(light.send(Seen::Light(on))))),
            fetch,
            clock: Clock::with("no such folder".into(), move || {
                first + SignedDuration::try_from(start.elapsed()).unwrap()
            }),
            program: PathBuf::from(env!("CARGO_BIN_EXE_inkberry")),
            listener: TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string()),
            name: "inkberry".to_owned(),
            address: Box::new(|| None),
            boot: None,
            alone: None,
            system: None,
            log: Box::new(move |line| {
                let (time, text) = line.split_once(' ').unwrap();
                let (_, digits) = time.split_once('.').unwrap();
                assert!(time.parse::<f64>().is_ok() && digits.len() == 3, "{line}");
                let _ = log.send(Seen::Log(text.to_owned()));
                on_log(text);
            }),
        };
        let (sender, messages) = channel();
        let (own, folder) = (sender.clone(), folder.to_owned());
        World {
            sender,
            seen,
            thread: thread::spawn(move || run(&folder, board, own, messages)),
        }
    }

    /// Everything up to the first thing like this.
    fn until(&self, is_last: impl Fn(&Seen) -> bool) -> Vec<Seen> {
        let mut all = Vec::new();
        loop {
            let seen = self.seen.recv_timeout(LIMIT);
            all.push(seen.unwrap_or_else(|_| panic!("nothing more after {:?}", log(&all))));
            if is_last(&all[all.len() - 1]) {
                return all;
            }
        }
    }

    fn until_shown(&self) -> Vec<Seen> {
        self.until(|seen| matches!(seen, Seen::Log(line) if line.starts_with("shown in ")))
    }

    fn until_refresh(&self) -> Vec<Seen> {
        self.until(|seen| matches!(seen, Seen::Sent(0x12, _)))
    }

    fn until_dark(&self) -> Vec<Seen> {
        self.until(|seen| *seen == Seen::Light(false))
    }

    fn press(&self, place: usize) {
        for down in [true, false] {
            let button = Event::Button { place, down };
            self.sender.send(Message::Event(button)).unwrap();
        }
    }

    /// The result of `run`, a panic too, and what nobody has asked for.
    fn stop(self) -> (thread::Result<Result<End, String>>, Vec<Seen>) {
        let _ = self.sender.send(Message::Stop); // it may have ended by itself
        let result = self.thread.join();
        (result, self.seen.try_iter().collect())
    }
}

/// The lines of the log.
fn log(seen: &[Seen]) -> Vec<&str> {
    let lines = seen.iter().filter_map(|seen| match seen {
        Seen::Log(line) => Some(line.as_str()),
        _ => None,
    });
    lines.collect()
}

/// Where this is among them. There must be one.
fn place(seen: &[Seen], what: &Seen) -> usize {
    let place = seen.iter().position(|seen| seen == what);
    place.unwrap_or_else(|| panic!("no {what:?}"))
}

/// The data of the last command like this.
fn data(seen: &[Seen], command: u8) -> &[u8] {
    let data = seen.iter().rev().find_map(|seen| match seen {
        Seen::Sent(sent, data) if *sent == command => Some(data),
        _ => None,
    });
    data.expect("the command was sent")
}

/// The bytes of the last picture.
fn picture(seen: &[Seen]) -> &[u8] {
    let picture = data(seen, 0x10);
    assert_eq!(picture.len(), 192_000);
    picture
}

#[test]
fn an_unknown_panel_is_left_alone() {
    let eeprom = |number| {
        let mut bytes = [0; 29];
        bytes[..8].copy_from_slice(&[0x20, 0x03, 0xe0, 0x01, 0x06, 0x0c, number, 0x15]);
        bytes
    };
    for number in [22, 26] {
        let id = recognise(&eeprom(number)).unwrap().id;
        assert_eq!(id, "inky-impression-7.3-e673");
    }
    let error = recognise(&eeprom(13)).unwrap_err().text;
    assert!(error.contains("13"), "{error}");
    recognise(&[0xff; 29]).unwrap_err();
}

#[test]
fn a_pin_in_use_has_a_way_out() {
    let config = "dtoverlay=spi0-0cs";
    let kernel = pin_in_use(8, "spi0 CS0");
    assert!(kernel.starts_with("pin 8 is in use by `spi0 CS0`"));
    assert!(kernel.contains(config), "{kernel}");
    for program in ["inky", "inkberry"] {
        let error = pin_in_use(8, program);
        assert!(error.contains(program), "{error}");
        assert!(!error.contains(config) && error.contains("stop"), "{error}");
    }
}

#[test]
fn presses_reach_the_wires() {
    let folder = folder("presses", &(LIST.to_owned() + YOURS));
    let world = World::new(&folder, Refresh::Short);
    let first = world.until_shown();
    assert_eq!(data(&first, 0x30), [0x08]);
    let lines = log(&first);
    let [drawn, shown] = lines[..] else {
        panic!("{lines:?}")
    };
    assert!(drawn.starts_with("weather: picture in 0."), "{drawn}");
    assert!(shown.ends_with(" s, normal"), "{shown}");

    world.press(3);
    let mut seen = world.until_shown();
    seen.extend(world.until_dark());
    assert_eq!(data(&seen, 0x30), [0x07]);
    assert_ne!(picture(&seen), picture(&first));
    let lit = place(&seen, &Seen::Light(true));
    let begun = seen.iter().position(|seen| matches!(seen, Seen::Sent(..)));
    assert!(lit < begun.unwrap());
    assert!(is_closed(&seen));

    let (result, rest) = world.stop();
    result.unwrap().unwrap();
    assert!(commands(&rest).is_empty());
    seen.extend(rest);
    let lines = log(&seen);
    for expected in ["button D down", "light on", "button D up", "light off"] {
        assert!(lines.contains(&expected), "{expected}: {lines:?}");
    }
    assert!(lines.iter().any(|line| line.starts_with("three: picture")));
    assert!(lines.iter().any(|line| line.ends_with(" s, fast")));
}

#[cfg(feature = "scripts")]
#[test]
fn states_survive_a_restart() {
    let folder = folder("restart", &only("counter"));
    let manifest = r#"
script = "main.js"
[[action]]
id = "count"
label = "Count"
repeat = false
"#;
    add_plugin(&folder, "counter", manifest, "<h1>{{ result.n }}</h1>");
    let script = r#"
export function run(event, { state }) {
    const n = (state.n ?? 0) + (event.type === "action" ? 1 : 0);
    return { state: { n }, view: { n } };
}"#;
    fs::write(folder.join("plugins/counter/main.js"), script).unwrap();

    let world = World::new(&folder, Refresh::Short);
    let mut pictures = vec![picture(&world.until_shown()).to_vec()];
    for _ in 0..2 {
        world.press(1);
        let seen = world.until_shown();
        world.until_dark();
        pictures.push(picture(&seen).to_vec());
    }
    world.stop().0.unwrap().unwrap();
    assert!(pictures[0] != pictures[1] && pictures[1] != pictures[2]);

    let world = World::new(&folder, Refresh::Short);
    assert!(picture(&world.until_shown()) == pictures[2]);
    world.stop().0.unwrap().unwrap();
}

#[test]
fn a_damaged_folder_still_starts() {
    let folder = folder("damaged", "lang = ");
    let copy = LIST.to_owned() + "[[screens]]\nid = \"empty\"\nplugin = \"nobody\"\n";
    fs::write(folder.join("settings.toml.old"), copy).unwrap();
    fs::write(folder.join("states.json"), "{").unwrap();
    add_plugin(&folder, "weather", "", "not the real one");

    let world = World::new(&folder, Refresh::Short);
    let seen = world.until_shown();
    world.stop().0.unwrap().unwrap();
    let lines = log(&seen);
    let [settings, states, plugin, screen, drawn, _] = lines[..] else {
        panic!("{lines:?}")
    };
    assert!(settings.contains("settings.toml, line 1: "), "{settings}");
    assert!(states.contains("states.json, line 1: "), "{states}");
    assert!(plugin.contains("built-in plugin"), "{plugin}");
    assert_eq!(screen, "screen `empty`: its plugin was not found");
    assert!(drawn.starts_with("weather: picture in "), "{drawn}");
}

#[test]
fn a_line_of_the_log_is_one_line() {
    let settings = "[[screens]]\nid = \"a\\n0.000 b\\u001b[2J\"\nplugin = \"none\"\n";
    let folder = folder("lines", settings);
    let world = World::new(&folder, Refresh::Short);
    let seen = world.until(|seen| matches!(seen, Seen::Log(_)));
    world.stop().0.unwrap().unwrap();
    assert_eq!(
        log(&seen),
        ["screen `a 0.000 b [2J`: its plugin was not found"]
    );
}

#[test]
fn a_turned_panel() {
    let settings = "rotation = 90\n".to_owned() + &only("upright");
    let folder = folder("turned", &settings);
    let page = r##"<div style="width: 480px; height: 800px; background: {{ "#f00" if panel.width == 480 else "#00f" }}"></div>"##;
    add_plugin(&folder, "upright", "", page);
    let world = World::new(&folder, Refresh::Short);
    let seen = world.until_shown();
    world.stop().0.unwrap().unwrap();
    // The line at the bottom of the page is on the right of the panel.
    let row = &picture(&seen)[..400];
    assert!(row[..380].iter().all(|&byte| byte == RED), "{row:x?}");
    assert_eq!(row[399], WHITE);
}

#[test]
fn a_copied_plugin_has_its_own_layouts() {
    let theme = "theme = \"board\"\n";
    let screen = only("copied");
    for (settings, field) in [
        (screen.clone(), WHITE),
        (theme.to_owned() + &screen, RED),
        (screen.clone() + theme, RED),
    ] {
        let folder = folder("layouts", &settings);
        let page = "<div style=\"width: 800px; height: 480px; background: #f00\"></div>";
        let looks = "looks = [\"calendar\", \"board\"]\n";
        add_plugin(&folder, "copied", looks, "<p></p>");
        let layouts = folder.join("plugins/copied/themes");
        fs::create_dir(&layouts).unwrap();
        fs::write(layouts.join("board.html"), page).unwrap();
        let world = World::new(&folder, Refresh::Short);
        let seen = world.until_shown();
        world.stop().0.unwrap().unwrap();
        let row = &picture(&seen)[..400];
        assert!(row.iter().all(|&byte| byte == field), "{settings}");
    }
}

#[test]
fn the_log_tells_no_secret() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let settings = only("rates") + "settings = { key = \"secret\" }\n";
    let folder = folder("secret", &settings);
    let source = format!(
        r#"
settings = [{{ key = "key", type = "text", default = "" }}]
[[sources]]
name = "rates"
url = "http://127.0.0.1:{port}/latest?key={{{{key}}}}"
format = "json"
every = "1h"
"#
    );
    add_plugin(&folder, "rates", &source, "{{ data.rates }}");
    let live = Live::new(Reach::ThisComputerToo, LIMIT);
    let world = World::with(&folder, Refresh::Short, Arc::new(live), |_| {});
    let is_failed = |seen: &Seen| matches!(seen, Seen::Log(line) if line.contains("rates"));
    let mut seen = world.until(is_failed);
    seen.extend(world.stop().1);
    let lines = log(&seen);
    let about = lines.iter().find(|line| line.contains("rates")).unwrap();
    assert!(about.contains("127.0.0.1"), "{about}");
    assert!(!lines.concat().contains("secret"), "{lines:?}");
}

#[test]
fn a_template_tells_no_secret() {
    for (id, template) in [
        ("time", "{{ settings.key|time }}"),
        ("date", "{{ now|date(settings.key) }}"),
        ("text", "{{ t(settings.key) }}"),
        ("include", "{% include settings.key %}"),
    ] {
        let settings = only(id) + "settings = { key = \"secret\" }\n";
        let folder = folder(&format!("secret-{id}"), &settings);
        let setting = "settings = [{ key = \"key\", type = \"text\", default = \"\" }]\n";
        add_plugin(&folder, id, setting, template);
        let world = World::new(&folder, Refresh::Short);
        let seen = world.until(|seen| matches!(seen, Seen::Log(_)));
        world.stop().0.unwrap().unwrap();
        let lines = log(&seen);
        let named = ["template.html, line 1", "missing text"];
        assert!(
            named.iter().any(|part| lines[0].contains(part)),
            "{lines:?}"
        );
        assert!(!lines[0].contains("secret"), "{lines:?}");
    }
}

/// They can hold what a person has written. A script can write as much as it wants.
#[cfg(feature = "scripts")]
#[test]
fn the_log_has_no_words_of_a_plugin() {
    let script = "script = \"main.js\"\n";
    let setting = "settings = [{ key = \"key\", type = \"text\", default = \"\" }]\n";
    let (page, time) = ("<p>Page</p>", "\n{{ settings.key|time }}");
    for (id, more, template, thrown, place) in [
        ("error", script, page, "new Error(all)", ", main.js:3"),
        ("text", script, page, "all", ""),
        (
            "python",
            "script = \"main.py\"\n",
            page,
            "",
            ", main.py, line 2",
        ),
        ("template", setting, time, "", ", template.html, line 2"),
    ] {
        let settings = only(id) + "settings = { key = \"dentist\" }\n";
        let folder = folder(&format!("words-{id}"), &settings);
        add_plugin(&folder, id, more, template);
        let run = format!(
            "export function run() {{\nconst all = 'dentist '.repeat(7e5);\nthrow {thrown}; }}"
        );
        let own = folder.join("plugins").join(id);
        fs::write(own.join("main.js"), run).unwrap();
        let run = "def run(event, ctx):\n    raise ValueError('dentist ' * 700)";
        fs::write(own.join("main.py"), run).unwrap();
        let world = World::new(&folder, Refresh::Short);
        let is_failure = |line: &str| line.starts_with(&format!("{id}: a mistake"));
        let seen = world.until(|seen| matches!(seen, Seen::Log(line) if is_failure(line)));
        world.stop().0.unwrap().unwrap();
        let lines = log(&seen);
        let expected = format!("{id}: a mistake in the plugin{place}");
        assert_eq!(lines.last(), Some(&expected.as_str()));
        assert!(!lines.concat().contains("dentist"), "{lines:?}");
    }
}

#[test]
fn a_stuck_panel_is_switched_off() {
    let folder = folder("stuck", LIST);
    let world = World::new(&folder, Refresh::Stuck);
    let failed = |seen: &Seen| *seen == Seen::Log("three blinks".to_owned());
    let seen = world.until(failed);
    assert!(is_closed(&seen));
    let error = Seen::Log("panel: the panel was still busy after 40 s".to_owned());
    place(&seen, &error);

    // It is still there for the next press.
    world.press(3);
    let seen = world.until(|seen| *seen == Seen::Log("two blinks".to_owned()));
    assert!(log(&seen).contains(&"button D down"));
    world.stop().0.unwrap().unwrap();
}

#[test]
fn a_stop_lets_the_panel_finish() {
    let folder = folder("stop", &(LIST.to_owned() + YOURS));
    let world = World::new(&folder, Refresh::Long);
    world.until_shown();
    world.press(3);
    let mut seen = world.until_refresh();
    place(&seen, &Seen::Light(true));
    let (result, rest) = world.stop();
    result.unwrap().unwrap();
    seen.extend(rest);
    assert!(is_closed(&seen));
    assert_eq!(seen.last(), Some(&Seen::Light(false)));
    let dark = seen.iter().filter(|seen| **seen == Seen::Light(false));
    assert_eq!(dark.count(), 1);
}

#[test]
fn a_panic_lets_the_panel_finish() {
    let folder = folder("panic", LIST);
    let world = World::with(&folder, Refresh::Long, Arc::new(Recorded), |line| {
        assert!(line != "button A down", "a log that panics on purpose");
    });
    let mut seen = world.until_refresh();
    world.press(0);
    let (result, rest) = world.stop();
    result.unwrap_err();
    seen.extend(rest);
    assert!(is_closed(&seen));
    assert_eq!(seen.last(), Some(&Seen::Light(false)));
}

#[test]
fn a_restored_clock_is_not_set() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("board-timesync");
    let _ = fs::remove_dir_all(&folder);
    assert!(clock_is_set(&folder), "another service keeps the time");
    fs::create_dir(&folder).unwrap();
    assert!(!clock_is_set(&folder));

    let clock = Clock::new(folder.clone());
    assert_eq!(clock.now().wall, None);
    fs::write(folder.join("synchronized"), "").unwrap();
    assert!(clock_is_set(&folder));
    assert!(clock.now().wall.is_some());
    fs::remove_file(folder.join("synchronized")).unwrap();
    assert!(clock.now().wall.is_some(), "once set, it stays so");
}

#[test]
fn a_phones_time_counts_until_the_system_has_one() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("board-phone-time");
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir(&folder).unwrap();
    let clock = Clock::new(folder.clone());
    let time = |time: &str| -> Timestamp { time.parse().unwrap() };
    for wrong in [
        "1970-01-01T00:00:00Z",
        "2025-12-31T23:59:59Z",
        "2101-01-01T00:00:00Z",
        "2200-01-01T00:00:00Z",
    ] {
        assert!(!clock.from_phone(time(wrong)), "{wrong}");
    }
    assert_eq!(clock.now().wall, None);

    // Far from the real time, which must not show through.
    let phone = time("2050-06-01T12:00:00Z");
    assert!(clock.from_phone(phone));
    let first = clock.now();
    thread::sleep(Duration::from_millis(20));
    let second = clock.now();
    let passed = second.steady - first.steady;
    assert!(passed >= Duration::from_millis(20), "{passed:?}");
    let [first, second] = [first, second].map(|now| now.wall.unwrap());
    assert!(phone <= first && first < second);
    assert!(second.duration_since(phone) < SignedDuration::from_secs(10));

    fs::write(folder.join("synchronized"), "").unwrap();
    assert!(!clock.from_phone(phone));
    assert!(clock.now().wall.unwrap() < phone);
}
