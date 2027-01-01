//! A day of the schedule in words and as sheets. In the browser `day.js` and `sheets.js` do the same.

use inkberry_core::schedule::{Stretch, stretches};
use inkberry_core::settings::{Hours, Screen};
use jiff::civil::{self, Date, Time};
use minijinja::context;
use minijinja::value::Value;
use serde_json::json;

use super::words::{WEEK, sheet};
use super::{Visit, whole_texts};
use crate::fetch::escape_all;
use crate::plugins::own_text;

const DAY: u32 = 24 * 60;
/// The hours proposed for a plugin.
pub(super) const USUAL: [Time; 2] = [civil::time(12, 0, 0, 0), civil::time(14, 0, 0, 0)];

impl Visit {
    /// Who is on the panel when.
    pub fn stretches(&self, day: Date) -> Vec<Stretch> {
        stretches(&self.state.setup, day, |id| self.has_content(id))
    }

    /// One day in one sentence. `begin` is its beginning, a text like `day.today` or `day.on.mon`.
    pub fn day(&self, day: Date, begin: &str) -> String {
        let begin = self.text(begin);
        let cut = self.stretches(day);
        let here: Vec<_> = self.screens().filter(|its| is_in(&cut, its)).collect();
        let names = |screens: &[&Screen]| {
            let names = screens.iter().map(|its| self.quoted(&self.title(&its.id)));
            self.list(names)
        };
        let turns = self.state.setup.settings.change_every_minutes;
        if here.is_empty() {
            return self.text_with("day.nobody", json!({ "begin": begin }));
        }
        if turns > 0 && here.len() > 1 {
            let vars = json!({ "begin": begin, "minutes": turns, "names": names(&here) });
            let says = self.text_with("day.turns", vars);
            return match here.iter().all(|its| its.when.is_none()) {
                true => says,
                false => self.sentences(&says, &self.text("day.joins")),
            };
        }

        // Those with hours of their own; the one without them has the rest of the time.
        let of = |part: &Stretch| {
            let id = part.screens.first()?;
            here.iter().copied().find(|its| its.id == *id)
        };
        let own = cut
            .iter()
            .filter_map(|part| Some((of(part)?, part.from, part.to)));
        let mut own: Vec<_> = own.filter(|(its, ..)| its.when.is_some()).collect();
        let rest = here.iter().find(|its| its.when.is_none());
        let rest = rest.map(|its| self.quoted(&self.title(&its.id)));
        if own.is_empty() {
            return self.text_with("day.whole", json!({ "begin": begin, "name": rest }));
        }
        // A night is said once: from 22:00 to 06:30.
        if let [(first, 0, end), .., (last, _, to @ DAY)] = &mut own[..]
            && first.id == last.id
        {
            *to = *end;
            own.remove(0);
        }
        let parts = own.iter().map(|&(its, from, to)| {
            let key = match (from > 0, to < DAY) {
                (true, true) => "day.from_to",
                (true, false) => "day.from",
                (false, true) => "day.until",
                (false, false) => "day.alone",
            };
            let name = self.quoted(&self.title(&its.id));
            self.text_with(
                key,
                json!({ "name": name, "from": self.clock_at(from), "to": self.clock_at(to) }),
            )
        });
        let parts = self.list(parts);
        let key = match rest {
            Some(_) => "day.rest",
            None if cut.iter().any(|part| part.screens.is_empty()) => "day.gap",
            None => "day.full",
        };
        self.text_with(key, json!({ "begin": begin, "parts": parts, "name": rest }))
    }

