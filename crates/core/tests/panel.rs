//! What the files in `panels/` say, and the operations that show a picture.

use std::collections::HashSet;
use std::fs;
use std::time::Duration;

use inkberry_core::image::{Frame, Palette};
use inkberry_core::panel::{Description, Op, Panel, Plan, eeprom_number, known};
use inkberry_core::settings::Turn;

const INKY: &str = include_str!("../../../panels/inky-impression-7.3-e673.toml");

fn inky() -> Description {
    Description::parse(INKY).unwrap()
}

/// The Inky's file with one change.
fn changed(from: &str, to: &str) -> Result<Description, String> {
    assert_eq!(INKY.matches(from).count(), 1, "{from}");
    Description::parse(&INKY.replace(from, to))
}

fn frame(width: u32, height: u32, palette: Palette) -> Frame {
    Frame {
        width,
        height,
        palette,
        pixels: vec![1; (width * height) as usize],
    }
}

/// A picture for this panel.
fn full(description: &Description) -> Frame {
    frame(description.width, description.height, description.palette)
}

/// The plan as `tests/traces/record.py` writes it.
fn trace(plan: &Plan) -> String {
    let ops = [&plan.start, &plan.powered, &plan.closing];
    ops.into_iter().flatten().map(line).collect()
}

fn line(op: &Op) -> String {
    match op {
        Op::Reset { low, high } => format!("reset {} {}\n", low.as_millis(), high.as_millis()),
        Op::Pause(time) => format!("pause {}\n", time.as_millis()),
        Op::Ready { quiet, .. } => format!("ready {}\n", quiet.as_millis()),
        Op::Refreshed { limit } => format!("ready {}\n", limit.as_millis()),
        Op::Send { command, data } if data.len() > 100 => {
            format!("{command:02x} <{} bytes>\n", data.len())
        }
        Op::Send { command, data } => {
            let data: String = data.iter().map(|byte| format!(" {byte:02x}")).collect();
            format!("{command:02x}{data}\n")
        }
    }
}

fn commands(ops: &[Op]) -> Vec<u8> {
    let commands = ops.iter().filter_map(|op| match op {
        Op::Send { command, .. } => Some(*command),
        _ => None,
    });
    commands.collect()
}

#[test]
fn operations_match_the_makers_driver() {
    let normal = include_str!("../../../tests/traces/inky-e673-normal.txt");
    let fast = include_str!("../../../tests/traces/inky-e673-fast.txt");
    for (expected, is_fast) in [(normal, false), (fast, true)] {
        let expected: String = expected
            .split_inclusive('\n')
            .filter(|line| !line.starts_with('#'))
            .collect();
        let plan = inky().plan(&full(&inky()), is_fast).unwrap();
        assert_eq!(trace(&plan), expected, "fast: {is_fast}");
    }
}

#[test]
fn the_voltage_is_on_only_between_its_commands() {
    for description in known() {
        for fast in [false, true] {
            let plan = description.plan(&full(&description), fast).unwrap();
            let (start, powered) = (commands(&plan.start), commands(&plan.powered));
            let closing = commands(&plan.closing);
            let id = &description.id;
            assert!(matches!(plan.powered[0], Op::Send { command: 0x04, .. }));
            assert!(matches!(plan.closing[0], Op::Send { command: 0x02, .. }));
            for on_or_refresh in [0x04, 0x12] {
                assert!(!start.contains(&on_or_refresh), "{id}");
                assert!(!closing.contains(&on_or_refresh), "{id}");
                let times = powered.iter().filter(|&&c| c == on_or_refresh).count();
                assert_eq!(times, 1, "{id}");
            }
        }
    }
}

#[test]
fn two_pixels_share_a_byte() {
    let mut description = inky();
    (description.width, description.height) = (4, 2);
    let mut frame = full(&description);
    frame.pixels = vec![0, 1, 2, 3, 4, 5, 0, 1];
    let plan = description.plan(&frame, false).unwrap();
    let picture = plan.start.iter().find_map(|op| match op {
        Op::Send {
            command: 0x10,
            data,
        } => Some(data),
        _ => None,
    });
    assert_eq!(picture, Some(&vec![0x01, 0x23, 0x56, 0x01]));
}

