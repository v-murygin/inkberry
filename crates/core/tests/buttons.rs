use std::time::Duration;

use inkberry_core::app::Meaning::{self, Action, Home, Next, Nothing, Refresh};
use inkberry_core::buttons::Press::{self, Hold, Short};
use inkberry_core::buttons::{Buttons, meaning};
use inkberry_core::image::{Edge, Palette};
use inkberry_core::panel::Panel;
use inkberry_core::settings::Settings;

const CALENDAR: &str = "[[screens]]\nid = \"a\"\nplugin = \"weather\"\n\
    [[screens]]\nid = \"cal\"\nplugin = \"calendar\"\n";

fn panel(buttons: usize) -> Panel {
    let names = ["A", "B", "C", "D", "E"];
    Panel {
        width: 800,
        height: 480,
        edge: Edge::default(),
        dot_um: 199,
        most_margin: 15,
        palette: Palette::Mono,
        buttons: names[..buttons]
            .iter()
            .map(|name| name.to_string())
            .collect(),
        normal: Duration::from_secs(19),
        fast: None,
        min_interval: Duration::from_secs(180),
        light: false,
    }
}

/// What short presses of all buttons mean, then a hold of the first.
fn meanings(buttons: usize, settings: &str) -> Vec<Meaning> {
    let settings = Settings::parse(settings, &[]).unwrap();
    let presses = (0..buttons).map(Short).chain([Hold(0)]);
    presses
        .map(|press| meaning(press, &settings, &panel(buttons)))
        .collect()
}

fn screen(id: &str) -> Meaning {
    Meaning::Screen(id.to_owned())
}

#[test]
fn roles_by_number_of_buttons() {
    let cal = || screen("cal");
    for (buttons, expected) in [
        (5, vec![Next, Action(1), Action(2), Action(3), cal(), Home]),
        (4, vec![Next, Action(1), Action(2), cal(), Home]),
        (3, vec![Next, Action(1), cal(), Home]),
        (2, vec![Next, Action(1), Home]),
        (1, vec![Next, Action(1)]),
        (0, vec![Nothing]),
    ] {
        assert_eq!(meanings(buttons, CALENDAR), expected, "{buttons}");
    }
    let settings = Settings::parse(CALENDAR, &[]).unwrap();
    for press in [Short(0), Short(4), Hold(1)] {
        assert_eq!(meaning(press, &settings, &panel(0)), Nothing);
    }
    for press in [Short(4), Hold(1), Hold(3)] {
        assert_eq!(meaning(press, &settings, &panel(4)), Nothing);
    }
}

#[test]
fn the_first_button_cannot_be_reassigned() {
    let roles = "[buttons]\nA = \"nothing\"\nB = \"refresh\"\nC = { screen = \"a\" }\n\
        D = { action = 3 }\n";
    assert_eq!(
        meanings(4, &format!("{roles}{CALENDAR}")),
        [Next, Refresh, screen("a"), Action(3), Home]
    );
}

#[test]
fn without_a_calendar_yours_is_unused() {
    let weather = "[[screens]]\nid = \"a\"\nplugin = \"weather\"\n";
    let last = |settings: &str| meanings(4, settings)[3].clone();
    assert_eq!(last(weather), Nothing);
    assert_eq!(last("[buttons]\nD = { screen = \"removed\" }"), Nothing);
    assert_eq!(last("[buttons]\nD = { action = 0 }"), Nothing);
}

/// One button; the times are in seconds.
#[derive(Default)]
struct One {
    buttons: Buttons,
    holds: bool,
}

impl One {
    fn change(&mut self, down: bool, at: f64) -> Option<Press> {
        self.buttons.change(0, down, seconds(at), self.holds)
    }

    fn tick(&mut self, at: f64) -> Option<Press> {
        self.buttons.tick(seconds(at))
    }
}

fn holding() -> One {
    One {
        holds: true,
        ..One::default()
    }
}

fn seconds(at: f64) -> Duration {
    Duration::from_secs_f64(at)
}

#[test]
fn short_fires_on_release() {
    let mut one = holding();
    assert_eq!(one.change(true, 0.0), None);
    assert_eq!(one.change(false, 0.3), Some(Short(0)));
    assert_eq!(one.buttons.due(), None);
}

#[test]
fn hold_fires_while_pressed() {
    let mut one = holding();
    assert_eq!(one.change(true, 0.0), None);
    assert_eq!(one.buttons.due(), Some(seconds(0.8)));
    assert_eq!(one.tick(0.79), None);
    assert_eq!(one.tick(0.8), Some(Hold(0)));
    assert_eq!(one.tick(0.9), None);
    assert_eq!(one.change(false, 1.5), None);

    let mut late = holding();
    late.change(true, 0.0);
    assert_eq!(late.change(false, 0.9), Some(Hold(0)));
    assert_eq!(late.tick(1.0), None);
}

#[test]
fn a_button_without_a_hold_waits_for_the_release() {
    let mut one = One::default();
    assert_eq!(one.change(true, 0.0), None);
    assert_eq!(one.buttons.due(), None);
    assert_eq!(one.tick(2.0), None);
    assert_eq!(one.change(false, 3.0), Some(Short(0)));
}

#[test]
fn odd_signals_do_no_harm() {
    let mut one = holding();
    assert_eq!(one.change(false, 0.0), None);
    assert_eq!(one.change(true, 1.0), None);
    assert_eq!(one.change(true, 1.5), None);
    assert_eq!(one.tick(1.8), Some(Hold(0)));
    assert_eq!(one.change(true, 2.0), None);
    assert_eq!(one.change(false, 2.1), Some(Short(0)));

    let mut two = Buttons::default();
    assert_eq!(two.change(0, true, seconds(0.0), true), None);
    assert_eq!(two.change(1, true, seconds(0.1), false), None);
    assert_eq!(two.change(0, false, seconds(0.2), true), Some(Short(0)));
    assert_eq!(two.change(1, false, seconds(0.3), false), Some(Short(1)));
}
