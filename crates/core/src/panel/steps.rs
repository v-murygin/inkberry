//! The steps in the files of `panels/`: what they become on the wires, and the rules for the high
//! voltage, which must never stay on.

use std::mem;
use std::time::Duration;

use serde::Deserialize;

use super::{Chips, Description, Family, Mode, Op};
use crate::image::Frame;

const REFRESH: u8 = 0x12;
const POWER_ON: u8 = 0x04;
const POWER_OFF: u8 = 0x02;
/// Switches on, refreshes and switches off, by its data.
const AUTO: [u8; 2] = [0x17, 0xA5];
/// What the next `ACTIVATE` does, one bit for each part.
const SEQUENCE: u8 = 0x22;
const ACTIVATE: u8 = 0x20;
/// The parts that switch the high voltage on and that show the picture.
const DANGEROUS: u8 = 0x40 | 0x04;
/// The parts that switch it and the clock off again. Otherwise the sleep does it.
const OFF: u8 = 0x02 | 0x01;
const SLEEP: u8 = 0x10;

const STAYS_ON: &str = "nothing switches the high voltage off";

/// Pimoroni goes on after 0.3 s even if the panel is still busy.
const READY: Op = Op::Ready {
    quiet: Duration::from_millis(300),
    limit: Duration::from_secs(5),
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "a step is a command such as [0x06, 0x17], \"ready\", \"refreshed\", or a table \
                 with `both`, `second`, `reset_ms`, `pause_ms` or `picture`"
)]
pub enum Step {
    /// A command and its data, for the first controller.
    Send(Vec<u8>),
    Wait(Wait),
    Both {
        both: Vec<u8>,
    },
    Second {
        second: Vec<u8>,
    },
    /// How long the reset is held, and the pause after it.
    Reset {
        reset_ms: [u64; 2],
    },
    Pause {
        pause_ms: u64,
    },
    Picture(Picture),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wait {
    Ready,
    Refreshed,
}

/// The picture, or what one ink does in it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    /// The command.
    pub picture: u8,
    #[serde(default)]
    pub to: Chips,
    /// For each pixel. The left one is in the highest bits of a byte.
    pub bits: u32,
    /// The panel's own numbers for the colours of the palette, in their order.
    pub values: Vec<u8>,
    /// The picture that the panel shows now, for a partial refresh.
    #[serde(default)]
    pub old: bool,
    /// The first column and the one after the last. Without them, all.
    pub columns: Option<[i32; 2]>,
    /// What stands in columns that the panel does not have.
    #[serde(default)]
    pub fill: u8,
    #[serde(default)]
    pub rows: Order,
}

/// The order of the rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    #[default]
    Down,
    Up,
    /// The first, the last, the second, the last but one, and so on.
    Ends,
}

impl Step {
    /// The frames are in the panel's own rows. `limit` is for the refresh.
    pub(super) fn op(&self, old: Option<&Frame>, new: &Frame, limit: Duration) -> Op {
        let send = |to, bytes: &[u8]| Op::Send {
            to,
            command: bytes[0], // `check_steps` has looked
            data: bytes[1..].to_vec(),
        };
        match self {
            Step::Send(bytes) => send(Chips::First, bytes),
            Step::Both { both } => send(Chips::Both, both),
            Step::Second { second } => send(Chips::Second, second),
            Step::Wait(Wait::Ready) => READY,
            Step::Wait(Wait::Refreshed) => Op::Refreshed { limit },
            Step::Reset { reset_ms } => {
                let [low, high] = reset_ms.map(Duration::from_millis);
                Op::Reset { low, high }
            }
            Step::Pause { pause_ms } => Op::Pause(Duration::from_millis(*pause_ms)),
            Step::Picture(picture) => Op::Send {
                to: picture.to,
                command: picture.picture,
                data: picture.pack(old.filter(|_| picture.old).unwrap_or(new)),
            },
        }
    }