#[test]
fn a_wrong_picture_is_refused() {
    for wrong in [
        frame(480, 800, Palette::Spectra6),
        frame(800, 480, Palette::Mono),
    ] {
        assert!(inky().plan(&wrong, false).is_err());
    }
}

#[test]
fn without_a_fast_mode_everything_is_normal() {
    let mut description = inky();
    description.refresh.fast = None;
    let frame = full(&description);
    assert_eq!(
        description.plan(&frame, true),
        description.plan(&frame, false)
    );
}

#[test]
fn known_panels_are_right() {
    let known = known();
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../panels");
    let mut files = 0;
    for file in fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let description = Description::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(path.file_stem().unwrap(), description.id.as_str());
        assert!(known.contains(&description), "{}", description.id);
        files += 1;
    }
    assert_eq!(known.len(), files);
    let mut numbers = HashSet::new();
    let all = known.iter().flat_map(|description| &description.eeprom);
    all.for_each(|number| assert!(numbers.insert(number), "{number} twice"));
}

#[test]
fn a_panel_for_the_core() {
    let expected = Panel {
        width: 800,
        height: 480,
        palette: Palette::Spectra6,
        buttons: ["A", "B", "C", "D"].map(str::to_owned).to_vec(),
        normal: Duration::from_secs(19),
        fast: Some(Duration::from_millis(9500)),
        min_interval: Duration::from_secs(180),
        light: true,
    };
    assert_eq!(inky().panel(Turn::None), expected);
    assert_eq!(inky().panel(Turn::Half), expected);
    let turned = Panel {
        width: 480,
        height: 800,
        ..expected
    };
    assert_eq!(inky().panel(Turn::Right), turned);
    assert_eq!(inky().panel(Turn::Left), turned);
}

#[test]
fn mistakes_name_the_line() {
    let error = changed("tested = true", "testd = true").unwrap_err();
    assert!(
        error.starts_with("line 5: unknown field `testd`"),
        "{error}"
    );
    let error = changed("\"spectra6\"", "\"spectra7\"").unwrap_err();
    assert!(
        error.starts_with("line 4: unknown variant `spectra7`"),
        "{error}"
    );
}

#[test]
fn parts_that_do_not_fit_together_are_refused() {
    for (from, to, expected) in [
        ("busy = 17", "busy = 24", "pin 24 is used twice"),
        ("light = 13", "light = 27", "pin 27 is used twice"),
        ("name = \"B\"", "name = \"A\"", "two buttons are called `A`"),
        (
            "[[0x30, 0x07]]",
            "[[0x31, 0x07]]",
            "`replace`: `start` has no command 31",
        ),
        ("[0x30, 0x08]", "[]", "an empty command"),
        ("[[0x30, 0x07]]", "[[]]", "an empty command"),
        (
            "[[0x06, 0x6F, 0x1F, 0x17, 0x49]]",
            "[[]]",
            "an empty command",
        ),
        ("[[0x00, 0x4F, 0x6E]]", "[[]]", "an empty command"),
        ("width = 800", "width = 801", "the width is odd"),
        (
            "normal_s = 19.0",
            "normal_s = 0.0",
            "a refresh takes some time",
        ),
        (
            "seconds = 9.5",
            "seconds = 0.0",
            "a refresh takes some time",
        ),
        (
            "seconds = 9.5",
            "seconds = -1.0",
            "a refresh takes some time",
        ),
        (
            "seconds = 9.5",
            "seconds = nan",
            "a refresh takes some time",
        ),
    ] {
        assert_eq!(changed(from, to), Err(expected.to_owned()), "{to}");
    }
}

#[test]
fn the_eeprom_names_the_panel() {
    let mut bytes = [b'x'; 29];
    bytes[..8].copy_from_slice(&[0x20, 0x03, 0xe0, 0x01, 0x06, 0x0c, 0x16, 0x15]);
    assert_eq!(eeprom_number(&bytes), Some(22));
    assert_eq!(eeprom_number(&[0xff; 29]), None);
    assert_eq!(eeprom_number(&[0; 29]), None);
}
