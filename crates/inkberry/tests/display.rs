//! How a plan is carried out on a panel that may be broken. The clock is the sum of the pauses.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use inkberry::display::{Absent, Display, Times, Wall, Wires, carry_out, hurried};
use inkberry_core::image::{Frame, Palette};
use inkberry_core::panel::{Chips, Op, Plan, known};
use inkberry_core::settings::Turn;

/// What BUSY says so many milliseconds after the last command, which is none after a reset.
type Busy = fn(Option<u8>, u128) -> Result<bool, String>;

struct Panel {
    now: Duration,
    busy: Busy,
    /// The command that cannot be sent.
    broken: Option<u8>,
    last: (Option<u8>, Duration),
    /// When the panel was put into reset, and let go.
    resets: Vec<(bool, Duration)>,
    sent: Vec<(u8, Duration)>,
    failed: Option<Duration>,
}

type Shared = Arc<Mutex<Panel>>;

fn panel(busy: Busy, broken: Option<u8>) -> Shared {
    Arc::new(Mutex::new(Panel {
        now: Duration::ZERO,
        busy,
        broken,
        last: (None, Duration::ZERO),
        resets: Vec::new(),
        sent: Vec::new(),
        failed: None,
    }))
}

fn wires(panel: &Shared) -> Wires {
    let [reset, send, busy, sleep] = std::array::from_fn(|_| panel.clone());
    Wires {
        reset: Box::new(move |held| {
            let mut panel = reset.lock().unwrap();
            let now = panel.now;
            panel.last = (None, now);
            panel.resets.push((held, now));
            Ok(())
        }),
        send: Box::new(move |_, command, _| {
            let mut panel = send.lock().unwrap();
            if panel.broken == Some(command) {
                panel.failed = Some(panel.now);
                return Err(format!("{command:02x} was not sent"));
            }
            let now = panel.now;
            panel.last = (Some(command), now);
            panel.sent.push((command, now));
            Ok(())
        }),
        busy: Box::new(move || {
            let panel = busy.lock().unwrap();
            let (command, since) = panel.last;
            (panel.busy)(command, (panel.now - since).as_millis())
        }),
        sleep: Box::new(move |time| sleep.lock().unwrap().now += time),
    }
}

/// A short plan in the shape of the one for Spectra 6.
fn plan() -> Plan {
    let ms = Duration::from_millis;
    let send = |command, data: &[u8]| Op::Send {
        to: Chips::First,
        command,
        data: data.to_vec(),
    };
    let ready = || Op::Ready {
        quiet: ms(300),
        limit: ms(5000),
    };
    let reset = Op::Reset {
        low: ms(30),
        high: ms(30),
    };
    let refreshed = Op::Refreshed { limit: ms(40_000) };
    Plan {
        start: vec![reset, ready(), send(0xaa, &[0x49]), send(0x10, &[0x11; 4])],
        powered: vec![
            send(0x04, &[]),
            ready(),
            send(0x06, &[0x6f]),
            send(0x12, &[0]),
            refreshed,
        ],
        closing: vec![send(0x02, &[0]), ready(), send(0x00, &[0x4f]), ready()],
    }
}

fn run(panel: &Shared) -> Result<Times, String> {
    carry_out(&plan(), &mut wires(panel))
}

fn sent(panel: &Shared) -> Vec<u8> {
    let panel = panel.lock().unwrap();
    panel.sent.iter().map(|(command, _)| *command).collect()
}

/// When the command was sent.
fn time_of(panel: &Shared, command: u8) -> Duration {
    let panel = panel.lock().unwrap();
    let found = panel.sent.iter().find(|(sent, _)| *sent == command);
    found.expect("the command was sent").1
}

/// Refreshes until `end`, in milliseconds.
fn refreshes(command: Option<u8>, since: u128, end: u128) -> Result<bool, String> {
    Ok(match command {
        Some(0x04 | 0x02) => since < 100,
        Some(0x12) => (50..end).contains(&since),
        _ => false,
    })
}

fn good(command: Option<u8>, since: u128) -> Result<bool, String> {
    refreshes(command, since, 19_000)
}

fn slow(command: Option<u8>, since: u128) -> Result<bool, String> {
    refreshes(command, since, 39_000)
}

fn silent(command: Option<u8>, since: u128) -> Result<bool, String> {
    refreshes(command, since, 0)
}

fn stuck(command: Option<u8>, since: u128) -> Result<bool, String> {
    refreshes(command, since, u128::MAX)
}

/// Takes its time to say that it refreshes.
fn late(command: Option<u8>, since: u128) -> Result<bool, String> {
    match command {
        Some(0x12) => Ok((900..19_000).contains(&since)),
        _ => good(command, since),
    }
}

