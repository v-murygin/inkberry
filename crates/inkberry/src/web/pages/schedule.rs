//! The page of the schedule.

use std::collections::BTreeMap;

use inkberry_core::change::{Change, Refusal};
use inkberry_core::settings::Screen;
use jiff::ToSpan;
use jiff::civil::{Date, date};
use minijinja::context;
use minijinja::value::Value;
use serde_json::json;

use super::day::at;
use super::form::Form;
use super::words::WEEK;
use super::{Visit, form};
use crate::fetch::escape_all;
use crate::plugins::own_text;

pub(super) const TEMPLATES: &[(&str, &str)] = &[(
    "schedule.html",
    include_str!("../../../pages/schedule.html"),
)];
/// Without a clock the week is any, from a Monday.
const ANY: Date = date(2001, 1, 1);
/// How long a choice by hand stays, in minutes; 0 is until another one.
const BY_HAND: [u32; 4] = [10, 30, 60, 0];
/// Proposed for taking turns, in minutes.
const TURN: u32 = 30;

/// The page at `visit.path`, if it is one of these.
pub(super) fn page(visit: &Visit) -> Option<String> {
    if visit.path != "schedule" {
        return None;
    }
    if visit.state.setup.list().next().is_none() {
        return Some(visit.render("schedule.html", context! {}));
    }
    let today = visit.today();
    let refused = visit.refused.as_ref();
    let is_schedule = |form: &Form| form.get("change") == Some("schedule");
    let typed = refused.filter(|(form, _)| is_schedule(form));
    // The page shows the schedule of a form that comes again, not the saved one.
    let mut mine = visit.clone();
    if let Some((form, _)) = typed {
        mine.state.setup.settings = form::apply(form, &visit.state, today)
            .unwrap_or_else(|_| form.draw(&visit.state.setup.settings));
    }
    let settings = &mine.state.setup.settings;

    // The dates of today and the six days after it, from Monday on.
    let first = today.unwrap_or(ANY);
    let begin = first.weekday().to_monday_zero_offset();
    let dates = (0..7).map(|day| first.saturating_add((day - begin).rem_euclid(7).days()));
    let week: Vec<_> = WEEK
        .iter()
        .map(|day| json!(day).as_str().unwrap_or_default().to_owned())
        .zip(dates)
        .collect();

    let minute = visit.now.wall.map(|now| {
        let now = visit.state.setup.zone().to_datetime(now);
        now.hour() as u32 * 60 + now.minute() as u32
    });
    // The one that a mistake, a link or a refused change is about, else the one whose time is now.
    let wrong = typed.and_then(|(_, refusal)| match refusal {
        Refusal::Wrong { field, .. } => Some(field.split_once('.')?.1),
        _ => None,
    });
    let changed = typed.and_then(|_| {
        let mut all = settings.screens.iter();
        let its = all.find(|its| {
            let saved = visit.state.setup.screen(&its.id);
            saved.is_some_and(|(saved, _)| saved.when != its.when)
        })?;
        Some(&*its.id)
    });
    let open = wrong.or(visit.query.get("id")).or(changed);
    let open = open.filter(|id| mine.state.setup.screen(id).is_some());
    let now = minute.filter(|_| settings.change_every_minutes == 0);
    let now = now.and_then(|now| {
        let parts = mine.stretches(first).into_iter();
        let mut parts = parts.filter(|part| part.from <= now && now < part.to);
        parts.next()?.screens.into_iter().next()
    });
    let on = open.map(str::to_owned).or(now);

    let days = week.iter().zip(1..).map(|((id, day), number)| {
        let is_today = today == Some(*day);
        let rests = |its: &Screen| is_today && its.rests_on == today;
        let begin = match settings.screens.iter().any(rests) {
            true => "day.today".to_owned(),
            false => format!("day.on.{id}"),
        };
        let name = |style: &str| own_text(&format!("{style}.{number}"), &visit.lang);
        context! {
            id,
            is_today,
            is_here => *day == first,
            name => name("weekdays"),
            short => name("weekdays_short"),
            says => mine.day(*day, &begin),
            sheets => mine.sheets(*day, on.as_deref()),
        }
    });
    let rows = mine.state.setup.list();
    let rows = rows.map(|(its, _)| row(&mine, its, today, open, wrong));
    let (outs, rows): (Vec<_>, Vec<_>) = rows.partition(|(is_out, _)| *is_out);
    let only = |rows: Vec<(bool, Value)>| rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>();
    let picked = on.as_ref().and_then(|on| {
        let (its, _) = mine.state.setup.screen(on)?;
        let is_there = !its.out && mine.hidden_by(&mine.state.setup, on).is_none();
        is_there.then(|| context! { id => on, name => mine.title(on), when => mine.when(its) })
    });

    let hidden = |change: &Change| visit.hidden(change);
    let mut plan = hidden(&Change::Schedule {
        order: Vec::new(),
        when: BTreeMap::new(),
        change_every_minutes: 0,
        by_hand_minutes: 0,
    });
    if let Some((form, _)) = typed {
        // What the person has seen: not this, if the form could not be read.
        let seen = form.get("seen").unwrap_or_default();
        plan.retain(|(name, _)| name != "seen");
        plan.push(("seen".to_owned(), seen.to_owned()));
    }
    let now = hidden(&Change::Out {
        id: String::new(),
        out: true,
    });
    let least = visit.state.setup.panel.min_interval.as_secs().div_ceil(60);
    let least = u32::try_from(least).unwrap_or(u32::MAX).max(1);
    let turn = match settings.change_every_minutes {
        0 => TURN.max(least),
        minutes => minutes,
    };
    let more = json!({
        "on": on,
        "seconds": visit.state.setup.panel.normal.as_secs_f64().round(),
    });
    // There is no room for the time and these hours.
    let twelve_hours = visit.state.setup.settings.twelve_hours;
    let near = if twelve_hours { 115 } else { 85 };
    let covered = |hour: &i32| minute.is_some_and(|now| (hour * 60 - now as i32).abs() < near);
    let values = context! {
        covered => (0..=24).filter(covered).collect::<Vec<_>>(),
        scale => (0..=24).step_by(3).map(|hour| (hour, visit.hour(hour))).collect::<Vec<_>>(),
        days => days.collect::<Vec<_>>(),
        rows => only(rows),
        outs => only(outs),
        picked,
        order => settings.screens.iter().map(|its| its.id.clone()).collect::<Vec<_>>(),
        plan,
        now,
        // The small form comes again as it was.
        small => refused.filter(|(form, _)| !is_schedule(form)).map(|(form, _)| form.fields()),
        versions => versions(visit, &mine, &week, first),
        clock_now => minute.map(|minute| (at(minute, minute), visit.clock_at(minute))),
        is_turns => settings.change_every_minutes > 0,
        least,
        turn,
        by_hand => by_hand(visit, settings.by_hand_minutes),
        data => mine.data(&["schedule", "saved", "silent"], more),
    };
    Some(visit.render("schedule.html", values))
}