    /// A command and its data. That of a picture is not known.
    fn bytes(&self) -> &[u8] {
        match self {
            Step::Send(bytes) | Step::Both { both: bytes } | Step::Second { second: bytes } => {
                bytes
            }
            Step::Picture(picture) => std::slice::from_ref(&picture.picture),
            Step::Wait(_) | Step::Reset { .. } | Step::Pause { .. } => &[],
        }
    }

    fn is(&self, command: u8) -> bool {
        self.bytes().first() == Some(&command)
    }

    fn is_same_command(&self, other: &Step) -> bool {
        !self.bytes().is_empty() && self.bytes().first() == other.bytes().first()
    }
}

impl Picture {
    fn pack(&self, frame: &Frame) -> Vec<u8> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let [first, end] = self.columns.unwrap_or([0, frame.width as i32]);
        let row = |y: usize| &frame.pixels[y * width..][..width];
        let value = |row: &[u8], x: i32| {
            let pixel = usize::try_from(x).ok().and_then(|x| row.get(x));
            pixel.map_or(self.fill, |&pixel| self.values[usize::from(pixel)])
        };
        let in_a_byte = 8 / self.bits as usize;
        let mut data = Vec::with_capacity((end - first) as usize / in_a_byte * height);
        for place in 0..height {
            let row = row(match self.rows {
                Order::Down => place,
                Order::Up => height - 1 - place,
                Order::Ends if place % 2 == 0 => place / 2,
                Order::Ends => height - 1 - place / 2,
            });
            data.extend((first..end).step_by(in_a_byte).map(|x| {
                let pixels = x..x + in_a_byte as i32;
                pixels.fold(0, |byte, x| byte << self.bits | value(row, x))
            }));
        }
        data
    }

    fn check(&self, colors: usize, width: i32) -> Result<(), String> {
        let name = format!("picture {:02x}", self.picture);
        if !matches!(self.bits, 1 | 2 | 4) {
            return Err(format!("{name}: a pixel has 1, 2 or 4 bits"));
        }
        if self.values.len() != colors {
            return Err(format!("{name}: the palette has {colors} colours"));
        }
        let highest = (1 << self.bits) - 1;
        if self
            .values
            .iter()
            .chain([&self.fill])
            .any(|&value| value > highest)
        {
            return Err(format!("{name}: a value has more than {} bits", self.bits));
        }
        let [first, end] = self.columns.unwrap_or([0, width]);
        if first >= end || first <= -width || end >= 2 * width {
            return Err(format!("{name}: no such columns"));
        }
        if (end - first) as u32 * self.bits % 8 != 0 {
            return Err(format!("{name}: a row does not fill its bytes"));
        }
        Ok(())
    }
}

impl Description {
    /// A file with a mistake must not leave a panel under its high voltage.
    pub(super) fn check_steps(&self, mode: &Mode, closing: &[Step]) -> Result<(), String> {
        let Mode { start, powered, .. } = mode;
        let width = self.turn.size(self.width, self.height).0 as i32;
        for step in start.iter().chain(powered).chain(closing) {
            let has_two = self.pins.second_cs.is_some();
            let to = match step {
                Step::Send(bytes) | Step::Both { both: bytes } | Step::Second { second: bytes }
                    if bytes.is_empty() =>
                {
                    return Err("an empty command".to_owned());
                }
                Step::Both { .. } => Chips::Both,
                Step::Second { .. } => Chips::Second,
                Step::Picture(picture) => {
                    picture.check(self.palette.colors().len(), width)?;
                    picture.to
                }
                _ => Chips::First,
            };
            if to != Chips::First && !has_two {
                return Err("a command for a second controller without `second_cs`".to_owned());
            }
        }
        let is_pause = |step: &&Step| matches!(step, Step::Pause { .. });
        let first = start.iter().find(|step| !is_pause(step));
        if !matches!(first, Some(Step::Reset { .. })) {
            return Err("`start` does not begin with a reset".to_owned());
        }
        let refreshed = |steps: &[Step]| {
            let is_wait = |step: &&Step| **step == Step::Wait(Wait::Refreshed);
            steps.iter().filter(is_wait).count()
        };
        if [refreshed(start), refreshed(powered), refreshed(closing)] != [0, 1, 0] {
            return Err("\"refreshed\" stands once, in `powered`".to_owned());
        }
        match self.family {
            Family::Uc => check_uc(start, powered, closing),
            Family::Ssd => check_ssd(start, powered, closing),
        }
    }
}

