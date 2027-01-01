//! All known panels on wires that fail, the choice of a panel, and the partial refresh of the test
//! card.

#[path = "common/panel.rs"]
#[allow(dead_code)] // other tests use the rest
mod panel;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use inkberry::board::{Bench, Board, Clock, choose, draw_partial, named, run, without_panel};
use inkberry::display::{Wall, Wires, carry_out};
use inkberry::fetch::{Fetch, FetchError, FetchRequest};
use inkberry::new::create;
use inkberry::problems::{Cause, Kind};
use inkberry::run::Message;
use inkberry_core::image::Frame;
use inkberry_core::panel::{Chips, Description, Family, Op, Plan, known};
use panel::{Refresh, Seen, commands, wires};

const POWER_ON: u8 = 0x04;
/// Switches the high voltage on, refreshes, and switches it off, on the few that use it.
const AUTO: u8 = 0x17;
/// The same on the other family, whose command before it names the parts.
const ACTIVATE: u8 = 0x20;
const SEQUENCE: u8 = 0x22;
/// The parts that need the high voltage.
const DANGEROUS: u8 = 0x44;
const REFRESH: u8 = 0x12;
const POWER_OFF: u8 = 0x02;

fn known_as(id: &str) -> Description {
    let mut known = known().iter();
    known.find(|panel| panel.id == id).unwrap().clone()
}

/// Every way of a picture onto every panel.
fn plans() -> Vec<(String, Family, Plan)> {
    let mut plans = Vec::new();
    for panel in known() {
        let frame = Frame {
            width: panel.width,
            height: panel.height,
            palette: panel.palette,
            pixels: vec![1; (panel.width * panel.height) as usize],
        };
        for (mode, plan) in [
            ("normal", panel.plan(&frame, false)),
            ("fast", panel.plan(&frame, true)),
            ("partial", panel.partial_plan(&frame, &frame)),
        ] {
            let name = format!("{} {mode}", panel.id);
            plans.extend(plan.ok().map(|plan| (name, panel.family, plan)));
        }
    }
    plans
}

/// What is wrong with the wires.
#[derive(Clone, Copy, Debug)]
enum Fault {
    /// Nothing: a refresh takes a second.
    None,
    /// The command at this place, counted from 0, is not sent.
    Send(usize),
    /// So many commands in, BUSY stays at busy.
    Stuck(usize),
    /// So many commands in, BUSY cannot be read.
    Unreadable(usize),
    /// BUSY always says ready.
    Silent,
}

#[derive(Default)]
struct World {
    now: Duration,
    busy_until: Duration,
    /// Every command that someone tried to send, and when.
    tried: Vec<(u8, Duration)>,
    failed: bool,
    /// The high voltage. A command to switch it on may have arrived although it failed; one to
    /// switch it off may not.
    high: bool,
    /// When a refresh of the kind that switches it off by itself does so, unless it is stuck.
    auto_off: Option<Duration>,
    is_stuck: bool,
    /// The last command 22.
    parts: Option<u8>,
}

impl World {
    fn is_high(&self) -> bool {
        let is_over = self.auto_off.is_some_and(|end| self.now >= end);
        self.high && (self.is_stuck || !is_over)
    }
}

fn faulty(fault: Fault, family: Family, world: &Arc<Mutex<World>>) -> Wires {
    let [reset, send, busy, sleep] = std::array::from_fn(|_| world.clone());
    Wires {
        reset: Box::new(move |_| {
            reset.lock().unwrap().high = false;
            Ok(())
        }),
        send: Box::new(move |_, command, data| {
            let mut world = send.lock().unwrap();
            let place = world.tried.len();
            let now = world.now;
            world.tried.push((command, now));
            if family == Family::Ssd && command == SEQUENCE {
                world.parts = Some(data[0]);
            }
            let is_auto = match family {
                Family::Uc => command == AUTO,
                Family::Ssd => {
                    command == ACTIVATE && world.parts.is_none_or(|parts| parts & DANGEROUS != 0)
                }
            };
            if is_auto {
                world.auto_off = Some(now + Duration::from_secs(1));
            }
            world.high |= is_auto || family == Family::Uc && command == POWER_ON;
            if matches!(fault, Fault::Send(broken) if broken == place) {
                world.failed = true;
                return Err("not sent".to_owned());
            }
            // A busy panel does not listen.
            world.high &= family != Family::Uc || command != POWER_OFF || world.is_stuck;
            if (is_auto || command == REFRESH) && !matches!(fault, Fault::Silent) {
                world.busy_until = now + Duration::from_secs(1);
            }
            Ok(())
        }),
        busy: Box::new(move || {
            let mut world = busy.lock().unwrap();
            let sent = world.tried.len();
            match fault {
                Fault::Stuck(after) if sent >= after => {
                    (world.failed, world.is_stuck) = (true, true);
                    Ok(true)
                }
                Fault::Unreadable(after) if sent >= after => {
                    world.failed = true;
                    Err("BUSY cannot be read".to_owned())
                }
                _ => Ok(world.now < world.busy_until),
            }
        }),
        sleep: Box::new(move |time| sleep.lock().unwrap().now += time),
    }
}