/// A plugin in the list, and whether it is not in the schedule: taken out, or below one that is always
/// on.
fn row(
    visit: &Visit,
    its: &Screen,
    today: Option<Date>,
    open: Option<&str>,
    wrong: Option<&str>,
) -> (bool, Value) {
    let by = visit.hidden_by(&visit.state.setup, &its.id);
    let is_out = its.out || by.is_some();
    let lot = match by {
        _ if its.out => "back",
        Some(_) => "taken",
        None if today.is_some() && its.rests_on == today => "rest",
        None => "",
    };
    let parts = today
        .map(|today| visit.stretches(today))
        .unwrap_or_default();
    // Its hours stay in the form, whether it is out or not.
    let inside = Screen {
        out: false,
        ..its.clone()
    };
    let sample = visit.waiting(its).map(|(sample, _)| sample);
    let row = context! {
        id => &its.id,
        name => visit.title(&its.id),
        is_sample => matches!(sample, Some(Some(_))),
        src => sample.unwrap_or_else(|| Some(format!("/tiles/{}", escape_all(&its.id)))),
        page => format!("/plugins/{}", escape_all(&its.id)),
        is_open => open == Some(&*its.id),
        has_fields => !its.out || wrong == Some(&*its.id),
        lot,
        by => by.map(|by| visit.title(&by.id)),
        comes_today => parts.iter().any(|part| part.screens.contains(&its.id)),
        says => match &its.when {
            None if is_out => String::new(),
            when if is_out => visit.hours(when.as_ref()),
            _ => visit.when(its),
        },
        fields => visit.fields(Some(&inside)),
    };
    (is_out, row)
}

/// Pairs of minutes and words, with the number of the settings among them.
fn by_hand(visit: &Visit, saved: u32) -> Vec<Value> {
    let mut all = BY_HAND.to_vec();
    if !all.contains(&saved) {
        let place = all.iter().position(|&its| its == 0 || its > saved);
        all.insert(place.unwrap_or_default(), saved);
    }
    let words = |minutes| match minutes {
        0 => visit.text("schedule.for_ever"),
        60 => visit.text("schedule.for_hour"),
        _ => visit.text_with("schedule.for", json!({ "count": minutes })),
    };
    let all = all.into_iter();
    all.map(|minutes| context! { minutes, words => words(minutes), is_on => minutes == saved })
        .collect()
}

/// The first day on which the saved schedule and that of the form differ, from today on.
fn versions(theirs: &Visit, yours: &Visit, week: &[(String, Date)], first: Date) -> Option<Value> {
    if !matches!(theirs.refused, Some((_, Refusal::Changed))) {
        return None;
    }
    let other = |(_, day): &&(String, Date)| theirs.stretches(*day) != yours.stretches(*day);
    let (id, day) = week
        .iter()
        .filter(other)
        .min_by_key(|(_, day)| (*day - first).get_days())?;
    Some(context! {
        begin => theirs.text(&format!("day.on.{id}")),
        theirs => theirs.sheets(*day, None),
        yours => yours.sheets(*day, None),
    })
}