fn check_uc(start: &[Step], powered: &[Step], closing: &[Step]) -> Result<(), String> {
    let has = |steps: &[Step], commands: &[u8]| {
        let mut steps = steps.iter();
        steps.any(|step| commands.iter().any(|&command| step.is(command)))
    };
    if has(start, &[POWER_ON, REFRESH, AUTO[0]]) {
        return Err("`start` has the command 04, 12 or 17".to_owned());
    }
    if has(closing, &[POWER_ON, REFRESH, AUTO[0]]) {
        return Err("`closing` has the command 04, 12 or 17".to_owned());
    }
    // It switches off by itself.
    if powered.first().is_some_and(|step| step.bytes() == AUTO) {
        waits_first(closing)?;
        return is_followed(powered, 0);
    }
    if !powered.first().is_some_and(|step| step.is(POWER_ON)) {
        return Err("`powered` does not begin with the command 04 or 17 a5".to_owned());
    }
    let refresh = powered.iter().position(|step| step.is(REFRESH));
    is_followed(powered, refresh.ok_or("`powered` has no command 12")?)?;
    let Some(off) = closing.first().filter(|step| step.is(POWER_OFF)) else {
        return Err("`closing` does not begin with the command 02".to_owned());
    };
    // Each controller has a high voltage of its own.
    match mem::discriminant(off) == mem::discriminant(&powered[0]) {
        true => Ok(()),
        false => Err(STAYS_ON.to_owned()),
    }
}

fn check_ssd(start: &[Step], powered: &[Step], closing: &[Step]) -> Result<(), String> {
    // Some measure the temperature first, which needs no high voltage.
    let mut sequence = None;
    for step in start {
        if step.is(SEQUENCE) {
            sequence = step.bytes().get(1);
        }
        if step.is(ACTIVATE) && sequence.is_none_or(|parts| parts & DANGEROUS != 0) {
            return Err("`start` has a command 20 that refreshes".to_owned());
        }
    }
    if !powered.first().is_some_and(|step| step.is(ACTIVATE)) {
        return Err("`powered` does not begin with the command 20".to_owned());
    }
    is_followed(powered, 0)?;
    waits_first(closing)?;
    if closing.iter().any(|step| step.is(ACTIVATE)) {
        return Err("`closing` has the command 20".to_owned());
    }
    let switches_off = sequence.is_none_or(|parts| parts & OFF == OFF);
    if !switches_off && !closing.iter().any(|step| step.is(SLEEP)) {
        return Err(STAYS_ON.to_owned());
    }
    Ok(())
}

/// A panel that is still busy then is held in reset, because nothing else ends its refresh.
fn waits_first(closing: &[Step]) -> Result<(), String> {
    match closing.first() {
        Some(Step::Wait(Wait::Ready)) => Ok(()),
        _ => Err("`closing` does not begin with \"ready\"".to_owned()),
    }
}

/// Nothing but FF, which ends the data of the oldest controllers, comes between a refresh and the
/// wait for it. A command to a busy panel may do harm.
fn is_followed(powered: &[Step], refresh: usize) -> Result<(), String> {
    let mut after = powered[refresh + 1..].iter().filter(|step| !step.is(0xFF));
    if after.next() != Some(&Step::Wait(Wait::Refreshed)) {
        return Err("\"refreshed\" does not follow the refresh".to_owned());
    }
    if after.any(|step| powered[0].is_same_command(step) || powered[refresh].is_same_command(step))
    {
        return Err("a second refresh in `powered`".to_owned());
    }
    Ok(())
}