/// Stays busy after the power has been switched off.
fn stuck_at_the_end(command: Option<u8>, since: u128) -> Result<bool, String> {
    match command {
        Some(0x02) => Ok(true),
        _ => good(command, since),
    }
}

/// Refreshes for 30 s, and then BUSY cannot be read.
fn lost(command: Option<u8>, since: u128) -> Result<bool, String> {
    match command {
        Some(0x12) if since >= 30_000 => Err("BUSY cannot be read".to_owned()),
        _ => stuck(command, since),
    }
}

fn unreadable(command: Option<u8>, since: u128) -> Result<bool, String> {
    match command {
        Some(0x12 | 0x02) => Err("BUSY cannot be read".to_owned()),
        _ => good(command, since),
    }
}

const ALL: [u8; 7] = [0xaa, 0x10, 0x04, 0x06, 0x12, 0x02, 0x00];

#[test]
fn a_good_refresh() {
    let panel = panel(good, None);
    run(&panel).unwrap();
    assert_eq!(sent(&panel), ALL);
    let refresh = time_of(&panel, 0x02) - time_of(&panel, 0x12);
    let expected = Duration::from_millis(19_000)..=Duration::from_millis(19_100);
    assert!(expected.contains(&refresh), "{refresh:?}");
}

#[test]
fn the_reset_comes_first_and_ends() {
    let panel = panel(good, None);
    run(&panel).unwrap();
    let [start, held] = [0, 30].map(Duration::from_millis);
    assert_eq!(panel.lock().unwrap().resets, [(true, start), (false, held)]);
    let quiet = Duration::from_millis(300);
    assert!(time_of(&panel, 0xaa) >= 2 * held + quiet);
}

#[test]
fn a_slow_refresh_is_waited_for() {
    for (busy, end) in [(slow as Busy, 39_000), (late, 19_000)] {
        let panel = panel(busy, None);
        run(&panel).unwrap();
        assert_eq!(sent(&panel), ALL);
        let refresh = time_of(&panel, 0x02) - time_of(&panel, 0x12);
        assert!(refresh >= Duration::from_millis(end), "{refresh:?}");
    }
}

#[test]
fn the_power_goes_off_whatever_happens() {
    let limit = Duration::from_secs(40);
    let a_little_more = limit + Duration::from_millis(100);
    for busy in [silent, stuck, lost, unreadable] as [Busy; 4] {
        let panel = panel(busy, None);
        run(&panel).unwrap_err();
        assert_eq!(sent(&panel), ALL);
        let wait = time_of(&panel, 0x02) - time_of(&panel, 0x12);
        assert!((limit..=a_little_more).contains(&wait), "{wait:?}");
    }
    // Broken from the first command with power on: no refresh is asked for.
    for busy in [
        |command, _| Ok(command == Some(0x04)),
        |command, _| match command {
            Some(0x04) => Err("BUSY cannot be read".to_owned()),
            _ => Ok(false),
        },
    ] as [Busy; 2]
    {
        let panel = panel(busy, None);
        run(&panel).unwrap_err();
        assert_eq!(sent(&panel), [0xaa, 0x10, 0x04, 0x02, 0x00]);
        assert!(time_of(&panel, 0x02) - time_of(&panel, 0x04) >= limit);
    }
    for (broken, expected) in [
        (0x04, &[0xaa, 0x10, 0x02, 0x00][..]),
        (0x06, &[0xaa, 0x10, 0x04, 0x02, 0x00]),
        (0x12, &[0xaa, 0x10, 0x04, 0x06, 0x02, 0x00]),
    ] {
        let panel = panel(good, Some(broken));
        let error = run(&panel).unwrap_err();
        assert_eq!(error, format!("{broken:02x} was not sent"));
        assert_eq!(sent(&panel), expected);
        let failed = panel.lock().unwrap().failed.unwrap();
        let wait = time_of(&panel, 0x02) - failed;
        assert!(wait >= limit, "{broken:02x}: {wait:?}");
    }
}

#[test]
fn the_error_says_what_happened() {
    let never = "the panel never said that it was refreshing";
    let still = "the panel was still busy after 40 s";
    for (busy, broken, expected) in [
        (silent as Busy, None, never),
        (stuck, None, still),
        (unreadable, None, "BUSY cannot be read"),
        (silent, Some(0x02), never),
        (stuck, Some(0x02), still),
    ] {
        assert_eq!(run(&panel(busy, broken)).unwrap_err(), expected);
    }
}

