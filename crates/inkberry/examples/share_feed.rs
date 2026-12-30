//! Makes a small calendar for the tests out of a real one: some events with their dates and rules,
//! and nothing that anybody has written.
//!
//! It reads a file, so that the link of the calendar stands in no command:
//!
//! ```sh
//! cargo run -p inkberry --example share_feed -- calendar.ics > shared.ics
//! ```

use std::collections::{HashMap, HashSet};
use std::process::ExitCode;
use std::{env, fs};

use inkberry::fetch::ical::line::{Line, lines};
use inkberry::fetch::ical::windows;
use inkberry_core::i18n;

/// Of each kind of event.
const MOST: usize = 5;

/// The only words that may stay in a value.
const WORDS: [&str; 42] = [
    "FREQ",
    "SECONDLY",
    "MINUTELY",
    "HOURLY",
    "DAILY",
    "WEEKLY",
    "MONTHLY",
    "YEARLY",
    "UNTIL",
    "COUNT",
    "INTERVAL",
    "BYSECOND",
    "BYMINUTE",
    "BYHOUR",
    "BYDAY",
    "BYMONTHDAY",
    "BYYEARDAY",
    "BYWEEKNO",
    "BYMONTH",
    "BYSETPOS",
    "WKST",
    "MO",
    "TU",
    "WE",
    "TH",
    "FR",
    "SA",
    "SU",
    "T",
    "Z",
    "P",
    "PT",
    "DT",
    "D",
    "H",
    "M",
    "S",
    "W",
    "CONFIRMED",
    "TENTATIVE",
    "CANCELLED",
    "TRUE",
];

/// Of a time zone, and itself.
const PARTS: [&str; 3] = ["VTIMEZONE", "STANDARD", "DAYLIGHT"];

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let (Some(file), None) = (args.next(), args.next()) else {
        eprintln!("usage: share_feed <file>");
        return ExitCode::from(2);
    };
    match fs::read(&file) {
        Ok(feed) => {
            print!("{}", share(&feed));
            eprintln!(
                "Dates, times and rules are the real ones. Read everything before you share it."
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{file}: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The time zones and at most [`MOST`] events of each kind, with the lines that the reader uses.
pub fn share(feed: &[u8]) -> String {
    let mut names = Names::default();
    let mut shared = vec!["BEGIN:VCALENDAR".to_owned()];
    let mut events = Vec::new();
    let mut event = None;
    let mut parts = Vec::new(); // those around the line, the innermost last
    for line in lines(feed) {
        if line.is("BEGIN") {
            parts.push(line.value().into_owned());
            if line.value() == "VEVENT" {
                event = Some(Vec::new());
            }
        }
        match parts.last().map(String::as_str) {
            Some("VEVENT") => event.iter_mut().for_each(|lines| lines.push(line)),
            Some(part) if PARTS.contains(&part) => shared.extend(names.of_zone(line)),
            _ => {}
        }
        if line.is("END") {
            parts.pop();
            if line.value() == "VEVENT" {
                events.extend(event.take());
            }
        }
    }
    let chosen = choose(&events);
    let chosen = events
        .iter()
        .zip(chosen)
        .filter(|(_, is_chosen)| *is_chosen);
    for (number, (event, _)) in chosen.enumerate() {
        shared.push("BEGIN:VEVENT".to_owned());
        shared.push(format!("UID:{}", names.number(uid(event))));
        shared.push(format!("SUMMARY:Event {}", number + 1));
        shared.extend(event.iter().filter_map(|line| names.of_event(*line)));
        shared.push("END:VEVENT".to_owned());
    }
    shared.push("END:VCALENDAR".to_owned());
    shared.join("\r\n") + "\r\n"
}

/// Takes the first of each kind, and the series of a moved event before others.
fn choose(events: &[Vec<Line>]) -> Vec<bool> {
    let moved = events.iter().filter(|event| kind(event) == Some(0));
    let moved: HashSet<_> = moved.take(MOST).map(|event| uid(event)).collect();
    let mut order: Vec<_> = (0..events.len()).collect();
    order.sort_by_key(|&at| !moved.contains(&uid(&events[at])));
    let mut left = [MOST; 4];
    let mut chosen = vec![false; events.len()];
    for at in order {
        if let Some(kind) = kind(&events[at])
            && left[kind] > 0
        {
            left[kind] -= 1;
            chosen[at] = true;
        }
    }
    chosen
}

/// Moved, repeated, all day, or with a time zone of its own. None: an ordinary event.
fn kind(event: &[Line]) -> Option<usize> {
    let has = |name| event.iter().any(|line| line.is(name));
    let start = event.iter().find(|line| line.is("DTSTART"))?;
    let kinds = [
        has("RECURRENCE-ID"),
        has("RRULE") || has("RDATE"),
        !start.value().contains('T') || has("X-MICROSOFT-CDO-ALLDAYEVENT"),
        start.parameter("TZID").is_some(),
    ];
    kinds.into_iter().position(|is_so| is_so)
}

fn uid(event: &[Line]) -> String {
    let uid = event.iter().find(|line| line.is("UID"));
    uid.map_or_else(String::new, |line| line.value().into_owned())
}

/// Puts numbers in the place of names.
#[derive(Default)]
struct Names {
    numbers: HashMap<String, usize>,
}

impl Names {
    /// The same for the same name.
    fn number(&mut self, name: String) -> usize {
        let next = self.numbers.len() + 1;
        *self.numbers.entry(name).or_insert(next)
    }

    /// A name that everybody uses stays.
    fn zone(&mut self, name: &str) -> String {
        let name = name.replace('\\', ""); // as the reader does it
        if i18n::zone(&name).is_ok() || windows::iana(&name).is_some() {
            return name;
        }
        format!("Zone {}", self.number(name))
    }

    fn of_zone(&mut self, line: Line) -> Option<String> {
        if let Some(name) = ["BEGIN", "END"].into_iter().find(|name| line.is(name)) {
            let part = PARTS.into_iter().find(|part| line.value() == *part)?;
            return Some(format!("{name}:{part}"));
        }
        if line.is("TZID") {
            return Some(format!("TZID:{}", self.zone(&line.value())));
        }
        self.of(line, &["DTSTART", "TZOFFSETTO", "RRULE"])
    }

    fn of_event(&mut self, line: Line) -> Option<String> {
        let names = [
            "DTSTART",
            "DTEND",
            "DURATION",
            "STATUS",
            "RRULE",
            "RDATE",
            "EXDATE",
            "RECURRENCE-ID",
            "X-MICROSOFT-CDO-ALLDAYEVENT",
        ];
        self.of(line, &names)
    }

    /// The line without its other parameters, if it is one of these and holds no text.
    fn of(&mut self, line: Line, names: &[&str]) -> Option<String> {
        let name = names.iter().find(|name| line.is(name))?;
        let value = line.value();
        let is_sign = |letter: char| letter.is_ascii_digit() || "=;,+-/:".contains(letter);
        let mut words = value.split(is_sign).filter(|word| !word.is_empty());
        if !words.all(|word| WORDS.contains(&word)) {
            return None;
        }
        let zone = line.parameter("TZID");
        let zone = zone.map_or_else(String::new, |zone| format!(";TZID={}", self.zone(&zone)));
        let kind = ["DATE", "DATE-TIME", "PERIOD"]
            .into_iter()
            .find(|kind| line.parameter("VALUE").as_deref() == Some(kind));
        let kind = kind.map_or_else(String::new, |kind| format!(";VALUE={kind}"));
        Some(format!("{name}{zone}{kind}:{value}"))
    }
}
