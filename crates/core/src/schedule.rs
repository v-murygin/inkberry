//! Which screen is due, when it is drawn again and when its data are fetched again.

use std::collections::BTreeSet;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{Offset, TimeZone};

use crate::app::{Setup, missing};
use crate::manifest::Manifest;
use crate::settings::{Hours, Screen, Weekday};

pub(crate) const MINUTE: Duration = Duration::from_secs(60);
/// In minutes.
const DAY: u32 = 24 * 60;

impl Hours {
    pub(crate) fn are_always(&self) -> bool {
        self.from == self.to && self.are_every_day()
    }

    pub(crate) fn are_every_day(&self) -> bool {
        use Weekday::{Fri, Mon, Sat, Sun, Thu, Tue, Wed};
        let week = [Mon, Tue, Wed, Thu, Fri, Sat, Sun];
        self.days.is_empty() || week.iter().all(|day| self.days.contains(day))
    }

    pub fn contains(&self, local: DateTime) -> bool {
        let (date, time) = (local.date(), local.time());
        let begins_on = |date: Date| self.days.is_empty() || self.days.contains(&weekday(date));
        if self.from < self.to {
            (self.from..self.to).contains(&time) && begins_on(date)
        } else {
            time >= self.from && begins_on(date)
                || time < self.to && date.yesterday().is_ok_and(begins_on)
        }
    }
}

impl Screen {
    /// By its hours, `rests_on` and `out`. `local` is in the time of the panel.
    pub fn is_due(&self, local: DateTime) -> bool {
        let hours = self.when.as_ref();
        !self.is_left_out(local.date()) && hours.is_none_or(|hours| hours.contains(local))
    }

    /// Whether the schedule passes over it all day long.
    pub(crate) fn is_left_out(&self, today: Date) -> bool {
        self.out || self.rests_on == Some(today)
    }

    /// Whether it leaves no time for those below it, days of rest aside.
    pub(crate) fn is_always_on(&self) -> bool {
        !self.out && self.when.as_ref().is_none_or(Hours::are_always)
    }
}

/// A part of a day, in minutes since midnight, up to 1440.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub from: u32,
    pub to: u32,
    /// Ids in the order of the list: one, all that take turns, or none.
    pub screens: Vec<String>,
}

/// Without a calendar or a place that it needs, a screen has nothing to show and never comes.
fn waits(setup: &Setup, (screen, manifest): &(&Screen, &Manifest)) -> bool {
    missing(&setup.settings, screen, manifest).any()
}

/// The whole day without gaps; two in a row differ. Those that wait for a calendar or a place are not
/// in it. `can_show` says whether another screen, by its id, has anything to show.
pub fn stretches(setup: &Setup, day: Date, can_show: impl Fn(&str) -> bool) -> Vec<Stretch> {
    let screens = setup.list().filter(|its| !waits(setup, its));
    let screens = screens.map(|(screen, _)| screen);
    let screens: Vec<_> = screens.filter(|screen| can_show(&screen.id)).collect();
    let most = match setup.settings.change_every_minutes {
        0 => 1,
        _ => screens.len(),
    };
    let hours = screens.iter().filter_map(|screen| screen.when.as_ref());
    let times = hours.flat_map(|hours| [hours.from, hours.to]);
    let mut cuts: BTreeSet<_> = times.map(first_full_minute).collect();
    cuts.insert(0);
    cuts.remove(&DAY);

    let mut parts: Vec<Stretch> = Vec::new();
    for from in cuts {
        let local = day.to_datetime(time_at(from));
        let due = screens.iter().filter(|screen| screen.is_due(local));
        let due = due.map(|screen| screen.id.clone()).take(most).collect();
        if let Some(last) = parts.last_mut() {
            if last.screens == due {
                continue;
            }
            last.to = from;
        }
        parts.push(Stretch {
            from,
            to: DAY,
            screens: due,
        });
    }
    parts
}

/// When the schedule brings another picture, and which screens then, if it does before the end of
/// tomorrow. If the time of none has come, the picture stays, so that is no change.
pub fn until(
    setup: &Setup,
    now: DateTime,
    can_show: impl Fn(&str) -> bool,
) -> Option<(DateTime, Vec<String>)> {
    let today = now.date();
    let minute = now.hour() as u32 * 60 + now.minute() as u32;
    let days = [Some(today), today.tomorrow().ok()].into_iter().flatten();
    let parts = days.flat_map(|day| {
        let parts = stretches(setup, day, &can_show).into_iter();
        parts.map(move |part| (day, part))
    });
    let mut parts = parts.skip_while(|(day, part)| *day == today && part.to <= minute);
    let (_, here) = parts.next()?;
    let (day, next) =
        parts.find(|(_, part)| !part.screens.is_empty() && part.screens != here.screens)?;
    Some((day.to_datetime(time_at(next.from)), next.screens))
}

/// Counted from midnight.
fn first_full_minute(time: Time) -> u32 {
    let is_past = time.second() > 0 || time.subsec_nanosecond() > 0;
    time.hour() as u32 * 60 + time.minute() as u32 + is_past as u32
}