#[test]
fn nothing_is_sent_to_a_dead_panel() {
    let panel = panel(|_, _| Ok(true), None);
    let error = run(&panel).unwrap_err();
    assert_eq!(error, "the panel was still busy after 5 s");
    assert!(sent(&panel).is_empty());
    let now = panel.lock().unwrap().now;
    assert!(now < Duration::from_millis(5100), "{now:?}");
}

#[test]
fn a_failure_before_the_power_ends_at_once() {
    let panel = panel(good, Some(0x10));
    assert_eq!(run(&panel).unwrap_err(), "10 was not sent");
    assert_eq!(sent(&panel), [0xaa]);
    let panel = panel.lock().unwrap();
    assert_eq!(panel.failed, Some(panel.now));
}

#[test]
fn closing_goes_on_after_a_failure() {
    let panel = panel(good, Some(0x02));
    assert_eq!(run(&panel).unwrap_err(), "02 was not sent");
    assert_eq!(sent(&panel), [0xaa, 0x10, 0x04, 0x06, 0x12, 0x00]);
}

#[test]
fn a_panel_that_may_still_have_its_power_is_held_in_reset() {
    for (busy, broken, held) in [
        (good as Busy, Some(0x02), true),
        (stuck_at_the_end, None, true),
        (silent, None, false),
    ] {
        let panel = panel(busy, broken);
        run(&panel).unwrap_err();
        let panel = panel.lock().unwrap();
        assert_eq!(panel.resets.last().unwrap().0, held);
    }
}

#[test]
fn a_panel_that_cannot_be_heard_gets_its_pauses() {
    let panel = panel(unreadable, None);
    run(&panel).unwrap_err();
    assert!(time_of(&panel, 0x00) - time_of(&panel, 0x02) >= Duration::from_millis(300));
}

#[test]
fn the_next_picture_starts_afresh() {
    let panel = panel(silent, None);
    let mut wires = wires(&panel);
    carry_out(&plan(), &mut wires).unwrap_err();
    panel.lock().unwrap().busy = good;
    panel.lock().unwrap().sent.clear();
    carry_out(&plan(), &mut wires).unwrap();
    assert_eq!(sent(&panel), ALL);
    assert_eq!(panel.lock().unwrap().resets.len(), 4);
}

#[test]
fn the_times_are_real() {
    let panel = panel(good, None);
    let mut wires = wires(&panel);
    let mut send = wires.send;
    let pause = Duration::from_millis(20);
    wires.send = Box::new(move |to, command, data| {
        if command == 0x10 {
            std::thread::sleep(pause);
        }
        send(to, command, data)
    });
    let start = std::time::Instant::now();
    let times = carry_out(&plan(), &mut wires).unwrap();
    assert!(times.sending >= pause, "{times:?}");
    assert!(times.sending + times.refreshing <= start.elapsed());
}

#[test]
fn a_wall_shows_what_its_viewer_sees() {
    let mut description = known()[0].clone();
    (description.width, description.height) = (4, 2);
    let panel = panel(good, None);
    let mut wires = wires(&panel);
    let mut send = wires.send;
    let pictures = Arc::new(Mutex::new(Vec::new()));
    let sent = pictures.clone();
    wires.send = Box::new(move |to, command, data| {
        if command == 0x10 {
            sent.lock().unwrap().push(data.to_vec());
        }
        send(to, command, data)
    });
    let mut wall = Wall { description, wires };
    let mut show = |width, height| {
        let frame = Frame {
            width,
            height,
            palette: Palette::Spectra6,
            pixels: vec![0, 1, 2, 3, 0, 1, 2, 3],
        };
        wall.show(&frame, Turn::Right, false)
    };
    show(2, 4).unwrap();
    show(4, 2).unwrap_err();
    // Its rows are the columns of the page, the right one first.
    assert_eq!(*pictures.lock().unwrap(), [[0x13, 0x13, 0x02, 0x02]]);
}

#[test]
fn a_panel_that_is_not_there_can_hurry() {
    let seconds = Duration::from_secs_f64;
    for real in known() {
        let panel = hurried(real.clone()).panel(Turn::None);
        assert_eq!(panel.normal, seconds(3.0), "{}", real.id);
        let fast = real.refresh.fast.as_ref().map(|_| seconds(1.5));
        assert_eq!(panel.fast, fast, "{}", real.id);
    }

    let panel = hurried(known()[0].clone()).panel(Turn::None);
    let frame = Frame {
        width: 1,
        height: 1,
        palette: Palette::Spectra6,
        pixels: vec![0],
    };
    let start = Instant::now();
    Absent { panel }.show(&frame, Turn::None, true).unwrap();
    assert!((1500..2500).contains(&start.elapsed().as_millis()));
}