fn count(plan: &Plan) -> usize {
    let ops = [&plan.start, &plan.powered, &plan.closing];
    let sends = |op: &&Op| matches!(op, Op::Send { .. });
    ops.into_iter().flatten().filter(sends).count()
}

#[test]
fn the_high_voltage_goes_off_whatever_fails() {
    let plans = plans();
    assert_eq!(plans.len(), 2 * known().len() + 1); // one panel has a partial refresh
    for (name, family, plan) in plans {
        let faults = (0..=count(&plan)).flat_map(|n| {
            let faults = [Fault::Send(n), Fault::Stuck(n), Fault::Unreadable(n)];
            faults.into_iter()
        });
        for fault in faults.chain([Fault::None, Fault::Silent]) {
            let world = Arc::default();
            let result = carry_out(&plan, &mut faulty(fault, family, &world));
            let world = world.lock().unwrap();
            let about = format!("{name}, {fault:?}: {:02x?}", world.tried);
            assert_eq!(
                result.is_err(),
                world.failed || matches!(fault, Fault::Silent),
                "{about}"
            );
            assert!(!world.is_high(), "{about}");

            let is = |wanted: u8| move |&(command, _): &(u8, Duration)| command == wanted;
            if world.auto_off.is_some() {
                let refresh = if family == Family::Uc { AUTO } else { ACTIVATE };
                let is_after = |(_, at): &&(u8, Duration)| Some(*at) >= world.auto_off;
                assert!(
                    !world.tried.iter().filter(is_after).any(is(refresh)),
                    "{about}"
                );
                continue;
            }
            if family == Family::Ssd {
                continue; // 04 and 02 are others there
            }
            let Some(on) = world.tried.iter().position(is(POWER_ON)) else {
                assert!(!world.tried.iter().any(is(REFRESH)), "{about}");
                continue;
            };
            let after = &world.tried[on + 1..];
            let off = after.iter().position(is(POWER_OFF)).expect(&about);
            let rest = &after[off..];
            assert!(!rest.iter().any(is(POWER_ON)), "{about}");
            assert!(!rest.iter().any(is(REFRESH)), "{about}");
        }
    }
}

#[test]
fn a_pause_is_kept() {
    let send = |command| Op::Send {
        to: Chips::First,
        command,
        data: Vec::new(),
    };
    let pause = Duration::from_millis(20);
    let plan = Plan {
        start: vec![send(0x06), Op::Pause(pause), send(0x01)],
        powered: Vec::new(),
        closing: Vec::new(),
    };
    let world = Arc::default();
    carry_out(&plan, &mut faulty(Fault::None, Family::Uc, &world)).unwrap();
    let tried = &world.lock().unwrap().tried;
    assert_eq!(*tried, [(0x06, Duration::ZERO), (0x01, pause)]);
}

fn chosen(name: Option<&str>, eeprom: Result<[u8; 29], String>) -> Result<Description, Cause> {
    choose(name.map(|name| named(name).unwrap()), eeprom)
}

