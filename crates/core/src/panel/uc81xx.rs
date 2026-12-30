//! Controllers for black and white panels whose commands are those of the UC81xx.
//!
//! The order of the operations and the waits are those of Waveshare's epd7in5_V2.py, revision
//! d28b3c4cfc78eef1c6cd6e6e3013654e449d2864 of github.com/waveshareteam/e-Paper (text of the MIT
//! licence in the file); `tests/traces/` holds what it sends.

use std::time::Duration;

use super::{Commands, Op, Plan, REFRESHED, send};

/// In a partial refresh, the picture that the panel shows now.
const FIRST: u8 = 0x10;
const SECOND: u8 = 0x13;
const POWER_ON: u8 = 0x04;
const REFRESH: u8 = 0x12;
/// Lets the border float, which the driver does before it switches off.
const BORDER: [u8; 2] = [0x50, 0xF7];
const POWER_OFF: u8 = 0x02;

const READY: Op = Op::Ready {
    quiet: Duration::from_millis(100),
    limit: Duration::from_secs(5),
};
/// After every wait.
const PAUSE: Op = Op::Pause(Duration::from_millis(20));

/// With the picture that the panel shows now, `old`, only what differs from it changes.
pub(super) fn plan(commands: &Commands, old: Option<&[u8]>, pixels: &[u8]) -> Plan {
    let [low, high] = commands.reset_ms.map(Duration::from_millis);
    let mut start = vec![Op::Reset { low, high }];
    start.extend(commands.start.iter().map(|command| send(command)));

    let new = pack(pixels);
    let (first, second) = match old {
        Some(old) => (pack(old), new),
        // As if every pixel had been the other colour: all of them move.
        None => {
            let other = new.iter().map(|byte| !byte).collect();
            (new, other)
        }
    };
    let mut powered = vec![send(&[POWER_ON]), READY, PAUSE];
    powered.extend(commands.before_refresh.iter().map(|command| send(command)));
    let picture = |command, data| Op::Send { command, data };
    powered.extend([picture(FIRST, first), picture(SECOND, second)]);
    powered.extend([send(&[REFRESH]), REFRESHED, PAUSE, send(&BORDER)]);

    let mut closing = vec![send(&[POWER_OFF]), READY, PAUSE];
    let last = commands.after.iter().chain(&commands.sleep);
    closing.extend(last.map(|command| send(command)));

    Plan {
        start,
        powered,
        closing,
    }
}

/// Eight pixels in a byte, the left one in the highest bit, 1 for white.
fn pack(pixels: &[u8]) -> Vec<u8> {
    let (bytes, _) = pixels.as_chunks::<8>();
    let pack = |byte: &[u8; 8]| byte.iter().fold(0, |bits, pixel| bits << 1 | pixel);
    bytes.iter().map(pack).collect()
}
