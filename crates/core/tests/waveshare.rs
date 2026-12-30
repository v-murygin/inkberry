//! The Waveshare panels: their operations beside those of the maker's drivers, which
//! `tests/traces/record_waveshare.py` has recorded.

use std::time::Duration;

use inkberry_core::image::{Frame, Palette};
use inkberry_core::panel::{Description, Op, Plan, known};

const E: &str = include_str!("../../../tests/traces/waveshare-7.3-e.txt");
const V2_NORMAL: &str = include_str!("../../../tests/traces/waveshare-7.5-v2-normal.txt");
const V2_FAST: &str = include_str!("../../../tests/traces/waveshare-7.5-v2-fast.txt");
const V2_PARTIAL: &str = include_str!("../../../tests/traces/waveshare-7.5-v2-partial.txt");

const V2_FILE: &str = include_str!("../../../panels/waveshare-7.5-v2.toml");

fn panel(id: &str) -> Description {
    let mut known = known().into_iter();
    known.find(|panel| panel.id == id).unwrap()
}

fn e() -> Description {
    panel("waveshare-7.3-e")
}

fn v2() -> Description {
    panel("waveshare-7.5-v2")
}

/// A picture for this panel that repeats these pixels.
fn frame(description: &Description, repeated: &[u8]) -> Frame {
    let &Description {
        width,
        height,
        palette,
        ..
    } = description;
    let pixels = repeated.iter().copied().cycle();
    Frame {
        width,
        height,
        palette,
        pixels: pixels.take((width * height) as usize).collect(),
    }
}

/// The picture that the recorder shows to this panel.
fn recorded(description: &Description) -> Frame {
    match description.palette {
        Palette::Mono => frame(description, &[0, 0, 0, 0, 1, 1, 1, 1]),
        Palette::Spectra6 => frame(description, &[0, 1, 2, 3, 4, 5]),
    }
}

/// The lines of a trace from the reset on. The two lines before it are for `hw`: the supply goes on,
/// and 20 ms pass. The last ones are the supply again, which stays on here.
fn steps(trace: &str) -> Vec<&str> {
    let lines: Vec<_> = trace
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let [
        _pins,
        "power on",
        "pause 20",
        steps @ ..,
        "pause 2000",
        "power off",
        _spi,
    ] = &lines[..]
    else {
        panic!("{lines:?}")
    };
    steps.to_vec()
}

/// Panics unless the operations are those of the trace, in the same order, with pauses as long and
/// waits at least as long.
fn assert_follows(plan: &Plan, trace: &[&str]) {
    let mut lines = trace.iter().copied().peekable();
    for op in [&plan.start, &plan.powered, &plan.closing]
        .into_iter()
        .flatten()
    {
        let least = match op {
            Op::Reset { low, high } => {
                let expected = format!("reset {} {}", low.as_millis(), high.as_millis());
                assert_eq!(lines.next(), Some(expected.as_str()));
                continue;
            }
            Op::Send { command, data } => {
                assert_eq!(lines.next(), Some(sent(*command, data).as_str()));
                continue;
            }
            Op::Pause(time) => {
                let expected = format!("pause {}", time.as_millis());
                assert_eq!(lines.next(), Some(expected.as_str()));
                continue;
            }
            Op::Ready { quiet, .. } => *quiet,
            Op::Refreshed { limit } => {
                assert!(*limit >= Duration::from_secs(40));
                *limit
            }
        };
        let pause = lines.next_if(|line| line.starts_with("pause "));
        let pause = pause.map_or(0, |line| line["pause ".len()..].parse().unwrap());
        assert!(least >= Duration::from_millis(pause));
        assert_eq!(lines.next(), Some("ready"));
    }
    assert_eq!(lines.next(), None);
}

/// As the recorder writes it.
fn sent(command: u8, data: &[u8]) -> String {
    let hex =
        |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!(" {byte:02x}")).collect() };
    if data.len() <= 100 {
        return format!("{command:02x}{}", hex(data));
    }
    let mut lengths = 1..9;
    let repeated = lengths.find(|n| data[*n..] == data[..data.len() - n]);
    let repeated = hex(&data[..repeated.unwrap()]);
    format!("{command:02x} <{} bytes of{repeated}>", data.len())
}

/// The data of this command. It is sent once.
fn data(plan: &Plan, wanted: u8) -> &[u8] {
    let ops = [&plan.start, &plan.powered, &plan.closing];
    let mut found = ops.into_iter().flatten().filter_map(|op| match op {
        Op::Send { command, data } if *command == wanted => Some(data),
        _ => None,
    });
    let data = found.next().expect("the command is sent");
    assert!(found.next().is_none());
    data
}

