//! What the buttons of a panel mean, and how a short press differs from a long one.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::app::Meaning;
use crate::panel::Panel;
use crate::settings::{Role, Settings};

const HOLD: Duration = Duration::from_millis(800);
/// The id of the plugin that the last button opens if the user has chosen nothing else.
const YOURS: &str = "calendar";

/// Of a button by its place in the row, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Short(usize),
    Hold(usize),
}

/// Tells short presses from long ones.
#[derive(Clone, Debug, Default)]
pub struct Buttons {
    /// The buttons that are down, and when each of them counts as held.
    down: BTreeMap<usize, Option<Duration>>,
}

impl Buttons {
    /// `holds`: the button has a second meaning, for which it must not wait for the release.
    pub fn change(
        &mut self,
        place: usize,
        down: bool,
        now: Duration,
        holds: bool,
    ) -> Option<Press> {
        if down {
            let held_at = holds.then(|| now + HOLD);
            self.down.entry(place).or_insert(held_at);
            return None;
        }
        let held_at = self.down.remove(&place)?;
        Some(match held_at {
            Some(at) if at <= now => Press::Hold(place),
            _ => Press::Short(place),
        })
    }

    /// The next button that is held by now, each of them once.
    pub fn tick(&mut self, now: Duration) -> Option<Press> {
        let held = |at: &Option<Duration>| at.is_some_and(|at| at <= now);
        let (&place, _) = self.down.iter().find(|(_, at)| held(at))?;
        self.down.remove(&place);
        Some(Press::Hold(place))
    }

    /// When the next button counts as held.
    pub fn due(&self) -> Option<Duration> {
        self.down.values().flatten().min().copied()
    }
}

/// Whether the screen on the panel has such an action is not asked here.
pub fn meaning(press: Press, settings: &Settings, panel: &Panel) -> Meaning {
    let count = panel.buttons.len();
    match press {
        Press::Short(place) if place >= count => Meaning::Nothing,
        Press::Short(0) => Meaning::Next,
        Press::Short(place) => match settings.buttons.get(&panel.buttons[place]) {
            Some(role) => chosen(role, settings),
            None if count > 2 && place == count - 1 => yours(settings),
            None => Meaning::Action(place),
        },
        Press::Hold(0) if count == 1 => Meaning::Action(1),
        Press::Hold(0) if count > 1 => Meaning::Home,
        Press::Hold(_) => Meaning::Nothing,
    }
}

fn chosen(role: &Role, settings: &Settings) -> Meaning {
    let exists = |id: &String| settings.screens.iter().any(|screen| screen.id == *id);
    match role {
        Role::Action(number) if *number > 0 => Meaning::Action(*number),
        Role::Screen(id) if exists(id) => Meaning::Screen(id.clone()),
        Role::Refresh => Meaning::Refresh,
        Role::Action(_) | Role::Screen(_) | Role::Nothing => Meaning::Nothing,
    }
}

fn yours(settings: &Settings) -> Meaning {
    let mut screens = settings.screens.iter();
    screens
        .find(|screen| screen.plugin == YOURS)
        .map_or(Meaning::Nothing, |screen| {
            Meaning::Screen(screen.id.clone())
        })
}