#[test]
fn a_panel_without_an_eeprom_is_named() {
    let none = || Err("the EEPROM of the panel, /dev/i2c-1: no answer".to_owned());
    for id in ["waveshare-7.3-e", "waveshare-7.5-v2"] {
        assert_eq!(chosen(Some(id), none()).unwrap().id, id);
        assert_eq!(chosen(Some(id), Ok([0xff; 29])).unwrap().id, id);
        let error = chosen(None, none()).unwrap_err();
        assert_eq!(error.kind, Kind::NotFound);
        let error = error.text;
        assert!(error.starts_with("the EEPROM of the panel, "), "{error}");
        assert!(
            error.contains("--panel") && error.contains("inkberry panel list"),
            "{error}"
        );
    }
    let empty = chosen(None, Ok([0xff; 29])).unwrap_err();
    assert_eq!(empty.kind, Kind::NotFound);
    assert_eq!(empty.text, "the EEPROM of the panel is empty");
    let error = named("waveshare").unwrap_err();
    assert!(error.contains("`waveshare`"), "{error}");
    assert!(error.contains("inkberry panel list"), "{error}");
}

#[test]
fn an_eeprom_beats_a_wrong_name() {
    let inky = "inky-impression-7.3-e673";
    let mut eeprom = [0; 29];
    eeprom[..8].copy_from_slice(&[0x20, 0x03, 0xe0, 0x01, 0x06, 0x0c, 22, 0x15]);
    for name in [None, Some(inky)] {
        assert_eq!(chosen(name, Ok(eeprom)).unwrap().id, inky);
    }
    let error = chosen(Some("waveshare-7.5-v2"), Ok(eeprom)).unwrap_err();
    assert_eq!(error.kind, Kind::OtherPanel);
    let error = error.text;
    assert!(error.starts_with("`waveshare-7.5-v2` is not"), "{error}");
    assert!(error.contains("Inky Impression"), "{error}");
    // Other pins on an Inky of an unknown kind are no better.
    eeprom[6] = 13;
    for name in [None, Some(inky), Some("waveshare-7.5-v2")] {
        let error = chosen(name, Ok(eeprom)).unwrap_err();
        assert_eq!(error.kind, Kind::OtherPanel);
        let error = error.text;
        assert!(error.contains("number 13 is not known yet"), "{error}");
        assert!(!error.contains("--panel"), "{error}");
    }
}

#[test]
fn without_a_panel_its_kind_is_known_all_the_same() {
    let [chosen, by_name, last] = ["waveshare-7.5-v2", "waveshare-7.3-e", "inky-what-red"];
    let expected = |chosen: Option<&str>, name: Option<&str>, last, has_phone| {
        let name = name.map(|name| named(name).unwrap());
        let panel = |is_tried| {
            let chosen = chosen.map(known_as);
            without_panel(chosen, name, last, has_phone, is_tried).map(|panel| panel.id)
        };
        // Then the version before comes back, which perhaps can open it.
        assert_eq!(panel(true), None);
        panel(false)
    };
    let all = expected(Some(chosen), Some(by_name), Some(last), true);
    assert_eq!(all.unwrap(), chosen);
    let named = expected(None, Some(by_name), Some(last), true);
    assert_eq!(named.unwrap(), by_name);
    assert_eq!(expected(None, None, Some(last), true).unwrap(), last);
    assert_eq!(expected(None, None, None, true), None);
    assert_eq!(expected(None, None, Some("no longer known"), true), None);
    let without_phone = expected(Some(chosen), Some(by_name), Some(last), false);
    assert_eq!(without_phone, None);
}

struct NoNetwork;

impl Fetch for NoNetwork {
    fn fetch(&self, _: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        Err("no network in this test".to_owned().into())
    }
}

fn board(id: &str, refresh: Refresh, see: Sender<Seen>) -> Board {
    let [light, log] = [see.clone(), see.clone()];
    Board {
        description: known_as(id),
        display: Ok(Box::new(Wall {
            description: known_as(id),
            wires: wires(refresh, see),
        })),
        light: Some(Box::new(move |on| drop(light.send(Seen::Light(on))))),
        fetch: Arc::new(NoNetwork),
        clock: Clock::with("no such folder".into(), || {
            "2026-12-29T19:05:00Z".parse().unwrap()
        }),
        program: PathBuf::from(env!("CARGO_BIN_EXE_inkberry")),
        listener: Err("no pages in this test".to_owned()),
        name: "inkberry".to_owned(),
        address: Box::new(|| None),
        boot: None,
        alone: None,
        system: None,
        log: Box::new(move |line| drop(log.send(Seen::Log(line.to_owned())))),
    }
}