    /// The sheets of a day as HTML, for a wall of `schedule.css`. `on`: the id of the one that is
    /// taken in the hand.
    pub fn sheets(&self, day: Date, on: Option<&str>) -> Value {
        let cut = self.stretches(day);
        let is_turns = self.state.setup.settings.change_every_minutes > 0;
        let gaps = cut.iter().filter(|part| part.screens.is_empty());
        let gaps = gaps.map(
            |part| context! { at => at(part.from, part.to), is_tiny => part.to - part.from < 150 },
        );
        let mut screens: Vec<_> = self.screens().filter(|its| is_in(&cut, its)).collect();
        if !is_turns {
            screens.reverse(); // the first one hangs above the others
        }
        let sheets = screens.into_iter().map(|its| {
            let mine: Vec<_> = cut
                .iter()
                .filter(|part| part.screens.contains(&its.id))
                .collect();
            let parts = match is_turns {
                true => mine.iter().map(|part| turn(part, &its.id)).collect(),
                false => self.papers(its, &mine, day),
            };
            context! {
                id => &its.id,
                name => self.title(&its.id),
                colour => sheet(&its.plugin),
                src => tile(&its.id),
                is_base => its.when.is_none() && !is_turns,
                is_on => on == Some(&*its.id),
                parts,
            }
        });
        let gaps: Vec<_> = gaps.collect();
        self.part(
            "sheets",
            context! { gaps, sheets => sheets.collect::<Vec<_>>() },
        )
    }

    /// A sheet for each piece of a screen's hours, with its words where it is not covered.
    fn papers(&self, screen: &Screen, mine: &[&Stretch], day: Date) -> Vec<Value> {
        let papers = pieces(screen.when.as_ref(), day).into_iter();
        let papers = papers.flat_map(|(from, to)| {
            let paper = context! { kind => "paper", at => at(from, to) };
            let free = mine
                .iter()
                .filter(|part| part.from >= from && part.to <= to);
            // The first one of the longest.
            let free = free.rev().max_by_key(|part| part.to - part.from);
            let word = free.map(|free| {
                let says = match &screen.when {
                    None => self.text("day.other"),
                    Some(hours) if hours.from < hours.to || minute(hours.to) == 0 => {
                        self.span(hours)
                    }
                    Some(_) if from > 0 => {
                        self.text_with("day.since", json!({ "from": self.clock_at(from) }))
                    }
                    Some(_) => self.text_with("day.till", json!({ "to": self.clock_at(to) })),
                };
                context! {
                    kind => "word",
                    at => at(free.from, free.to),
                    is_tiny => free.to - free.from < 75,
                    says,
                }
            });
            [Some(paper), word]
        });
        papers.flatten().collect()
    }

    /// A day as a strip, as HTML for `home.css`. `now`: the minute at which the hand stands.
    pub fn strip(&self, day: Date, now: u32) -> Value {
        let cut = self.stretches(day);
        let is_turns = self.state.setup.settings.change_every_minutes > 0;
        let of = |part: &Stretch| {
            let id = part.screens.first()?;
            self.screens().find(|its| its.id == *id)
        };
        let has_hours = |part: &Stretch| of(part).is_some_and(|its| its.when.is_some());
        let size = |part: &Stretch| part.to - part.from;
        let bases = cut
            .iter()
            .filter(|part| !is_turns && !part.screens.is_empty());
        let bases = bases.filter(|part| !has_hours(part));
        let longest = bases.rev().max_by_key(|part| size(part));

        let (mut back, mut front, mut names) = (Vec::new(), Vec::new(), Vec::new());
        let mut edge = 0;
        for part in &cut {
            let is_up = !is_turns && has_hours(part);
            let its = of(part).filter(|_| is_up || Some(part) == longest);
            let height = f64::from(DAY) / part.screens.len().max(1) as f64;
            let rects = (0..).zip(&part.screens).map(|(nth, id)| {
                let screen = self.screens().find(|its| its.id == *id);
                context! {
                    colour => screen.map(|its| sheet(&its.plugin)),
                    y => share(f64::from(nth) * height),
                    height => share(height),
                }
            });
            let mut rects: Vec<_> = rects.collect();
            if rects.is_empty() {
                rects.push(context! { colour => "none", y => "0%", height => "100%" });
            }
            let drawn = context! {
                x => share(part.from.into()),
                width => share(size(part).into()),
                is_up,
                rects,
                src => its.filter(|_| size(part) >= 240).map(|its| tile(&its.id)),
            };
            if is_up { &mut front } else { &mut back }.push(drawn);
            let Some(its) = its else {
                continue;
            };
            // A name that would touch the one before is left out.
            let name = self.title(&its.id);
            // Those of Chinese and its neighbours are twice as wide.
            let letters = name
                .chars()
                .map(|letter| if letter < '\u{2e80}' { 1 } else { 2 });
            let half = (letters.sum::<u32>() * 19).min(DAY / 2);
            let middle = ((part.from + part.to) / 2).clamp(half, DAY - half);
            if middle - half >= edge {
                names.push(context! { x => share(middle.into()), text => name });
                edge = middle + half + 25;
            }
        }
        let hours = [0, 6, 12, 18, 24].map(|hour| {
            let minute: u32 = hour * 60;
            context! { x => share(minute.into()), text => self.hour(hour) }
        });
        back.extend(front);
        let day =
            context! { hours => hours.to_vec(), parts => back, names, now => share(now.into()) };
        self.part("strip", day)
    }

