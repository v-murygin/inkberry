//! What a panel is and can do, and the way of a picture onto it.

mod files;
mod steps;

use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::Duration;

use serde::Deserialize;

use crate::image::{Edge, Frame, Palette};
use crate::manifest::explain;
use crate::settings::{Margins, Turn};

pub use steps::{Order, Picture, Step, Wait};

/// The shorter side in dots of the smallest panel that can have margins. On a smaller one the largest
/// margins leave a square of the code on Home only a single dot, and no phone can read it.
const SMALLEST_WITH_MAT: u32 = 340;

/// What the core has to know about a panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    /// The size of a page, which is what `edge` leaves.
    pub width: u32,
    pub height: u32,
    /// What a mat covers.
    pub edge: Edge,
    /// The size of a dot in thousandths of a millimetre.
    pub dot_um: u32,
    /// The largest margin that counts, in millimetres. 0: the panel is too small for any.
    pub most_margin: u32,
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

impl Panel {
    /// The size of all of it, as it hangs.
    pub fn whole(&self) -> (u32, u32) {
        let Edge {
            top,
            right,
            bottom,
            left,
        } = self.edge;
        (left + self.width + right, top + self.height + bottom)
    }

    /// The same panel behind another mat.
    pub fn with_margins(&self, margins: &Margins) -> Panel {
        let (width, height) = self.whole();
        let dots = |mm: u32| (mm.min(self.most_margin) * 1000).div_ceil(self.dot_um.max(1));
        let edge = Edge {
            top: dots(margins.top),
            right: dots(margins.right),
            bottom: dots(margins.bottom),
            left: dots(margins.left),
        };
        Panel {
            width: width - edge.left - edge.right,
            height: height - edge.top - edge.bottom,
            edge,
            ..self.clone()
        }
    }
}

/// One step on the way to a new picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Reset {
        low: Duration,
        high: Duration,
    },
    Send {
        to: Chips,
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

/// The controllers that a command is for. Most panels have only the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chips {
    #[default]
    First,
    Second,
    Both,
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
    /// As a viewer sees it who has the maker's name for it: a panel whose rows are its short sides
    /// lies on its side.
    pub width: u32,
    pub height: u32,
    /// The diagonal of the picture. The dots are square, so it gives their size.
    pub inches: f64,
    /// How far its own rows are turned against that.
    #[serde(default)]
    pub turn: Turn,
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
}

/// How the commands of a controller switch the high voltage. This decides what a file must do, and
/// what BUSY means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    /// 04 switches it on, 12 refreshes and 02 switches it off; or 17 does all of it. As in the
    /// UC81xx and in the controllers for Spectra 6. Busy while BUSY is low.
    Uc,
    /// 22 says what 20 does: all of it, if it is to refresh. As in the SSD16xx. Busy while BUSY is
    /// high.
    Ssd,
}

/// GPIO numbers.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub cs: u32,
    /// Of the second controller. Large panels have one for each half.
    pub second_cs: Option<u32>,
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
    /// How long a refresh may take before it counts as failed. It takes longer in a cold room.
    #[serde(default = "limit")]
    pub limit_s: u64,
    pub normal: Mode,
    pub fast: Option<Mode>,
    /// Changes only the pixels that differ. For `inkberry panel test`.
    pub partial: Option<Mode>,
    /// Switches the high voltage off. The last command is often sleep: the panel then says nothing
    /// until its next reset.
    pub closing: Vec<Step>,
}

fn limit() -> u64 {
    40
}

/// One way to refresh.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub seconds: f64,
    pub start: Vec<Step>,
    /// Begins by switching the high voltage on, and refreshes.
    pub powered: Vec<Step>,
}

/// The panels that the program knows.
pub fn known() -> &'static [Description] {
    static KNOWN: LazyLock<Vec<Description>> = LazyLock::new(|| {
        let files = files::FILES.iter();
        files
            .map(|text| Description::parse(text).expect("the files in panels/ are tested"))
            .collect()
    });
    &KNOWN
}

impl Description {
    pub fn parse(text: &str) -> Result<Description, String> {
        let description: Description =
            toml::from_str(text).map_err(|error| explain(error, text))?;
        description.check()?;
        Ok(description)
    }