fn time_at(minute: u32) -> Time {
    jiff::civil::time((minute / 60) as i8, (minute % 60) as i8, 0, 0)
}

/// The screen above this one that is always on, so that this one comes only by hand. None while the
/// screens take turns. `can_show` is the one of `stretches`.
pub fn hidden_by<'a>(
    setup: &'a Setup,
    screen: &str,
    can_show: impl Fn(&str) -> bool,
) -> Option<&'a Screen> {
    if setup.settings.change_every_minutes > 0 {
        return None;
    }
    let place = setup.list().position(|(other, _)| other.id == screen)?;
    let above = setup.list().take(place).filter(|its| !waits(setup, its));
    let mut above = above.map(|(screen, _)| screen);
    above.find(|screen| screen.is_always_on() && can_show(&screen.id))
}

fn weekday(date: Date) -> Weekday {
    match date.weekday() {
        jiff::civil::Weekday::Monday => Weekday::Mon,
        jiff::civil::Weekday::Tuesday => Weekday::Tue,
        jiff::civil::Weekday::Wednesday => Weekday::Wed,
        jiff::civil::Weekday::Thursday => Weekday::Thu,
        jiff::civil::Weekday::Friday => Weekday::Fri,
        jiff::civil::Weekday::Saturday => Weekday::Sat,
        jiff::civil::Weekday::Sunday => Weekday::Sun,
    }
}

/// A part of the day. Two are equal only if nothing says that a page has to be drawn again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Step {
    date: Date,
    /// Counted from midnight, so that a page changes at the full hour.
    number: u32,
    /// Tells the hour that repeats in autumn from the one before it.
    offset: Offset,
}

impl Step {
    pub fn at(now: Timestamp, zone: &TimeZone, minutes: u32) -> Step {
        let local = zone.to_datetime(now);
        let minute = local.hour() as u32 * 60 + local.minute() as u32;
        Step {
            date: local.date(),
            number: minute / minutes,
            offset: zone.to_offset(now),
        }
    }
}

/// The number of the present part if every day is cut into so many. By the clock on the wall alone,
/// so that an hour that repeats in autumn is no new part. Always 0 without parts.
pub(crate) fn part_of_days(local: DateTime, parts: u32) -> i64 {
    let days = local.date().duration_since(Date::constant(1970, 1, 1));
    let parts = i64::from(parts);
    days.as_hours() / 24 * parts + i64::from(local.hour()) * parts / 24
}

/// How long a screen waits for a fetch.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// When something is fetched, and whether it ever arrived.
#[derive(Clone, Debug, Default)]
pub(crate) struct Fetching {
    every: Duration,
    begun: Duration,
    due: Duration,
    running: bool,
    /// It runs for longer than anyone waits, and counts as failed until it ends.
    late: bool,
    arrived: bool,
    /// In a row.
    failures: u32,
}

impl Fetching {
    pub fn every(minutes: u32) -> Fetching {
        Fetching {
            every: MINUTE * minutes,
            ..Fetching::default()
        }
    }

    /// Whether to begin a fetch now, which then counts as begun. Also finds out if one is late.
    pub fn begin(&mut self, now: Duration) -> bool {
        self.late = self.running && self.begun + LONGEST_WAIT <= now;
        let begins = !self.running && self.due <= now;
        if begins {
            self.running = true;
            self.begun = now;
        }
        begins
    }

    pub fn end(&mut self, ok: bool, now: Duration) {
        self.running = false;
        self.late = false;
        if ok {
            self.arrived = true;
            self.failures = 0;
            self.due = self.begun + self.every;
        } else {
            let minutes = (1 << self.failures.min(5)).min(30);
            self.failures += 1;
            self.due = now + MINUTE * minutes;
        }
    }

    /// Makes a fetch due, whatever the pause. One that runs already is enough.
    pub fn ask(&mut self) {
        self.failures = 0;
        self.due = Duration::ZERO;
    }

    /// Counts a running fetch as not started, so that it is due again, and ends the pause after a
    /// failure.
    pub fn start_anew(&mut self) {
        if self.failures > 0 {
            self.ask();
        }
        self.running = false;
        self.late = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Whether it runs and is worth waiting for.
    pub fn is_on_its_way(&self) -> bool {
        self.running && !self.late
    }

    pub fn is_missing(&self) -> bool {
        !self.arrived
    }

    /// Whether there are no data and a fetch has failed.
    pub fn has_failed(&self) -> bool {
        !self.arrived && (self.failures > 0 || self.late)
    }

    /// Whether there are no data, but a fetch may bring them soon.
    pub fn is_open(&self) -> bool {
        !self.arrived && !self.has_failed()
    }

    /// When to call `begin` next. Past if a fetch is late.
    pub fn due(&self) -> Duration {
        if self.running {
            self.begun + LONGEST_WAIT
        } else {
            self.due
        }
    }
}
