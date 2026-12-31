//! What the files in `panels/` say, and the operations that show a picture.

use std::collections::HashSet;
use std::fs;
use std::time::Duration;

use inkberry_core::image::{Frame, Palette};
use inkberry_core::panel::{Description, Family, Op, Panel, Plan, eeprom_number, known};
use inkberry_core::settings::Turn;

const INKY: &str = include_str!("../../../panels/inky-impression-7.3-e673.toml");
const WAVESHARE: &str = include_str!("../../../panels/waveshare-7.5-v2.toml");
const SSD: &str = include_str!("../../../panels/waveshare-4.26.toml");

fn inky() -> Description {
    Description::parse(INKY).unwrap()
}

/// The Inky's file with one change.
fn changed(from: &str, to: &str) -> Result<Description, String> {
    changed_in(INKY, from, to)
}

fn changed_in(file: &str, from: &str, to: &str) -> Result<Description, String> {
    assert_eq!(file.matches(from).count(), 1, "{from}");
    Description::parse(&file.replace(from, to))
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

/// The commands, and nothing of the rest.
fn commands(ops: &[Op]) -> Vec<(u8, &[u8])> {
    let commands = ops.iter().filter_map(|op| match op {
        Op::Send { command, data, .. } => Some((*command, data.as_slice())),
        _ => None,
    });
    commands.collect()
}

#[test]
fn the_voltage_is_on_only_between_its_commands() {
    for description in known() {
        let id = &description.id;
        for fast in [false, true] {
            let plan = description.plan(&full(description), fast).unwrap();
            let (start, powered) = (commands(&plan.start), commands(&plan.powered));
            let closing = commands(&plan.closing);
            // What refreshes, and what switches the voltage on for good.
            let refreshes: &[u8] = match (description.family, powered[0].0) {
                (Family::Ssd, _) => &[0x20],
                (Family::Uc, 0x17) => &[0x17],
                (Family::Uc, _) => &[0x04, 0x12],
            };
            assert_eq!(powered[0].0, refreshes[0], "{id}");
            if refreshes == [0x04, 0x12] {
                assert_eq!(closing[0].0, 0x02, "{id}");
            }
            for refresh in refreshes {
                let count = |sent: &[(u8, &[u8])]| {
                    let is_harmless = |parts: &[u8]| parts[0] & 0x44 == 0;
                    let mut parts: &[u8] = &[0xFF];
                    let mut times = 0;
                    for (command, data) in sent {
                        if *command == 0x22 {
                            parts = data;
                        }
                        let measures = *refresh == 0x20 && is_harmless(parts);
                        times += usize::from(command == refresh && !measures);
                    }
                    times
                };
                assert_eq!(count(&start) + count(&closing), 0, "{id}");
                let times = powered.iter().filter(|(command, _)| command == refresh);
                // The driver of the 3.52" B has 04 before the picture and once more after it.
                let expected = 1 + usize::from(*refresh == 0x04 && id == "waveshare-3.52-b");
                assert_eq!(times.count(), expected, "{id}");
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
            ..
        } => Some(data),
        _ => None,
    });
    assert_eq!(picture, Some(&vec![0x01, 0x23, 0x56, 0x01]));
}

#[test]
fn without_a_partial_mode_there_is_none() {
    let picture = full(&inky());
    assert!(inky().partial_plan(&picture, &picture).is_err());
}

#[test]
fn a_wrong_picture_is_refused() {
    let waveshare = Description::parse(WAVESHARE).unwrap();
    let (right, wrong) = (full(&waveshare), full(&inky()));
    assert!(waveshare.partial_plan(&wrong, &right).is_err());
    assert!(waveshare.partial_plan(&right, &wrong).is_err());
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
    for (from, to, expected) in [
        ("tested = true", "testd = true", ": unknown field `testd`"),
        (
            "\"Spectra6\"",
            "\"spectra7\"",
            ": unknown variant `spectra7`",
        ),
        (
            "family = \"uc\"",
            "family = \"ud\"",
            ": unknown variant `ud`",
        ),
    ] {
        let error = changed(from, to).unwrap_err();
        let line = INKY.lines().position(|line| line.contains(from)).unwrap() + 1;
        let expected = format!("line {line}{expected}");
        assert!(error.starts_with(&expected), "{error}");
    }
}

#[test]
fn parts_that_do_not_fit_together_are_refused() {
    for (from, to, expected) in [
        ("busy = 17", "busy = 24", "pin 24 is used twice"),
        ("light = 13", "light = 27", "pin 27 is used twice"),
        ("cs = 8", "cs = 8\nsecond_cs = 8", "pin 8 is used twice"),
        ("name = \"B\"", "name = \"A\"", "two buttons are called `A`"),
        ("[0x30, 0x08]", "[]", "an empty command"),
        (
            "seconds = 19.0",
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
        (
            "[0x30, 0x08]",
            "{ second = [0x30, 0x08] }",
            "a command for a second controller without `second_cs`",
        ),
    ] {
        assert_eq!(changed(from, to), Err(expected.to_owned()), "{to}");
    }
}

/// What could leave a panel under its high voltage, or send it something while it is busy.
#[test]
fn dangerous_steps_are_refused() {
    let first = "[0x30, 0x08]";
    let end = "closing = [[0x02, 0x00], \"ready\"";
    for (from, to, expected) in [
        (first, "[0x04]", "`start` has the command 04, 12 or 17"),
        (
            first,
            "[0x12, 0x00]",
            "`start` has the command 04, 12 or 17",
        ),
        (
            first,
            "[0x17, 0xA5]",
            "`start` has the command 04, 12 or 17",
        ),
        (
            first,
            "\"refreshed\"",
            "\"refreshed\" stands once, in `powered`",
        ),
        (
            end,
            "closing = [\"ready\"",
            "`closing` does not begin with the command 02",
        ),
        (
            end,
            "closing = [[0x02, 0x00], [0x04]",
            "`closing` has the command 04, 12 or 17",
        ),
    ] {
        assert_eq!(changed(from, to), Err(expected.to_owned()), "{to}");
    }

    // Commands of the normal mode, which comes first.
    let once = |file: &str, from: &str, to: &str| {
        assert!(file.contains(from), "{from}");
        Description::parse(&file.replacen(from, to, 1)).unwrap_err()
    };
    for (from, to, expected) in [
        (
            "  { reset_ms = [30, 30] },\n",
            "",
            "`start` does not begin with a reset",
        ),
        (
            "powered = [[0x04], ",
            "powered = [",
            "`powered` does not begin with the command 04 or 17 a5",
        ),
        ("[0x12, 0x00], ", "", "`powered` has no command 12"),
        (
            "\"refreshed\"]",
            "[0x50, 0xF7], \"refreshed\"]",
            "\"refreshed\" does not follow the refresh",
        ),
        (
            "\"refreshed\"]",
            "\"refreshed\", [0x12, 0x00]]",
            "a second refresh in `powered`",
        ),
        (
            "\"refreshed\"]",
            "\"ready\"]",
            "\"refreshed\" stands once, in `powered`",
        ),
    ] {
        assert_eq!(once(INKY, from, to), expected, "{to}");
    }
    for (from, to, expected) in [
        (
            "[0x22, 0xF7],",
            "[0x22, 0xF7], [0x20],",
            "`start` has a command 20 that refreshes",
        ),
        (
            "[0x22, 0xF7],",
            "[0x20],",
            "`start` has a command 20 that refreshes",
        ),
        (
            "powered = [[0x20], \"refreshed\"",
            "powered = [[0x20], \"refreshed\", [0x20]",
            "a second refresh in `powered`",
        ),
        (
            "powered = [[0x20], ",
            "powered = [",
            "`powered` does not begin with the command 20",
        ),
        (
            "closing = [\"ready\", ",
            "closing = [",
            "`closing` does not begin with \"ready\"",
        ),
        (
            "closing = [\"ready\", ",
            "closing = [\"ready\", [0x20], ",
            "`closing` has the command 20",
        ),
    ] {
        assert_eq!(once(SSD, from, to), expected, "{to}");
    }

    // C4 leaves the high voltage on, and only the sleep ends it.
    let stays_on = SSD.replacen("[0x22, 0xF7],", "[0x22, 0xC4],", 1);
    Description::parse(&stays_on).unwrap();
    let no_sleep = stays_on.replacen("[0x10, 0x01]", "[0x3C, 0x01]", 1);
    let error = Description::parse(&no_sleep).unwrap_err();
    assert_eq!(error, "nothing switches the high voltage off");

    // Both controllers have one of their own.
    let two = INKY.replacen("cs = 8", "cs = 8\nsecond_cs = 7", 1);
    let two = two.replace("powered = [[0x04], ", "powered = [{ both = [0x04] }, ");
    let error = Description::parse(&two).unwrap_err();
    assert_eq!(error, "nothing switches the high voltage off");
    let end = "closing = [[0x02, 0x00]";
    Description::parse(&two.replace(end, "closing = [{ both = [0x02, 0x00] }")).unwrap();
}

#[test]
fn a_picture_that_does_not_fit_is_refused() {
    let picture = "{ picture = 0x24, bits = 1, values = [0, 1] }";
    for (to, expected) in [
        (
            "bits = 3, values = [0, 1]",
            "picture 24: a pixel has 1, 2 or 4 bits",
        ),
        (
            "bits = 1, values = [0, 1, 1]",
            "picture 24: the palette has 2 colours",
        ),
        (
            "bits = 1, values = [0, 2]",
            "picture 24: a value has more than 1 bits",
        ),
        (
            "bits = 1, values = [0, 1], columns = [8, 8]",
            "picture 24: no such columns",
        ),
        (
            "bits = 1, values = [0, 1], columns = [0, 404]",
            "picture 24: a row does not fill its bytes",
        ),
    ] {
        let to = format!("{{ picture = 0x24, {to} }}");
        let error = Description::parse(&SSD.replacen(picture, &to, 1)).unwrap_err();
        assert_eq!(error, expected, "{to}");
    }
}

/// The data of a command that is sent once.
fn data(plan: &Plan, wanted: u8) -> &[u8] {
    let ops = [&plan.start, &plan.powered, &plan.closing];
    let mut sent = ops.into_iter().flat_map(|ops| commands(ops));
    let (_, data) = sent.find(|(command, _)| *command == wanted).unwrap();
    assert!(sent.all(|(command, _)| command != wanted));
    data
}

#[test]
fn eight_pixels_share_a_byte() {
    let mut small = Description::parse(WAVESHARE).unwrap();
    (small.width, small.height) = (16, 2);
    let mut frame = full(&small);
    for black in [0, 9, 31] {
        frame.pixels[black] = 0;
    }
    let plan = small.plan(&frame, false).unwrap();
    let white = [0b0111_1111, 0b1011_1111, 0b1111_1111, 0b1111_1110];
    assert_eq!(data(&plan, 0x10), white);
    assert_eq!(data(&plan, 0x13), white.map(|byte: u8| !byte));
}

/// The columns of a picture may leave the panel, which gives the rest of them the filling.
#[test]
fn columns_and_rows_have_an_order() {
    let bits = |byte: u8| {
        (0..8)
            .rev()
            .map(move |bit| byte >> bit & 1)
            .collect::<Vec<_>>()
    };
    let make = |more: &str| {
        let from = "{ picture = 0x24, bits = 1, values = [0, 1] }";
        let to = format!("{{ picture = 0x24, bits = 1, values = [0, 1], {more} }}");
        let mut small = Description::parse(&SSD.replace(from, &to)).unwrap();
        (small.width, small.height) = (8, 3);
        let mut frame = full(&small);
        frame.pixels = [0x01, 0x02, 0x03].map(bits).concat();
        let plan = small.plan(&frame, false).unwrap();
        data(&plan, 0x24).to_vec()
    };
    assert_eq!(make("rows = \"down\""), [1, 2, 3]);
    assert_eq!(make("rows = \"up\""), [3, 2, 1]);
    assert_eq!(make("rows = \"ends\""), [1, 3, 2]);
    let filled = make("columns = [-4, 12], fill = 1");
    assert_eq!(filled, [0xF0, 0x1F, 0xF0, 0x2F, 0xF0, 0x3F]);
}

#[test]
fn the_eeprom_names_the_panel() {
    let mut bytes = [b'x'; 29];
    bytes[..8].copy_from_slice(&[0x20, 0x03, 0xe0, 0x01, 0x06, 0x0c, 0x16, 0x15]);
    assert_eq!(eeprom_number(&bytes), Some(22));
    assert_eq!(eeprom_number(&[0xff; 29]), None);
    assert_eq!(eeprom_number(&[0; 29]), None);
}

/// Whoever has one of them finds there where to buy it and what fits it.
#[test]
fn the_pages_about_hardware_name_every_panel() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/hardware");
    let pages: String = fs::read_dir(folder)
        .unwrap()
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    for panel in known() {
        let cell = format!("| `{}` |", panel.id);
        assert_eq!(pages.matches(&cell).count(), 1, "{}", panel.id);
    }
}
