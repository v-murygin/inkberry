//! What a panel is and can do, and the way of a picture onto it.

mod spectra6;
mod uc81xx;

use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;

use crate::image::{Frame, Palette};
use crate::manifest::explain;
use crate::settings::Turn;

/// What the core has to know about a panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub width: u32,
    pub height: u32,
    pub palette: Palette,
    /// The names of the buttons, in their order. The first belongs to the system.
    pub buttons: Vec<String>,
    /// How long a refresh takes.
    pub normal: Duration,
    pub fast: Option<Duration>,
    /// The rest between two refreshes that nobody asked for.
    pub min_interval: Duration,
    /// Whether it has a light beside it.
    pub light: bool,
}

/// One step on the way to a new picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Reset {
        low: Duration,
        high: Duration,
    },
    Send {
        command: u8,
        data: Vec<u8>,
    },
    Pause(Duration),
    /// Until the panel is ready. If it does not say that it is busy, `quiet` is enough.
    Ready {
        quiet: Duration,
        limit: Duration,
    },
    /// Until the refresh is over. A panel that does not say that it refreshes gets the whole
    /// `limit`.
    Refreshed {
        limit: Duration,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub start: Vec<Op>,
    /// Begins by switching the high voltage on.
    pub powered: Vec<Op>,
    /// Switches it off. Runs whenever `powered` has begun, whatever has failed.
    pub closing: Vec<Op>,
}

/// A file in `panels/`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub id: String,
    pub name: String,
    pub family: Family,
    /// Whether someone has seen it work.
    pub tested: bool,
    pub width: u32,
    pub height: u32,
    pub palette: Palette,
    /// What the colours of the palette look like in sRGB, in their order. Only photos use them.
    #[serde(default)]
    pub measured: Vec<[u8; 3]>,
    pub min_interval_s: u64,
    /// Its numbers in the EEPROM of an Inky board.
    #[serde(default)]
    pub eeprom: Vec<u8>,
    pub pins: Pins,
    pub refresh: Refresh,
    pub commands: Commands,
}

/// A kind of controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    /// Spectra 6 with one chip select.
    Spectra6,
    /// Black and white.
    Uc81xx,
}

/// GPIO numbers.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub cs: u32,
    pub dc: u32,
    pub reset: u32,
    pub busy: u32,
    /// Switches the supply of the panel, on some boards.
    pub power: Option<u32>,
    pub light: Option<u32>,
    pub spi_hz: u32,
    /// In their order.
    #[serde(default)]
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub name: String,
    pub pin: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refresh {
    pub normal_s: f64,
    pub fast: Option<Mode>,
    /// Changes only the pixels that differ. For `inkberry panel test`.
    pub partial: Option<Mode>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub seconds: f64,
    /// Commands that take the place of those in `start` with the same first byte.
    #[serde(default)]
    pub replace: Vec<Vec<u8>>,
    /// Take the place of the whole lists in `commands`.
    pub start: Option<Vec<Vec<u8>>>,
    pub before_refresh: Option<Vec<Vec<u8>>>,
}

/// Every inner list is a command and its data.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commands {
    /// How long the reset is held, and the pause after it.
    pub reset_ms: [u64; 2],
    /// Spectra 6: the pause once the panel is ready after the reset.
    #[serde(default)]
    pub settle_ms: u64,
    pub start: Vec<Vec<u8>>,
    pub before_refresh: Vec<Vec<u8>>,
    /// After the high voltage is off.
    pub after: Vec<Vec<u8>>,
    /// The very last command. A panel that sleeps says nothing until its next reset.
    pub sleep: Option<Vec<u8>>,
}

/// The files in `panels/`.
const FILES: &[&str] = &[
    include_str!("../../../panels/inky-impression-7.3-e673.toml"),
    include_str!("../../../panels/waveshare-7.3-e.toml"),
    include_str!("../../../panels/waveshare-7.5-v2.toml"),
];

/// A refresh takes longer in a cold room.
const REFRESHED: Op = Op::Refreshed {
    limit: Duration::from_secs(40),
};

/// The panels that the program knows.
pub fn known() -> Vec<Description> {
    let files = FILES.iter();
    files
        .map(|text| Description::parse(text).expect("the files in panels/ are tested"))
        .collect()
}

impl Description {
    pub fn parse(text: &str) -> Result<Description, String> {
        let description: Description =
            toml::from_str(text).map_err(|error| explain(error, text))?;
        description.check()?;
        Ok(description)
    }

    /// Its size is that seen by someone in front of it.
    pub fn panel(&self, turn: Turn) -> Panel {
        let (width, height) = turn.size(self.width, self.height);
        let buttons = self.pins.buttons.iter();
        let fast = self.refresh.fast.as_ref();
        Panel {
            width,
            height,
            palette: self.palette,
            buttons: buttons.map(|button| button.name.clone()).collect(),
            normal: Duration::from_secs_f64(self.refresh.normal_s),
            fast: fast.map(|fast| Duration::from_secs_f64(fast.seconds)),
            min_interval: Duration::from_secs(self.min_interval_s),
            light: self.pins.light.is_some(),
        }
    }

    /// The colours for photos: as measured, or pure if nobody has measured them.
    pub fn colors(&self) -> &[[u8; 3]] {
        match self.measured.is_empty() {
            true => self.palette.colors(),
            false => &self.measured,
        }
    }

