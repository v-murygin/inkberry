//! Controllers for Spectra 6 panels with one chip select.
//!
//! The order of the operations and the waits are those of Pimoroni's inky 2.8.0,
//! inky/inky_e673.py (MIT); `tests/traces/` holds what it sends.

use std::time::Duration;

use super::{Commands, Op, Plan, REFRESHED, send};

const PICTURE: u8 = 0x10;
const POWER_ON: u8 = 0x04;
const REFRESH: u8 = 0x12;
const POWER_OFF: u8 = 0x02;

/// Pimoroni goes on after 0.3 s even if the panel is still busy.
const READY: Op = Op::Ready {
    quiet: Duration::from_millis(300),
    limit: Duration::from_secs(5),
};

/// The panel's own numbers for the colours of the palette.
const NATIVE: [u8; 6] = [0, 1, 2, 3, 5, 6];

pub(super) fn plan(commands: &Commands, pixels: &[u8]) -> Plan {
    let [low, high] = commands.reset_ms.map(Duration::from_millis);
    let mut start = vec![Op::Reset { low, high }, READY];
    if commands.settle_ms > 0 {
        start.push(Op::Pause(Duration::from_millis(commands.settle_ms)));
    }
    start.extend(commands.start.iter().map(|command| send(command)));
    start.push(Op::Send {
        command: PICTURE,
        data: pack(pixels),
    });

    let mut powered = vec![send(&[POWER_ON]), READY];
    powered.extend(commands.before_refresh.iter().map(|command| send(command)));
    powered.extend([send(&[REFRESH, 0]), REFRESHED]);

    let mut closing = vec![send(&[POWER_OFF, 0]), READY];
    let after = commands.after.iter();
    closing.extend(after.flat_map(|command| [send(command), READY]));
    closing.extend(commands.sleep.iter().map(|command| send(command)));

    Plan {
        start,
        powered,
        closing,
    }
}

/// Two pixels in a byte, the left one in the upper half.
fn pack(pixels: &[u8]) -> Vec<u8> {
    let native = |pixel: u8| NATIVE[usize::from(pixel)];
    let (pairs, _) = pixels.as_chunks::<2>();
    pairs
        .iter()
        .map(|&[left, right]| native(left) << 4 | native(right))
        .collect()
}
