//! `inkberry panel test`: its card, and the way of the card onto a panel that is not there.

#[path = "common/panel.rs"]
#[expect(dead_code, reason = "nothing writes a log here")]
mod panel;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use inkberry::board::{Bench, card, draw_card};
use inkberry::display::png;
use inkberry::job::run_job;
use inkberry::run::Message;
use inkberry_core::image::Frame;
use inkberry_core::panel::known;
use panel::{Refresh, Seen, commands, is_closed, wires};

const PROGRAM: &str = env!("CARGO_BIN_EXE_inkberry");
const LIMIT: Duration = Duration::from_secs(20);
/// The place of black in every palette.
const BLACK: u8 = 0;

fn bench(refresh: Refresh, see: Sender<Seen>) -> Bench {
    let light = see.clone();
    Bench {
        description: known()[0].clone(),
        wires: wires(refresh, see),
        light: Some(Box::new(move |on| drop(light.send(Seen::Light(on))))),
        program: PathBuf::from(PROGRAM),
    }
}

/// Draws the card on a panel like this. Gives the report, and what the panel has seen.
fn draw(
    refresh: Refresh,
    fast: bool,
    messages: &Receiver<Message>,
) -> (Result<String, String>, Vec<Seen>) {
    let (see, seen) = channel();
    let report = draw_card(bench(refresh, see), fast, messages);
    (report, seen.try_iter().collect())
}

#[test]
fn the_card_is_drawn() {
    let pictures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
    fs::create_dir_all(&pictures).unwrap();
    for description in known() {
        for mode in ["normal", "fast", "partial"] {
            let request = card(description, mode);
            let (reply, pixels) = run_job(Path::new(PROGRAM), &request).unwrap();
            assert_eq!(reply.problems, [""; 0], "{}", description.id);
            let (width, height) = (description.width, description.height);
            assert_eq!((reply.width, reply.height), (width, height));
            let frame = Frame {
                width,
                height,
                palette: description.palette,
                pixels,
            };
            let name = format!("test-card-{}-{mode}.png", description.id);
            fs::write(pictures.join(name), png(&frame)).unwrap();

            let at = |x: u32, y: u32| frame.pixels[(y * width + x) as usize];
            let (right, bottom) = (width - 1, height - 1);
            for (x, y) in [(0, 0), (right, 0), (0, bottom), (right, bottom)] {
                assert_eq!(at(x, y), BLACK, "{x}, {y}");
            }
            for color in 0..description.palette.colors().len() {
                let count = frame
                    .pixels
                    .iter()
                    .filter(|&&pixel| usize::from(pixel) == color);
                let least = 1000.min(frame.pixels.len() / 50);
                let id = &description.id;
                assert!(count.count() > least, "{id}: no field of colour {color}");
            }
        }
    }
}

#[test]
fn the_card_reaches_the_panel() {
    for (fast, mode, value) in [(false, "normal", 0x08), (true, "fast", 0x07)] {
        let (report, seen) = draw(Refresh::Short, fast, &channel().1);
        let report = report.unwrap();
        assert!(report.starts_with("picture 0."), "{report}");
        for part in [" s, sent 0.", " s, refreshed 0.", &format!(" s, {mode}")] {
            assert!(report.contains(part), "{report}");
        }
        assert!(seen.contains(&Seen::Sent(0x30, vec![value])));
        assert!(is_closed(&seen));
        let ends = [seen.first(), seen.last()].map(Option::unwrap);
        assert_eq!(ends, [&Seen::Light(true), &Seen::Light(false)]);
    }
}

#[test]
fn a_stuck_panel_is_reported() {
    let (report, seen) = draw(Refresh::Stuck, false, &channel().1);
    assert_eq!(report.unwrap_err(), "the panel was still busy after 40 s");
    assert!(is_closed(&seen));
    assert_eq!(seen.last(), Some(&Seen::Light(false)));
}

#[test]
fn a_stop_before_the_refresh_prevents_it() {
    let (sender, messages) = channel();
    sender.send(Message::Stop).unwrap();
    let (report, seen) = draw(Refresh::Short, false, &messages);
    assert_eq!(report.unwrap_err(), "stopped before the refresh");
    assert!(commands(&seen).is_empty());
    assert_eq!(seen.last(), Some(&Seen::Light(false)));
}

#[test]
fn a_stop_during_the_refresh_waits_for_its_end() {
    let (sender, messages) = channel();
    let (see, seen) = channel();
    let drawing = thread::spawn(move || draw_card(bench(Refresh::Long, see), false, &messages));
    let is_refresh = |seen: &Seen| matches!(seen, Seen::Sent(0x12, _));
    let mut all = Vec::new();
    while !all.last().is_some_and(is_refresh) {
        all.push(seen.recv_timeout(LIMIT).unwrap());
    }
    sender.send(Message::Stop).unwrap();
    drawing.join().unwrap().unwrap();
    all.extend(seen);
    assert!(is_closed(&all));
    assert_eq!(all.last(), Some(&Seen::Light(false)));
}