    /// `frame` is in the panel's own rows. Without a fast mode everything is normal.
    pub fn plan(&self, frame: &Frame, fast: bool) -> Result<Plan, String> {
        self.check_frame(frame)?;
        let mode = self.refresh.fast.as_ref().filter(|_| fast);
        let commands = self.commands(mode);
        Ok(match self.family {
            Family::Spectra6 => spectra6::plan(&commands, &frame.pixels),
            Family::Uc81xx => uc81xx::plan(&commands, None, &frame.pixels),
        })
    }

    /// Changes only what differs from `old`, which the panel shows now.
    pub fn partial_plan(&self, old: &Frame, new: &Frame) -> Result<Plan, String> {
        self.check_frame(old)?;
        self.check_frame(new)?;
        match (self.family, &self.refresh.partial) {
            (Family::Uc81xx, Some(mode)) => {
                let commands = self.commands(Some(mode));
                Ok(uc81xx::plan(&commands, Some(&old.pixels), &new.pixels))
            }
            _ => Err(format!("{} has no partial refresh", self.name)),
        }
    }

    fn check_frame(&self, frame: &Frame) -> Result<(), String> {
        let own = (self.width, self.height, self.palette);
        if (frame.width, frame.height, frame.palette) == own {
            return Ok(());
        }
        Err(format!(
            "a picture of {}×{} in {:?} does not fit the panel",
            frame.width, frame.height, frame.palette
        ))
    }

    /// The commands of a mode, or without one those of a normal refresh.
    fn commands(&self, mode: Option<&Mode>) -> Commands {
        let mut commands = self.commands.clone();
        let Some(mode) = mode else {
            return commands;
        };
        if let Some(start) = &mode.start {
            commands.start.clone_from(start);
        }
        if let Some(before_refresh) = &mode.before_refresh {
            commands.before_refresh.clone_from(before_refresh);
        }
        for command in &mut commands.start {
            if let Some(other) = mode.replace.iter().find(|other| other[0] == command[0]) {
                command.clone_from(other);
            }
        }
        commands
    }

    /// Checks what concerns more than one value.
    fn check(&self) -> Result<(), String> {
        // Pixels share a byte.
        let problem = match self.family {
            Family::Spectra6 if self.width % 2 == 1 => Some("the width is odd"),
            Family::Uc81xx if self.palette != Palette::Mono => {
                Some("this family is black and white")
            }
            Family::Uc81xx if !self.width.is_multiple_of(8) => {
                Some("the width is not a multiple of 8")
            }
            _ => None,
        };
        if let Some(problem) = problem {
            return Err(problem.to_owned());
        }
        let colors = self.palette.colors().len();
        if self.colors().len() != colors {
            return Err(format!("`measured`: the palette has {colors} colours"));
        }
        let [black, white] = [self.colors()[0], self.colors()[1]];
        if black
            .iter()
            .zip(white)
            .any(|(&black, white)| black >= white)
        {
            return Err("`measured`: white is not brighter than black".to_owned());
        }
        self.pins.check()?;
        let Refresh {
            normal_s,
            fast,
            partial,
        } = &self.refresh;
        let modes = || fast.iter().chain(partial);
        if !is_time(*normal_s) || !modes().all(|mode| is_time(mode.seconds)) {
            return Err("a refresh takes some time".to_owned());
        }
        self.commands.check()?;
        modes().try_for_each(|mode| mode.check(&self.commands.start))
    }
}

impl Pins {
    fn check(&self) -> Result<(), String> {
        let mut pins = HashSet::new();
        let mut names = HashSet::new();
        let wires = [self.cs, self.dc, self.reset, self.busy];
        let others = self.power.into_iter().chain(self.light);
        let buttons = self.buttons.iter().map(|button| button.pin);
        for pin in wires.into_iter().chain(others).chain(buttons) {
            if !pins.insert(pin) {
                return Err(format!("pin {pin} is used twice"));
            }
        }
        for Button { name, .. } in &self.buttons {
            if !names.insert(name) {
                return Err(format!("two buttons are called `{name}`"));
            }
        }
        Ok(())
    }
}

impl Mode {
    /// `start` is that of a normal refresh.
    fn check(&self, start: &[Vec<u8>]) -> Result<(), String> {
        let start = self.start.as_deref().unwrap_or(start);
        let before_refresh = self.before_refresh.as_deref().unwrap_or_default();
        check_commands([&self.replace, start, before_refresh].into_iter().flatten())?;
        for command in &self.replace {
            if !start.iter().any(|start| start[0] == command[0]) {
                return Err(format!(
                    "`replace`: `start` has no command {:02x}",
                    command[0]
                ));
            }
        }
        Ok(())
    }
}

impl Commands {
    fn check(&self) -> Result<(), String> {
        let lists = [&self.start, &self.before_refresh, &self.after];
        check_commands(lists.into_iter().flatten().chain(&self.sleep))
    }
}

fn check_commands<'a>(mut commands: impl Iterator<Item = &'a Vec<u8>>) -> Result<(), String> {
    if commands.any(Vec::is_empty) {
        return Err("an empty command".to_owned());
    }
    Ok(())
}

/// `command` is not empty: `Description::parse` has checked it.
fn send(command: &[u8]) -> Op {
    Op::Send {
        command: command[0],
        data: command[1..].to_vec(),
    }
}

fn is_time(seconds: f64) -> bool {
    Duration::try_from_secs_f64(seconds).is_ok_and(|time| !time.is_zero())
}

/// The number of the panel in the EEPROM of an Inky board: seven bytes of width, height, colour,
/// board and panel, then the time of writing. None if the EEPROM is empty.
pub fn eeprom_number(bytes: &[u8; 29]) -> Option<u8> {
    Some(bytes[6]).filter(|number| !matches!(number, 0 | 0xff))
}