    /// Its size is that seen by someone in front of it, without a mat.
    pub fn panel(&self, turn: Turn) -> Panel {
        let (width, height) = turn.size(self.width, self.height);
        let buttons = self.pins.buttons.iter();
        let fast = self.refresh.fast.as_ref();
        Panel {
            width,
            height,
            edge: Edge::default(),
            dot_um: self.dot_um(),
            most_margin: self.most_margin(),
            palette: self.palette,
            buttons: buttons.map(|button| button.name.clone()).collect(),
            normal: Duration::from_secs_f64(self.refresh.normal.seconds),
            fast: fast.map(|fast| Duration::from_secs_f64(fast.seconds)),
            min_interval: Duration::from_secs(self.min_interval_s),
            light: self.pins.light.is_some(),
        }
    }

    fn dot_um(&self) -> u32 {
        let diagonal = f64::from(self.width).hypot(f64::from(self.height));
        (self.inches * 25_400.0 / diagonal).round() as u32
    }

    /// A sixth of the shorter side, so two thirds of the width and of the height stay. None where Home
    /// would then have no room for the square code: nobody could sign in and take the margins back.
    fn most_margin(&self) -> u32 {
        let shorter = self.width.min(self.height);
        if shorter < SMALLEST_WITH_MAT {
            return 0;
        }
        shorter * self.dot_um() / 6000
    }

    /// The colours for photos: as measured, or pure if nobody has measured them.
    pub fn colors(&self) -> &[[u8; 3]] {
        match self.measured.is_empty() {
            true => self.palette.colors(),
            false => &self.measured,
        }
    }

    /// `frame` is as someone sees it in front of a panel that hangs as the maker shows it. Without
    /// a fast mode everything is normal.
    pub fn plan(&self, frame: &Frame, fast: bool) -> Result<Plan, String> {
        let Refresh {
            normal, fast: own, ..
        } = &self.refresh;
        self.plan_mode(own.as_ref().filter(|_| fast).unwrap_or(normal), None, frame)
    }

    /// Changes only what differs from `old`, which the panel shows now.
    pub fn partial_plan(&self, old: &Frame, new: &Frame) -> Result<Plan, String> {
        let mode = self.refresh.partial.as_ref();
        let mode = mode.ok_or_else(|| format!("{} has no partial refresh", self.name))?;
        self.plan_mode(mode, Some(old), new)
    }

    fn plan_mode(&self, mode: &Mode, old: Option<&Frame>, new: &Frame) -> Result<Plan, String> {
        old.map_or(Ok(()), |old| self.check_frame(old))?;
        self.check_frame(new)?;
        let new = new.turned(self.turn);
        let old = old.map(|old| old.turned(self.turn));
        let limit = Duration::from_secs(self.refresh.limit_s);
        let ops = |steps: &[Step]| {
            let ops = steps.iter().map(|step| step.op(old.as_ref(), &new, limit));
            ops.collect()
        };
        Ok(Plan {
            start: ops(&mode.start),
            powered: ops(&mode.powered),
            closing: ops(&self.refresh.closing),
        })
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

    /// Checks what concerns more than one value.
    fn check(&self) -> Result<(), String> {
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
        if !(1.0..100.0).contains(&self.inches) {
            return Err("`inches`: the diagonal of the picture".to_owned());
        }
        self.pins.check()?;
        let Refresh {
            normal,
            fast,
            partial,
            closing,
            ..
        } = &self.refresh;
        for mode in [normal].into_iter().chain(fast).chain(partial) {
            if !is_time(mode.seconds) {
                return Err("a refresh takes some time".to_owned());
            }
            self.check_steps(mode, closing)?;
        }
        Ok(())
    }
}

impl Pins {
    fn check(&self) -> Result<(), String> {
        let mut pins = HashSet::new();
        let mut names = HashSet::new();
        let wires = [self.cs, self.dc, self.reset, self.busy];
        let others = [self.second_cs, self.power, self.light]
            .into_iter()
            .flatten();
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

fn is_time(seconds: f64) -> bool {
    Duration::try_from_secs_f64(seconds).is_ok_and(|time| !time.is_zero())
}

/// The number of the panel in the EEPROM of an Inky board: seven bytes of width, height, colour,
/// board and panel, then the time of writing. None if the EEPROM is empty.
pub fn eeprom_number(bytes: &[u8; 29]) -> Option<u8> {
    Some(bytes[6]).filter(|number| !matches!(number, 0 | 0xff))
}