    /// What `day.js` reads: the plugins with their hours, whether they take turns, the day of the
    /// board and the texts. `empty` of a plugin says why it never comes. A page gives it as `data`.
    /// `own` names more parts of the texts for its script, and `more` has whatever else that needs.
    pub fn data(&self, own: &[&str], more: serde_json::Value) -> Value {
        let today = self.today();
        let list = self.state.setup.settings.screens.iter().map(|its| {
            let mut item =
                json!({ "id": its.id, "name": self.title(&its.id), "c": sheet(&its.plugin) });
            if let Some(hours) = &its.when {
                item["from"] = minute(hours.from).into();
                item["to"] = end(hours).into();
                item["days"] = days(hours).map(|day| json!(day)).collect();
            }
            let empty = match self.state.setup.screen(&its.id) {
                Some(_) => self.lacks(its),
                None => Some(self.text("plugins.not_here")),
            };
            if let Some(why) = empty {
                item["empty"] = why.into();
            }
            for (key, is) in [
                ("off", its.out),
                ("rest", today.is_some() && its.rests_on == today),
            ] {
                if is {
                    item[key] = 1.into();
                }
            }
            item
        });
        let mut texts = whole_texts(&["day", "hours", "quoted", "list", "space"], &self.lang);
        texts.extend(whole_texts(own, &self.lang));
        let week = WEEK.iter().zip(1..);
        let week = week.map(|(day, number)| {
            let name = own_text(&format!("weekdays_short.{number}"), &self.lang);
            (
                json!(day).as_str().unwrap_or_default().to_owned(),
                name.into(),
            )
        });
        texts.insert("week".to_owned(), serde_json::Value::Object(week.collect()));
        let mut data = json!({
            "list": list.collect::<Vec<_>>(),
            "turns": self.state.setup.settings.change_every_minutes,
            "today": today.map(|today| json!(WEEK[today.weekday().to_monday_zero_offset() as usize])),
            "texts": texts,
        });
        if let (Some(data), serde_json::Value::Object(more)) = (data.as_object_mut(), more) {
            data.extend(more);
        }
        let data = data.to_string().replace('<', "\\u003c");
        Value::from_safe_string(data.replace('>', "\\u003e"))
    }

    /// For the macro `hours`: what its fields contain. None: a plugin that is being added.
    pub fn fields(&self, screen: Option<&Screen>) -> Value {
        let hours = screen.and_then(|its| its.when.as_ref());
        let kind = match hours {
            _ if screen.is_some_and(|its| its.out) => "off",
            None => "always",
            Some(_) => "chosen",
        };
        let is_on = |day| hours.is_none_or(|hours| days(hours).any(|on| on == day));
        let week = WEEK.into_iter().zip(1..).map(|(day, number)| {
            let name = |style: &str| own_text(&format!("{style}.{number}"), &self.lang);
            context! {
                id => json!(day).as_str(),
                name => name("weekdays"),
                short => name("weekdays_short"),
                on => is_on(day),
            }
        });
        let time = |time: Option<_>, usual| self.time_of_day(time.unwrap_or(usual));
        let night = match hours {
            Some(hours) if hours.from == hours.to => self.text("hours.same"),
            Some(hours) if hours.from > hours.to && minute(hours.to) > 0 => {
                let to = self.time_of_day(hours.to);
                self.text_with("hours.next_day", json!({ "to": to }))
            }
            _ => String::new(),
        };
        let out = match self.state.setup.panel.buttons.is_empty() {
            true => "hours.out_phone",
            false => "hours.out_note",
        };
        context! {
            kind,
            out => self.text(out),
            from => time(hours.map(|hours| hours.from), USUAL[0]),
            to => time(hours.map(|hours| hours.to), USUAL[1]),
            twelve_hours => self.state.setup.settings.twelve_hours,
            example => self.time_example(),
            days => week.collect::<Vec<_>>(),
            night,
        }
    }