/// Draws the card and changes it, on a panel like this.
fn draw(id: &str, refresh: Refresh, stopped: bool) -> (Result<String, String>, Vec<Seen>) {
    let (see, seen) = channel();
    let (sender, messages) = channel();
    if stopped {
        sender.send(Message::Stop).unwrap();
    }
    let light = see.clone();
    let bench = Bench {
        description: known_as(id),
        wires: wires(refresh, see),
        light: Some(Box::new(move |on| drop(light.send(Seen::Light(on))))),
        program: PathBuf::from(env!("CARGO_BIN_EXE_inkberry")),
    };
    let report = draw_partial(bench, &messages);
    (report, seen.try_iter().collect())
}

#[test]
fn screens_reach_the_panels_without_buttons() {
    for (id, bytes) in [("waveshare-7.3-e", 192_000), ("waveshare-7.5-v2", 48_000)] {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("panels-{id}"));
        let _ = fs::remove_dir_all(&folder); // an error means that there was none
        create(&folder.join("plugins/card")).unwrap();
        let settings = "[[screens]]\nid = \"one\"\nplugin = \"card\"\n";
        fs::write(folder.join("settings.toml"), settings).unwrap();

        let (see, seen) = channel();
        let (sender, messages) = channel();
        let board = board(id, Refresh::Short, see);
        let own = sender.clone();
        let running = thread::spawn(move || run(&folder, board, own, messages));
        let mut all: Vec<Seen> = Vec::new();
        let is_shown = |seen: &Seen| matches!(seen, Seen::Log(line) if line.contains("shown in"));
        while !all.last().is_some_and(is_shown) {
            all.push(seen.recv_timeout(Duration::from_secs(20)).unwrap());
        }
        sender.send(Message::Stop).unwrap();
        running.join().unwrap().unwrap();
        let is_picture =
            |seen: &Seen| matches!(seen, Seen::Sent(0x10, data) if data.len() == bytes);
        assert!(all.iter().any(is_picture), "{id}");
        assert!(commands(&all).ends_with(&[POWER_OFF, 0x07]), "{id}");
    }
}

#[test]
fn a_card_is_changed_by_a_partial_refresh() {
    let (report, seen) = draw("waveshare-7.5-v2", Refresh::Short, false);
    let report = report.unwrap();
    let lines: Vec<_> = report.lines().collect();
    let [normal, partial] = lines[..] else {
        panic!("{report}")
    };
    assert!(normal.starts_with("picture ") && normal.ends_with(" s, normal"));
    assert!(partial.starts_with("picture ") && partial.ends_with(" s, partial"));

    let data = |wanted: u8| -> Vec<&Vec<u8>> {
        let sent = seen.iter().filter_map(|seen| match seen {
            Seen::Sent(command, data) if *command == wanted => Some(data),
            _ => None,
        });
        sent.collect()
    };
    let [shown, old] = data(0x10)[..] else {
        panic!("two refreshes")
    };
    assert_eq!(old, shown, "the panel is told what it shows");
    let new = data(0x13)[1];
    let changed = new.iter().zip(old).filter(|(new, old)| new != old).count();
    assert!((1..1000).contains(&changed), "{changed} bytes");
    assert!(commands(&seen).ends_with(&[REFRESH, 0x50, POWER_OFF, 0x07]));
    let ends = [seen.first(), seen.last()].map(Option::unwrap);
    assert_eq!(ends, [&Seen::Light(true), &Seen::Light(false)]);
}

#[test]
fn without_a_partial_refresh_nothing_is_sent() {
    for (id, stopped, expected) in [
        ("inky-impression-7.3-e673", false, "no partial refresh"),
        ("waveshare-7.3-e", false, "no partial refresh"),
        ("waveshare-7.5-v2", true, "stopped before the refresh"),
    ] {
        let (report, seen) = draw(id, Refresh::Short, stopped);
        let error = report.unwrap_err();
        assert!(error.contains(expected), "{error}");
        assert!(commands(&seen).is_empty());
        assert_eq!(seen.last(), Some(&Seen::Light(false)));
    }
}

#[test]
fn after_a_failure_nothing_is_changed() {
    let (report, seen) = draw("waveshare-7.5-v2", Refresh::Stuck, false);
    assert_eq!(report.unwrap_err(), "the panel was still busy after 40 s");
    let refreshes = commands(&seen).into_iter().filter(|c| *c == REFRESH);
    assert_eq!(refreshes.count(), 1);
    assert!(commands(&seen).ends_with(&[REFRESH, POWER_OFF, 0x07]));
}