#[test]
fn the_e_follows_its_driver() {
    let mut steps = steps(E);
    // The driver switches the high voltage on twice, the first time long before the refresh. Here it
    // is on only for the refresh, as in Pimoroni's driver for the same kind of panel.
    let first = steps.iter().position(|line| *line == "04").unwrap();
    assert_eq!(steps[first..first + 2], ["04", "ready"]);
    assert!(steps[first + 2..].contains(&"04"));
    steps.drain(first..first + 2);
    let plan = e().plan(&recorded(&e()), false).unwrap();
    assert_follows(&plan, &steps);
}

#[test]
fn the_v2_follows_its_driver() {
    for (trace, fast) in [(V2_NORMAL, false), (V2_FAST, true)] {
        let plan = v2().plan(&recorded(&v2()), fast).unwrap();
        assert_follows(&plan, &without_questions(trace));
    }
}

/// The driver sends 71 before it reads BUSY. The maker's own version in C, EPD_7in5_V2.c, only reads.
fn without_questions(trace: &str) -> Vec<&str> {
    let mut steps = steps(trace);
    assert_eq!(steps.iter().filter(|line| **line == "71").count(), 3);
    steps.retain(|line| *line != "71");
    steps
}

#[test]
fn a_partial_refresh_follows_its_driver() {
    let old = frame(&v2(), &[0, 1]);
    let mut plan = v2().partial_plan(&old, &recorded(&v2())).unwrap();
    // The driver counts on what the panel still has in its memory. Here it has slept since.
    assert_eq!(data(&plan, 0x10), [0b0101_0101; 48_000]);
    let is_old = |op: &Op| matches!(op, Op::Send { command: 0x10, .. });
    let place = plan.powered.iter().position(is_old).unwrap();
    assert!(matches!(
        plan.powered[place + 1],
        Op::Send { command: 0x13, .. }
    ));
    plan.powered.remove(place);
    assert_follows(&plan, &without_questions(V2_PARTIAL));
}

#[test]
fn only_the_v2_has_a_partial_refresh() {
    for panel in known() {
        let frame = recorded(&panel);
        let has_one = panel.partial_plan(&frame, &frame).is_ok();
        assert_eq!(has_one, panel.id == "waveshare-7.5-v2", "{}", panel.id);
    }
}

#[test]
fn a_wrong_picture_is_refused() {
    let right = recorded(&v2());
    let wrong = recorded(&e());
    assert!(v2().plan(&wrong, false).is_err());
    assert!(v2().partial_plan(&wrong, &right).is_err());
    assert!(v2().partial_plan(&right, &wrong).is_err());
}

#[test]
fn eight_pixels_share_a_byte() {
    let mut small = v2();
    (small.width, small.height) = (16, 2);
    let mut frame = frame(&small, &[1]);
    for black in [0, 9, 31] {
        frame.pixels[black] = 0;
    }
    let plan = small.plan(&frame, false).unwrap();
    let white = [0b0111_1111, 0b1011_1111, 0b1111_1111, 0b1111_1110];
    assert_eq!(data(&plan, 0x10), white);
    assert_eq!(data(&plan, 0x13), white.map(|byte: u8| !byte));
}

#[test]
fn pins_and_bus_are_those_of_the_driver() {
    for (panel, traces) in [(e(), &[E][..]), (v2(), &[V2_NORMAL, V2_FAST, V2_PARTIAL])] {
        let pins = &panel.pins;
        let power = pins.power.unwrap();
        let names = format!(
            "pins RST {} DC {} CS {} BUSY {} PWR {power}",
            pins.reset, pins.dc, pins.cs, pins.busy
        );
        let bus = format!("spi {} mode 0", pins.spi_hz);
        for trace in traces {
            let mut lines = trace.lines().filter(|line| !line.starts_with('#'));
            assert_eq!(lines.next(), Some(names.as_str()));
            assert_eq!(lines.next_back(), Some(bus.as_str()));
        }
    }
}

#[test]
fn they_are_untested_and_have_nothing_but_a_panel() {
    for panel in [e(), v2()] {
        assert!(!panel.tested);
        assert!(panel.eeprom.is_empty());
        assert!(panel.pins.buttons.is_empty());
        assert_eq!(panel.pins.light, None);
        assert_eq!(panel.min_interval_s, 180);
    }
}

#[test]
fn mistakes_in_a_file_are_refused() {
    for (from, to, expected) in [
        ("power = 18", "power = 17", "pin 17 is used twice"),
        (
            "width = 800",
            "width = 804",
            "the width is not a multiple of 8",
        ),
        ("\"Mono\"", "\"Spectra6\"", "this family is black and white"),
        ("sleep = [0x07, 0xA5]", "sleep = []", "an empty command"),
        ("[0xE5, 0x5A]", "[]", "an empty command"),
        ("[0xE5, 0x6E]", "[]", "an empty command"),
        (
            "seconds = 0.4",
            "seconds = 0.0",
            "a refresh takes some time",
        ),
    ] {
        assert_eq!(V2_FILE.matches(from).count(), 1, "{from}");
        let error = Description::parse(&V2_FILE.replace(from, to)).unwrap_err();
        assert_eq!(error, expected, "{to}");
    }
}
