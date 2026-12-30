//! The light on the panel.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use inkberry_core::app::Blink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Light(bool),
    Blink(Blink),
}

/// How long the light changes for a blink, and the pause after it.
const BLINK: Duration = Duration::from_millis(150);

/// Ends when all senders are gone, with the light off. A new signal ends the blinks before it.
pub fn run(signals: Receiver<Signal>, mut set: impl FnMut(bool)) {
    let mut lit = false;
    let mut next = signals.recv().ok();
    while let Some(signal) = next {
        next = match signal {
            Signal::Light(on) => {
                lit = on;
                set(on);
                signals.recv().ok()
            }
            Signal::Blink(blink) => {
                let times = match blink {
                    Blink::Refused => 2,
                    Blink::Failed => 3,
                };
                blinks(times, lit, &signals, &mut set)
            }
        };
    }
    set(false);
}

/// Gives the next signal; none if there will be no more.
fn blinks(
    times: usize,
    lit: bool,
    signals: &Receiver<Signal>,
    set: &mut impl FnMut(bool),
) -> Option<Signal> {
    for on in [!lit, lit].repeat(times) {
        set(on);
        match signals.recv_timeout(BLINK) {
            Ok(signal) => return Some(signal),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    signals.recv().ok()
}
