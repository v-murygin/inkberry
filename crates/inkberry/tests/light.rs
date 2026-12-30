//! The light on the panel, in real time.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use inkberry::light::{Signal, run};
use inkberry_core::app::Blink;

/// Longer than a part of a blink.
const DONE: Duration = Duration::from_millis(500);
const SOON: Duration = Duration::from_millis(50);

/// The sender for signals, and what the light is set to.
fn light() -> (Sender<Signal>, Receiver<bool>) {
    let (signals, receiver) = channel();
    let (set, changes) = channel();
    thread::spawn(move || run(receiver, |on| set.send(on).unwrap()));
    (signals, changes)
}

/// All changes until none comes for a while.
fn all(changes: &Receiver<bool>) -> Vec<bool> {
    let next = || changes.recv_timeout(DONE).ok();
    std::iter::from_fn(next).collect()
}

#[test]
fn the_light_follows_at_once() {
    let (signals, changes) = light();
    for on in [true, false] {
        signals.send(Signal::Light(on)).unwrap();
        assert_eq!(changes.recv_timeout(SOON), Ok(on));
    }
}

#[test]
fn blinks_leave_the_light_as_it_was() {
    for lit in [false, true] {
        for (blink, times) in [(Blink::Refused, 2), (Blink::Failed, 3)] {
            let (signals, changes) = light();
            signals.send(Signal::Light(lit)).unwrap();
            signals.send(Signal::Blink(blink)).unwrap();
            let mut expected = vec![lit];
            expected.extend([!lit, lit].repeat(times));
            assert_eq!(all(&changes), expected);
        }
    }
}

#[test]
fn a_press_interrupts_blinks() {
    let (signals, changes) = light();
    signals.send(Signal::Blink(Blink::Failed)).unwrap();
    assert_eq!(changes.recv_timeout(SOON), Ok(true));
    thread::sleep(Duration::from_millis(50));
    signals.send(Signal::Light(true)).unwrap();
    assert_eq!(changes.recv_timeout(SOON), Ok(true));
    assert!(all(&changes).is_empty(), "it stays lit");
}

#[test]
fn the_light_is_off_at_the_end() {
    for signal in [Signal::Light(true), Signal::Blink(Blink::Failed)] {
        let (signals, changes) = light();
        signals.send(signal).unwrap();
        assert_eq!(changes.recv_timeout(SOON), Ok(true));
        drop(signals);
        assert_eq!(changes.recv_timeout(SOON), Ok(false));
        assert!(changes.recv().is_err(), "it has ended");
    }
}
