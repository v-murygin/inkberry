//! Rules by which an event repeats, such as `FREQ=MONTHLY;BYDAY=-1FR`.

use std::iter;
use std::ops::{Range, RangeInclusive};

use jiff::SignedDuration;
use jiff::civil::{Date, Weekday, date};
use jiff::tz::TimeZone;

use super::{When, Work};

#[derive(Clone, Copy, PartialEq)]
enum Period {
    Day,
    Week,
    Month,
    Year,
}

/// Works on local dates. An empty list allows every day.
pub struct Rule {
    period: Period,
    interval: i64,
    count: Option<u32>,
    last: Option<Date>,
    week_start: Weekday,
    months: Vec<i16>,
    /// Negative ones count from the end of the month, like all numbers here.
    month_days: Vec<i16>,
    /// 0: every one of them.
    week_days: Vec<(i16, Weekday)>,
    positions: Vec<i16>,
}

/// A Monday.
const EPOCH: Date = date(1970, 1, 5);

impl Rule {
    /// None if the rule cannot be read or has a part that is not supported.
    pub fn read(text: &str, start: &When) -> Option<Rule> {
        let mut period = None;
        let mut rule = Rule {
            period: Period::Day,
            interval: 1,
            count: None,
            last: None,
            week_start: Weekday::Monday,
            months: Vec::new(),
            month_days: Vec::new(),
            week_days: Vec::new(),
            positions: Vec::new(),
        };
        for part in text.split(';').filter(|part| !part.is_empty()) {
            let (key, value) = part.split_once('=')?;
            match key {
                "FREQ" => period = Some(read_period(value)?),
                "INTERVAL" => rule.interval = value.parse::<u32>().ok()?.into(),
                "COUNT" => rule.count = Some(value.parse().ok()?),
                "UNTIL" => rule.last = Some(last_day(value, start)?),
                "WKST" => rule.week_start = weekday(value)?,
                "BYMONTH" => rule.months = numbers(value, 1..=12)?,
                "BYMONTHDAY" => rule.month_days = numbers(value, -31..=31)?,
                "BYDAY" => {
                    rule.week_days = value.split(',').map(week_day).collect::<Option<_>>()?
                }
                "BYSETPOS" => rule.positions = numbers(value, -366..=366)?,
                // Some programs repeat the time of the first day here, which says nothing new.
                "BYHOUR" if value.parse() == Ok(start.local.hour()) => {}
                "BYMINUTE" if value.parse() == Ok(start.local.minute()) => {}
                "BYSECOND" if value.parse() == Ok(start.local.second()) => {}
                _ => return None,
            }
        }
        rule.period = period?;
        rule.complete(start.local.date());
        (rule.interval > 0).then_some(rule)
    }

    /// Takes from the first day what the rule leaves open.
    fn complete(&mut self, start: Date) {
        let any_day = self.week_days.is_empty() && self.month_days.is_empty();
        match self.period {
            Period::Week if self.week_days.is_empty() => {
                self.week_days.push((0, start.weekday()));
            }
            Period::Month | Period::Year if any_day => {
                self.month_days.push(start.day().into());
                if self.period == Period::Year && self.months.is_empty() {
                    self.months.push(start.month().into());
                }
            }
            _ => {}
        }
    }

    /// Those of its days that are `wanted`. The first day belongs to it in any case.
    pub(super) fn days(
        &self,
        start: Date,
        wanted: Range<Date>,
        work: &mut Work,
    ) -> Result<Vec<Date>, String> {
        let mut found = Vec::new();
        found.extend(wanted.contains(&start).then_some(start));
        let mut count = 1;
        let first = self.number(start);
        // Only a rule that counts has to be followed from its beginning.
        let skipped = match self.count {
            Some(_) => 0,
            None => (self.number(wanted.start) - first).max(0) / self.interval,
        };
        for step in skipped.. {
            let number = first + step * self.interval;
            let (Some(from), Some(to)) = (self.first_day(number), self.first_day(number + 1))
            else {
                break;
            };
            if from >= wanted.end {
                break;
            }
            for day in self.chosen(from..to, work)? {
                if day <= start {
                    continue;
                }
                if self.last.is_some_and(|last| day > last)
                    || self.count.is_some_and(|most| count >= most)
                {
                    return Ok(found);
                }
                count += 1;
                found.extend(wanted.contains(&day).then_some(day));
            }
        }
        Ok(found)
    }

    /// The days of one period that the rule means.
    fn chosen(&self, period: Range<Date>, work: &mut Work) -> Result<Vec<Date>, String> {
        let conditions =
            self.months.len() + self.month_days.len() + self.week_days.len() + self.positions.len();
        let mut days = Vec::new();
        let all = iter::successors(Some(period.start), |day| day.tomorrow().ok());
        for day in all.take_while(|&day| day < period.end) {
            work.take(Work::SMALL * (1 + conditions))?;
            if self.allows(day) {
                days.push(day);
            }
        }
        if !self.positions.is_empty() {
            let count = days.len() as i16;
            let mut at = 0;
            days.retain(|_| {
                at += 1;
                self.positions.contains(&at) || self.positions.contains(&(at - count - 1))
            });
        }
        Ok(days)
    }

