//! A panel that is not there. Its clock is the sum of the pauses.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use inkberry::display::Wires;

/// What the panel, its light and the log have seen, in one order.
#[derive(Debug, PartialEq)]
pub enum Seen {
    Sent(u8, Vec<u8>),
    Light(bool),
    /// Without the time at its beginning.
    Log(String),
}

/// How long the panel is busy after the command 12, or 20 of the other family.
#[derive(Clone, Copy)]
pub enum Refresh {
    Short,
    /// Long enough in real time to do something meanwhile.
    Long,
    /// Never ends.
    Stuck,
}

struct Panel {
    now: Duration,
    busy_until: Duration,
}

pub fn wires(refresh: Refresh, seen: Sender<Seen>) -> Wires {
    let (busy, pace) = match refresh {
        Refresh::Short => (Duration::from_millis(100), Duration::ZERO),
        Refresh::Long => (Duration::from_secs(3), Duration::from_millis(1)),
        Refresh::Stuck => (Duration::MAX, Duration::ZERO),
    };
    let panel = Arc::new(Mutex::new(Panel {
        now: Duration::ZERO,
        busy_until: Duration::ZERO,
    }));
    let [reset, send, ready, sleep] = std::array::from_fn(|_| panel.clone());
    Wires {
        reset: Box::new(move |_| {
            reset.lock().unwrap().busy_until = Duration::ZERO;
            Ok(())
        }),
        send: Box::new(move |_, command, data| {
            if matches!(command, 0x12 | 0x20) {
                let mut panel = send.lock().unwrap();
                panel.busy_until = panel.now.saturating_add(busy);
            }
            let _ = seen.send(Seen::Sent(command, data.to_vec())); // the test may have ended
            Ok(())
        }),
        busy: Box::new(move || {
            let panel = ready.lock().unwrap();
            Ok(panel.now < panel.busy_until)
        }),
        sleep: Box::new(move |time| {
            sleep.lock().unwrap().now += time;
            thread::sleep(pace);
        }),
    }
}

/// The commands that were sent.
pub fn commands(seen: &[Seen]) -> Vec<u8> {
    let commands = seen.iter().filter_map(|seen| match seen {
        Seen::Sent(command, _) => Some(*command),
        _ => None,
    });
    commands.collect()
}

/// The last operations of every refresh.
pub fn is_closed(seen: &[Seen]) -> bool {
    commands(seen).ends_with(&[0x12, 0x02, 0x00])
}
