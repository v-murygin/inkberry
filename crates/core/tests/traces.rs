//! Every panel beside what its maker's driver does, which `tests/traces/record.py` has recorded.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use inkberry_core::image::Frame;
use inkberry_core::panel::{Chips, Description, Family, Op, Plan, known};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What a trace shows in full. The recorder has the same number.
const LONGEST: usize = 256;

/// Where a file departs from the driver of its maker: the trace, its lines, and what Inkberry does
/// instead. The files say why.
const DEPARTURES: &[(&str, &[&str], &[&str])] = &[
    // On only for the refresh.
    (
        "waveshare-7.3-e",
        &["e3 2f", "04", "ready high"],
        &["e3 2f"],
    ),
    (
        "waveshare-photopainter-7.3-e",
        &["e3 2f", "04", "ready high"],
        &["e3 2f"],
    ),
    // 10 is the picture here, not sleep.
    (
        "waveshare-5.79-g",
        &["10 03"],
        &["02 00", "ready high", "07 a5"],
    ),
    // The other level of BUSY.
    (
        "waveshare-5.65-f",
        &["ready low", "pause 500", "pause 500"],
        &["pause 1000"],
    ),
    ("waveshare-4.01-f", &["ready low"], &["pause 500"]),
    // White in the place of the old picture, but no more than there is room for.
    (
        "waveshare-4.2",
        &["10 <20000 bytes, crc32 c16d1f09>"],
        &["10 <15000 bytes, crc32 3c029422>"],
    ),
    // As wide and as high as the picture.
    ("waveshare-1.54", &["44 00 19"], &["44 00 18"]),
    ("waveshare-1.54", &["45 00 00 c8 00"], &["45 00 00 c7 00"]),
    // What the maker's driver in C and the datasheet say.
    ("waveshare-7.5-v2", &["01 07 07 28 17"], &["01 07 07 3f 3f"]),
    ("waveshare-3.0-g", &["12 01"], &["12 00"]),
    ("waveshare-3.97-fast", &["22 f7"], &["22 d7"]),
    ("waveshare-2.9-g-fast", &["e6 90"], &["e6 5a"]),
    ("waveshare-2.13-v4-fast", &["18", "80"], &["18 80"]),
];

struct Trace {
    pins: BTreeMap<String, u32>,
    hz: Option<u32>,
    steps: Vec<String>,
}

fn trace(name: &str) -> Option<Trace> {
    let file = Path::new(FOLDER).join(format!("tests/traces/{name}.txt"));
    let text = fs::read_to_string(file).ok()?;
    let mut lines = text.lines().filter(|line| !line.starts_with('#'));
    let pins: Vec<_> = lines.next().unwrap().split(' ').collect();
    let (pairs, _) = pins[1..].as_chunks::<2>();
    let pins = pairs
        .iter()
        .map(|[name, pin]| (name.to_string(), pin.parse().unwrap()));
    let pins = pins.collect();
    let hz = lines.next().unwrap().strip_prefix("spi ").unwrap();
    Some(Trace {
        pins,
        hz: hz.parse().ok(),
        steps: lines.map(str::to_owned).collect(),
    })
}

/// The picture that the recorder shows: random numbers, the same ones as there.
fn picture(panel: &Description) -> Frame {
    let colors = panel.palette.colors().len() as u64;
    let mut state = 1_u64;
    let mut next = || {
        state = (state * 1_103_515_245 + 12_345) % (1 << 31);
        ((state >> 16) % colors) as u8
    };
    Frame {
        width: panel.width,
        height: panel.height,
        palette: panel.palette,
        pixels: (0..panel.width * panel.height).map(|_| next()).collect(),
    }
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            sum >> 1 ^ (0xEDB8_8320 & (sum & 1).wrapping_neg())
        })
    })
}

/// As the recorder writes it.
fn line(op: &Op, family: Family) -> String {
    match op {
        Op::Reset { low, high } => format!("reset {} {}", low.as_millis(), high.as_millis()),
        Op::Pause(time) => format!("pause {}", time.as_millis()),
        Op::Ready { .. } | Op::Refreshed { .. } => match family {
            Family::Uc => "ready high".to_owned(),
            Family::Ssd => "ready low".to_owned(),
        },
        Op::Send { to, command, data } => {
            let to = match to {
                Chips::First => "",
                Chips::Second => "second ",
                Chips::Both => "both ",
            };
            let data = match data.len() {
                0..=LONGEST => data.iter().map(|byte| format!(" {byte:02x}")).collect(),
                length => format!(" <{length} bytes, crc32 {:08x}>", crc32(data)),
            };
            format!("{to}{command:02x}{data}")
        }
    }
}

fn is_pause(line: &str) -> Option<u64> {
    line.strip_prefix("pause ")?.parse().ok()
}

/// Without what makes no difference on the wires: the supply, which stays on here; the pauses before
/// it goes; pauses that the wait for BUSY after them already holds, because it listens for 300 ms;
/// and a second wait after another. Two pauses are one.
fn essence(lines: impl IntoIterator<Item = String>) -> Vec<String> {
    let supply = ["power on", "power off", "reset held"];
    let lines = lines.into_iter();
    let mut all: Vec<String> = Vec::new();
    for line in lines.filter(|line| !supply.contains(&line.as_str())) {
        // Some give a limit too.
        let line = match line.strip_prefix("ready high ") {
            Some(_) => "ready high".to_owned(),
            None => line,
        };
        let before = all.last().and_then(|line| is_pause(line));
        if line.starts_with("ready ") {
            all.pop_if(|_| before.is_some_and(|ms| ms <= 300));
            if all.last() == Some(&line) {
                continue;
            }
        }
        match (before, is_pause(&line)) {
            (Some(before), Some(ms)) => *all.last_mut().unwrap() = format!("pause {}", before + ms),
            _ => all.push(line),
        }
    }
    all.pop_if(|line| is_pause(line).is_some());
    // The first pause is for the supply, which `hw` gives as much.
    if all.first().is_some_and(|line| line == "pause 20") {
        all.remove(0);
    }
    all
}

