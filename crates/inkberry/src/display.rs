//! What shows pictures: a panel, or a page that stands for one.

use std::thread::sleep;
use std::time::{Duration, Instant};

use inkberry_core::image::Frame;
use inkberry_core::panel::{Chips, Description, Op, Panel, Plan};
use inkberry_core::settings::Turn;
use takumi::prelude::{Bitmap, OutputFormat};

pub trait Display: Send {
    /// Returns when the refresh is over.
    /// `turn`: how the panel hung when the picture was made for it.
    fn show(&mut self, frame: &Frame, turn: Turn, fast: bool) -> Result<(), String>;
}

/// The picture as a PNG file. It must have pixels.
pub fn png(frame: &Frame) -> Vec<u8> {
    let bitmap = Bitmap::from_raw(frame.width, frame.height, frame.rgba())
        .expect("a frame has a pixel for every place");
    let mut png = Vec::new();
    takumi::write_image(&bitmap, &mut png, OutputFormat::Png).expect("memory takes every picture");
    png
}

/// Takes a command and its data, and which controllers they are for.
pub type SendCommand = Box<dyn FnMut(Chips, u8, &[u8]) -> Result<(), String> + Send>;

/// The wires to a panel. Functions instead of a third trait, so that tests can fake BUSY.
pub struct Wires {
    /// True: held in reset.
    pub reset: Box<dyn FnMut(bool) -> Result<(), String> + Send>,
    pub send: SendCommand,
    /// True: busy, whatever level of the wire that is.
    pub busy: Box<dyn FnMut() -> Result<bool, String> + Send>,
    pub sleep: Box<dyn FnMut(Duration) + Send>,
}

/// A real panel. It takes pictures as its viewer sees them.
pub struct Wall {
    pub description: Description,
    pub wires: Wires,
}

impl Display for Wall {
    fn show(&mut self, frame: &Frame, turn: Turn, fast: bool) -> Result<(), String> {
        let plan = self.description.plan(&frame.turned(turn), fast)?;
        carry_out(&plan, &mut self.wires).map(drop)
    }
}

/// A panel that is not there. It takes the time that `panel` says.
pub struct Absent {
    pub panel: Panel,
}

impl Display for Absent {
    fn show(&mut self, _: &Frame, _: Turn, fast: bool) -> Result<(), String> {
        let fast = self.panel.fast.filter(|_| fast);
        sleep(fast.unwrap_or(self.panel.normal));
        Ok(())
    }
}

/// Stands for a real panel that is missing.
pub struct Unplugged;

/// What `Unplugged` says to every picture.
pub const UNPLUGGED: &str = "it is missing";

impl Display for Unplugged {
    fn show(&mut self, _: &Frame, _: Turn, _: bool) -> Result<(), String> {
        Err(UNPLUGGED.to_owned())
    }
}

/// With times that show a refresh, but do not make someone wait who only looks at a page.
pub fn hurried(mut description: Description) -> Description {
    description.refresh.normal.seconds = 3.0;
    if let Some(fast) = &mut description.refresh.fast {
        fast.seconds = 1.5;
    }
    description
}

/// How long the parts of a refresh really took.
#[derive(Clone, Copy, Debug, Default)]
pub struct Times {
    /// Until the panel begins to refresh.
    pub sending: Duration,
    pub refreshing: Duration,
}

/// How often BUSY is read.
const POLL: Duration = Duration::from_millis(10);
/// How long a panel may take to say that it refreshes.
const BEGIN: Duration = Duration::from_secs(1);

/// The first failure is the error. Before the high voltage is on, it ends everything; later the
/// panel still gets its time for a refresh that may have begun, and then the closing operations.
pub fn carry_out(plan: &Plan, wires: &mut Wires) -> Result<Times, String> {
    let mut run = Run {
        wires,
        start: Instant::now(),
        times: Times::default(),
        is_stuck: false,
    };
    for op in &plan.start {
        run.step(op)?;
    }
    let mut result = Ok(());
    for op in &plan.powered {
        if result.is_ok() || !matches!(op, Op::Send { .. }) {
            result = result.and(run.step(op));
        }
    }
    let mut closed = Ok(());
    for op in &plan.closing {
        closed = closed.and(run.step(op));
    }
    if closed.is_err() || run.is_stuck {
        // The high voltage may still be on. A controller held in reset switches it off, by the
        // datasheet of the UC8179. The reset for the next picture ends this one.
        let _ = (run.wires.reset)(true); // there is an error to tell already
    }
    result.and(closed).map(|()| run.times)
}

struct Run<'a> {
    wires: &'a mut Wires,
    start: Instant,
    times: Times,
    /// Whether it was still busy at the end of the last wait.
    is_stuck: bool,
}

/// What BUSY said while someone waited for the panel.
enum Heard {
    Nothing,
    Ready,
    /// To the limit.
    StillBusy,
    Unreadable(String),
}

impl Run<'_> {
    fn step(&mut self, op: &Op) -> Result<(), String> {
        match op {
            Op::Reset { low, high } => {
                (self.wires.reset)(true)?;
                (self.wires.sleep)(*low);
                (self.wires.reset)(false)?;
                (self.wires.sleep)(*high);
                Ok(())
            }
            Op::Send { to, command, data } => (self.wires.send)(*to, *command, data),
            Op::Pause(time) => {
                (self.wires.sleep)(*time);
                Ok(())
            }
            Op::Ready { quiet, limit } => self.ready(*quiet, *limit),
            Op::Refreshed { limit } => {
                self.times.sending = self.start.elapsed();
                let result = self.refreshed(*limit);
                self.times.refreshing = self.start.elapsed() - self.times.sending;
                result
            }
        }
    }

    fn ready(&mut self, quiet: Duration, limit: Duration) -> Result<(), String> {
        match self.listen(quiet, limit).0 {
            Heard::Nothing | Heard::Ready => Ok(()),
            Heard::StillBusy => Err(still_busy(limit)),
            Heard::Unreadable(error) => {
                (self.wires.sleep)(quiet);
                Err(error)
            }
        }
    }

    /// Without a word from the panel, a refresh may have begun all the same.
    fn refreshed(&mut self, limit: Duration) -> Result<(), String> {
        let (heard, waited) = self.listen(BEGIN, limit);
        let error = match heard {
            Heard::Ready => return Ok(()),
            Heard::StillBusy => return Err(still_busy(limit)),
            Heard::Nothing => "the panel never said that it was refreshing".to_owned(),
            Heard::Unreadable(error) => error,
        };
        (self.wires.sleep)(limit.saturating_sub(waited));
        Err(error)
    }

    /// Until the panel has been busy and is ready, or has said nothing for as long as `quiet`.
    /// Also gives the time that this took.
    fn listen(&mut self, quiet: Duration, limit: Duration) -> (Heard, Duration) {
        self.is_stuck = false;
        let mut waited = Duration::ZERO;
        let mut was_busy = false;
        loop {
            match (self.wires.busy)() {
                Err(error) => return (Heard::Unreadable(error), waited),
                Ok(true) if waited >= limit => {
                    self.is_stuck = true;
                    return (Heard::StillBusy, waited);
                }
                Ok(true) => was_busy = true,
                Ok(false) if was_busy => return (Heard::Ready, waited),
                Ok(false) if waited >= quiet => return (Heard::Nothing, waited),
                Ok(false) => {}
            }
            (self.wires.sleep)(POLL);
            waited += POLL;
        }
    }
}

fn still_busy(limit: Duration) -> String {
    format!("the panel was still busy after {} s", limit.as_secs())
}