    fn allows(&self, day: Date) -> bool {
        let (at, length) = (i16::from(day.day()), i16::from(day.days_in_month()));
        let in_month = self.months.is_empty() || self.months.contains(&day.month().into());
        let on_day = self.month_days.is_empty()
            || self.month_days.contains(&at)
            || self.month_days.contains(&(at - length - 1));
        in_month && on_day && (self.week_days.is_empty() || self.allows_weekday(day))
    }

    fn allows_weekday(&self, day: Date) -> bool {
        let (at, length) = match self.period {
            Period::Year if self.months.is_empty() => (day.day_of_year(), day.days_in_year()),
            _ => (day.day().into(), day.days_in_month().into()),
        };
        let numbered = matches!(self.period, Period::Month | Period::Year);
        let weekday = day.weekday();
        self.week_days.iter().any(|&(number, wanted)| {
            wanted == weekday
                && (!numbered
                    || number == 0
                    || number == (at - 1) / 7 + 1
                    || number == (at - length) / 7 - 1)
        })
    }

    /// Numbers the periods without a gap.
    fn number(&self, day: Date) -> i64 {
        let days = day.duration_since(EPOCH).as_hours() / 24;
        match self.period {
            Period::Day => days,
            Period::Week => (days - self.week_shift()).div_euclid(7),
            Period::Month => i64::from(day.year()) * 12 + i64::from(day.month()) - 1,
            Period::Year => day.year().into(),
        }
    }

    /// None if it lies outside the calendar.
    fn first_day(&self, number: i64) -> Option<Date> {
        let after = |days: i64| {
            let hours = SignedDuration::try_from_hours(days.checked_mul(24)?)?;
            EPOCH.checked_add(hours).ok()
        };
        let month = |year: i64, month: i64| {
            Date::new(i16::try_from(year).ok()?, i8::try_from(month).ok()?, 1).ok()
        };
        match self.period {
            Period::Day => after(number),
            Period::Week => after(number.checked_mul(7)? + self.week_shift()),
            Period::Month => month(number.div_euclid(12), number.rem_euclid(12) + 1),
            Period::Year => month(number, 1),
        }
    }

    fn week_shift(&self) -> i64 {
        self.week_start.to_monday_zero_offset().into()
    }

    /// Month, week and weekday of a rule such as `FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU`, by which clocks
    /// change, if it still holds on `day`. The last week is the fifth.
    pub fn yearly_change(&self, day: Date) -> Option<(i16, i16, Weekday)> {
        let (&[month], &[(week, weekday)]) = (&self.months[..], &self.week_days[..]) else {
            return None;
        };
        let week = if week == -1 { 5 } else { week };
        let holds = self.period == Period::Year
            && self.month_days.is_empty()
            && self.last.is_none_or(|last| last >= day);
        (holds && (1..=5).contains(&week)).then_some((month, week, weekday))
    }
}

fn read_period(text: &str) -> Option<Period> {
    match text {
        "DAILY" => Some(Period::Day),
        "WEEKLY" => Some(Period::Week),
        "MONTHLY" => Some(Period::Month),
        "YEARLY" => Some(Period::Year),
        _ => None,
    }
}

/// The last day on which an event with this start may begin.
fn last_day(until: &str, start: &When) -> Option<Date> {
    let until = When::read(until, start.zone.as_ref().unwrap_or(&TimeZone::UTC))?;
    let local = until.seen_from(start);
    if until.zone.is_some() && start.zone.is_some() && local.time() < start.local.time() {
        return local.date().yesterday().ok();
    }
    Some(local.date())
}

/// Numbers in this range, except 0.
fn numbers(text: &str, range: RangeInclusive<i16>) -> Option<Vec<i16>> {
    let number = |text: &str| {
        let number = text.parse().ok()?;
        (number != 0 && range.contains(&number)).then_some(number)
    };
    text.split(',').map(number).collect()
}

/// Reads `MO`, `1MO` or `-1MO`.
fn week_day(text: &str) -> Option<(i16, Weekday)> {
    let (number, name) = text.split_at_checked(text.len().checked_sub(2)?)?;
    let number = if number.is_empty() {
        0
    } else {
        number.parse().ok()?
    };
    Some((number, weekday(name)?))
}

fn weekday(name: &str) -> Option<Weekday> {
    match name {
        "MO" => Some(Weekday::Monday),
        "TU" => Some(Weekday::Tuesday),
        "WE" => Some(Weekday::Wednesday),
        "TH" => Some(Weekday::Thursday),
        "FR" => Some(Weekday::Friday),
        "SA" => Some(Weekday::Saturday),
        "SU" => Some(Weekday::Sunday),
        _ => None,
    }
}