/// The trace with what the file changes on purpose.
fn expected(name: &str, trace: Trace) -> Vec<String> {
    let mut steps = trace.steps;
    for (_, theirs, ours) in DEPARTURES.iter().filter(|(trace, ..)| *trace == name) {
        let place = steps.windows(theirs.len()).position(|its| its == *theirs);
        let place = place.unwrap_or_else(|| panic!("{name}: {theirs:?}"));
        let ours = ours.iter().map(|line| line.to_string());
        steps.splice(place..place + theirs.len(), ours);
    }
    essence(steps)
}

fn planned(plan: &Plan, family: Family) -> Vec<String> {
    let ops = [&plan.start, &plan.powered, &plan.closing];
    essence(ops.into_iter().flatten().map(|op| line(op, family)))
}

/// Whether they differ in nothing but waits. After 02 Inkberry always waits until the high voltage is
/// off, which some drivers do not.
fn assert_same(name: &str, ours: &[String], theirs: &[String]) {
    let mut theirs = theirs.iter().peekable();
    let mut before = "";
    for line in ours {
        // Before the end Inkberry waits once more, which is longer than this.
        if before.starts_with("ready ") && is_pause(line).is_none() {
            theirs.next_if(|line| is_pause(line).is_some_and(|ms| ms <= 300));
        }
        if theirs.peek() == Some(&line) {
            theirs.next();
        } else {
            // The drivers of some small Inkys do not wait after 20.
            let starts = ["02", "02 00", "both 02", "both 02 00", "20"];
            let is_off = starts.contains(&before);
            assert!(
                line.starts_with("ready ") && (is_off || before.starts_with("ready ")),
                "{name}: {line} after {before}, but the driver has {:?}",
                theirs.peek()
            );
            // A pause of the driver in the place of the wait.
            theirs.next_if(|line| is_pause(line).is_some_and(|ms| ms <= 300));
        }
        before = line;
    }
    assert_eq!(theirs.next(), None, "{name}");
}

#[test]
fn every_panel_follows_its_driver() {
    for panel in known() {
        let modes = [
            ("", true, false),
            ("-fast", panel.refresh.fast.is_some(), true),
        ];
        for (mode, has_it, fast) in modes {
            if !has_it {
                continue;
            }
            let name = format!("{}{mode}", panel.id);
            let trace = trace(&name).unwrap_or_else(|| panic!("no trace of {name}"));
            let plan = panel.plan(&picture(panel), fast).unwrap();
            let expected = expected(&name, trace);
            assert_same(&name, &planned(&plan, panel.family), &expected);
        }
    }
}

#[test]
fn pins_and_bus_are_those_of_the_driver() {
    for panel in known() {
        let trace = trace(&panel.id).unwrap();
        let pins = &panel.pins;
        let named = [
            ("CS", Some(pins.cs)),
            ("CS2", pins.second_cs),
            ("DC", Some(pins.dc)),
            ("RST", Some(pins.reset)),
            ("BUSY", Some(pins.busy)),
            ("PWR", pins.power),
        ];
        let named = named
            .into_iter()
            .filter_map(|(name, pin)| Some((name.to_owned(), pin?)));
        assert_eq!(
            named.collect::<BTreeMap<_, _>>(),
            trace.pins,
            "{}",
            panel.id
        );
        // Two drivers have a bus of their own without a speed.
        assert_eq!(pins.spi_hz, trace.hz.unwrap_or(4_000_000), "{}", panel.id);
    }
}

#[test]
fn a_partial_refresh_follows_its_driver() {
    let mut with_one = known()
        .iter()
        .filter(|panel| panel.refresh.partial.is_some());
    let panel = with_one.next().unwrap();
    assert_eq!(panel.id, "waveshare-7.5-v2");
    assert_eq!(with_one.next(), None);

    let new = picture(panel);
    let mut old = new.clone();
    old.pixels.iter_mut().for_each(|pixel| *pixel = 1 - *pixel);
    let mut plan = panel.partial_plan(&old, &new).unwrap();
    // The driver counts on what the panel still has in its memory. Here it has slept since.
    let is_old = |op: &Op| matches!(op, Op::Send { command: 0x10, .. });
    let place = plan.powered.iter().position(is_old).unwrap();
    let Op::Send { data: sent_old, .. } = plan.powered.remove(place) else {
        unreachable!()
    };
    let Op::Send {
        command: 0x13,
        data: sent_new,
        ..
    } = &plan.powered[place]
    else {
        panic!("{:?}", plan.powered[place])
    };
    assert!(sent_old.iter().zip(sent_new).all(|(old, new)| *old == !new));
    let trace = trace("waveshare-7.5-v2-partial").unwrap();
    let expected = expected("waveshare-7.5-v2-partial", trace);
    assert_same("partial", &planned(&plan, panel.family), &expected);
}

#[test]
fn no_wait_ends_during_a_refresh() {
    for panel in known() {
        let limit = Duration::from_secs(panel.refresh.limit_s);
        let normal = Duration::from_secs_f64(panel.refresh.normal.seconds);
        assert!(limit >= normal.mul_f64(1.5), "{}", panel.id);
    }
}