    /// The time at this minute of the day.
    pub(super) fn clock_at(&self, minute: u32) -> String {
        let (hour, minute) = ((minute / 60 % 24) as i8, (minute % 60) as i8);
        self.time_of_day(civil::time(hour, minute, 0, 0))
    }

    /// A full hour beside a whole day, which ends at 24:00 or at 12 AM.
    pub(super) fn hour(&self, hour: u32) -> String {
        match self.state.setup.settings.twelve_hours {
            true => self.clock_at(hour * 60),
            false => format!("{hour:02}:00"),
        }
    }

    /// Those of the list that have their plugin.
    fn screens(&self) -> impl Iterator<Item = &Screen> {
        self.state.setup.list().map(|(screen, _)| screen)
    }

    /// Fills a macro of `parts.html` that takes one thing.
    fn part(&self, name: &str, it: Value) -> Value {
        let source = format!("{{% from \"parts.html\" import {name} %}}{{{{ {name}(it) }}}}");
        let html = self.fill(&source, context! { it });
        Value::from_safe_string(self.or_broken(name, html))
    }
}

/// Whether a screen has a part of the day.
fn is_in(cut: &[Stretch], screen: &Screen) -> bool {
    cut.iter().any(|part| part.screens.contains(&screen.id))
}

fn turn(part: &Stretch, id: &str) -> Value {
    context! {
        kind => "turn",
        at => at(part.from, part.to),
        of => part.screens.len(),
        nth => part.screens.iter().position(|its| its == id),
        is_tiny => part.to - part.from < 150,
    }
}

/// The stretches that hours have on a day, whoever covers them. Past midnight there are two.
fn pieces(hours: Option<&Hours>, day: Date) -> Vec<(u32, u32)> {
    let Some(hours) = hours else {
        return vec![(0, DAY)];
    };
    let is_on = |day: Date| hours.contains(day.to_datetime(hours.from));
    let (from, to) = (minute(hours.from), end(hours));
    if from < to {
        return is_on(day).then_some((from, to)).into_iter().collect();
    }
    let evening = is_on(day).then_some((from, DAY));
    let morning = day.yesterday().is_ok_and(is_on).then_some((0, to));
    evening.into_iter().chain(morning).collect()
}

fn minute(time: Time) -> u32 {
    time.hour() as u32 * 60 + time.minute() as u32
}

/// Midnight is the end of a day.
fn end(hours: &Hours) -> u32 {
    match minute(hours.to) {
        0 => DAY,
        to => to,
    }
}

/// None of them means all.
pub(in crate::web) fn days(
    hours: &Hours,
) -> impl Iterator<Item = inkberry_core::settings::Weekday> {
    WEEK.into_iter()
        .filter(|day| hours.days.is_empty() || hours.days.contains(day))
}

fn tile(id: &str) -> String {
    format!("/tiles/{}", escape_all(id))
}

/// A place on a sheet in steps of 5 minutes: "a6 a_30 b9".
pub(super) fn at(from: u32, to: u32) -> String {
    let class = |minute: u32, name: char| {
        let minute = (minute + 2) / 5 * 5;
        match minute % 60 {
            0 => format!("{name}{}", minute / 60),
            rest => format!("{name}{} {name}_{rest}", minute / 60),
        }
    };
    format!("{} {}", class(from, 'a'), class(to, 'b'))
}

/// A part of a day in per cent.
fn share(minutes: f64) -> String {
    let share = format!("{:.2}", minutes / f64::from(DAY) * 100.0);
    format!("{}%", share.trim_end_matches('0').trim_end_matches('.'))
}
