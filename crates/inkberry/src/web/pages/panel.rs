//! The page of the panel, which shows it and every plugin.

use inkberry_core::app::{Blink, Notice, Page};
use inkberry_core::i18n::Texts;
use inkberry_core::schedule::{Stretch, hidden_by, stretches, until};
use inkberry_core::settings::Screen;
use jiff::civil::DateTime;
use minijinja::{Value, context};
use serde_json::json;

use super::Visit;
use super::start::seconds;
use crate::fetch::escape_all;
use crate::languages::layers;
use crate::plugins::own;
use crate::problems::Topic;

pub(super) const TEMPLATES: &[(&str, &str)] =
    &[("panel.html", include_str!("../../../pages/panel.html"))];
/// How many problems have their names here.
const NAMED: usize = 2;
/// After so many seconds a page without script looks what became of a press.
const LOOK_AGAIN: u32 = 3;

/// The page at `visit.path`, if it is one of these.
pub(super) fn page(visit: &Visit) -> Option<String> {
    let setup = &visit.state.setup;
    if !visit.path.is_empty() || setup.settings.screens.is_empty() {
        return None;
    }
    let shown = visit.page.as_ref();
    // The panel may not have begun with the code that this phone has just asked for.
    let is_asked = visit.query.get("code") == Some("asked") && shown != Some(&Page::Home);
    let press = seconds(setup.refresh_time());
    let draws = visit.status.drawing.or(is_asked.then_some(press));
    let on = if is_asked { Some(&Page::Home) } else { shown };

    let (title, lead, back) = match draws {
        Some(seconds) => {
            let takes = visit.text_with("live.takes", json!({ "seconds": seconds }));
            (drawing(visit, on), takes, false)
        }
        None => now(visit, on),
    };
    let src = match on {
        // The picture itself is still the one before.
        Some(Page::Screen(id)) if draws.is_some() => tile(id),
        Some(Page::Home) if draws.is_some() => "/img/code.svg".to_owned(),
        _ => format!("/picture?{}", visit.status.version),
    };
    let alt = match on {
        Some(Page::Screen(id)) => {
            visit.text_with("now.picture", json!({ "name": quoted(visit, id) }))
        }
        Some(Page::Home) => visit.text("sign_in.picture"),
        _ => title.clone(),
    };
    let said = said(visit);
    let has_pressed = visit.query.get("pressed").is_some() && said.is_empty();
    let reload = draws.or(has_pressed.then_some(LOOK_AGAIN));

    let (plugins, panel) = visit.problems();
    let count = plugins.len() + panel.len();
    let problems = plugins.into_iter().chain(panel).take(NAMED);
    let names = setup.panel.buttons.iter();
    let day = local(visit).map(|now| {
        let minute = minute(now);
        context! {
            words => visit.day(now.date(), "day.today"),
            strip => visit.strip(now.date(), minute),
            minute,
        }
    });
    let values = context! {
        title,
        lead,
        back,
        src,
        alt,
        draws,
        reload => reload.map(|seconds| format!("{seconds};url=/")),
        said,
        first => names.clone().next(),
        last => names.clone().next_back(),
        buttons => &visit.status.buttons,
        has_buttons => names.len() > 0,
        problems => problems.collect::<Vec<_>>(),
        more => count.saturating_sub(NAMED),
        day,
        stays => setup.settings.by_hand_minutes,
        places => setup.settings.screens.iter().map(|its| place(visit, its)).collect::<Vec<_>>(),
        data => visit.data(&["live"], json!({ "status": visit.status, "press": press })),
    };
    Some(visit.render("panel.html", values))
}

fn quoted(visit: &Visit, id: &str) -> String {
    visit.quoted(&visit.title(id))
}

fn tile(id: &str) -> String {
    format!("/tiles/{}", escape_all(id))
}

/// The time of the panel; none as long as the clock is not set.
fn local(visit: &Visit) -> Option<DateTime> {
    Some(visit.state.setup.zone().to_datetime(visit.now.wall?))
}

fn minute(time: DateTime) -> u32 {
    time.hour() as u32 * 60 + time.minute() as u32
}

/// Those that have a moment by the schedule: one, all that take turns, or none.
fn due(visit: &Visit, time: DateTime) -> Vec<String> {
    let parts = stretches(&visit.state.setup, time.date(), |id| {
        !visit.state.is_stopped(id)
    });
    let is_then = |part: &Stretch| (part.from..part.to).contains(&minute(time));
    let part = parts.into_iter().find(is_then);
    part.map(|part| part.screens).unwrap_or_default()
}

/// The title while the panel draws.
fn drawing(visit: &Visit, page: Option<&Page>) -> String {
    match page {
        Some(Page::Screen(id)) => {
            visit.text_with("live.draws", json!({ "name": quoted(visit, id) }))
        }
        Some(Page::Home) => visit.text("live.draws_code"),
        _ => visit.text("live.draws_some"),
    }
}

/// The title, the line below it and whether one can go back to the schedule.
fn now(visit: &Visit, page: Option<&Page>) -> (String, String, bool) {
    match page {
        Some(Page::Screen(id)) => {
            let title = visit.text_with("now.on", json!({ "name": quoted(visit, id) }));
            let hand = visit.state.by_hand;
            let lead = match hand {
                Some(end) => by_hand(visit, id, end),
                None => by_schedule(visit, id),
            };
            (title, lead, hand.is_some())
        }
        Some(Page::Home) => home(visit),
        Some(Page::Notice(notice)) => (
            notice_title(visit, *notice),
            visit.text("now.goes_on"),
            false,
        ),
        None => (visit.text("now.first"), visit.text("now.goes_on"), false),
    }
}

/// Until when the plugin on the panel stays by the schedule, and what comes then.
fn by_schedule(visit: &Visit, id: &str) -> String {
    let setup = &visit.state.setup;
    let Some(now) = local(visit) else {
        return visit.text("now.goes_on");
    };
    if due(visit, now).len() > 1 {
        let minutes = setup.settings.change_every_minutes;
        return visit.text_with("live.turns", json!({ "minutes": minutes }));
    }
    let next = until(setup, now, |id| !visit.state.is_stopped(id));
    let (key, time, name) = match &next {
        Some((_, next)) if *next == [id] => return visit.text("now.all_day"),
        Some((time, next)) => match &next[..] {
            [next] => ("until", time, quoted(visit, next)),
            _ => ("until_turns", time, String::new()),
        },
        None => return visit.text("now.all_day"),
    };
    let day = if time.date() == now.date() {
        ""
    } else {
        "_tomorrow"
    };
    let vars = json!({ "time": clock(*time), "name": name });
    visit.text_with(&format!("now.{key}{day}"), vars)
}

fn clock(time: DateTime) -> String {
    time.strftime("%H:%M").to_string()
}

/// `end` is that of `App::by_hand`.
fn at(visit: &Visit, end: std::time::Duration) -> Option<DateTime> {
    let wall = visit.now.wall? + end.saturating_sub(visit.now.steady);
    Some(visit.state.setup.zone().to_datetime(wall))
}

fn by_hand(visit: &Visit, id: &str, end: Option<std::time::Duration>) -> String {
    let Some(end) = end.and_then(|end| at(visit, end)) else {
        return visit.text("now.hand_stays");
    };
    let next = due(visit, end);
    let (key, name) = match &next[..] {
        [next] if next == id => ("hand_same", String::new()),
        [next] => ("hand", quoted(visit, next)),
        _ => ("hand_open", String::new()),
    };
    let vars = json!({ "time": clock(end), "name": name });
    visit.text_with(&format!("now.{key}"), vars)
}

fn home(visit: &Visit) -> (String, String, bool) {
    let Some(code) = visit.code else {
        return (visit.text("now.home"), visit.text("now.home_how"), true);
    };
    let (address, name) = &visit.state.door;
    let port = address.as_ref().and_then(|its| its.rsplit_once(':'));
    let how = match port {
        Some((_, port)) => {
            let vars = json!({ "address": format!("{name}.local:{port}") });
            visit.text_with("now.code_how", vars)
        }
        None => visit.text("now.no_network"),
    };
    let until = code.until.and_then(|until| at(visit, until));
    let until = until
        .map(|until| visit.text_with("now.code_until", json!({ "time": clock(until) })))
        .unwrap_or_default();
    let how = format!("{how} {until}").trim_end().to_owned();
    (visit.text("now.code"), how, true)
}

/// The words that the panel itself shows.
fn notice_title(visit: &Visit, notice: Notice) -> String {
    let key = match notice {
        Notice::Start => "start",
        Notice::NoClock => "no_clock",
        Notice::NoData => "no_data",
        Notice::Broken => "broken",
    };
    let topics = visit.state.problems.iter().map(|its| &its.topic);
    let mut broken = topics.filter_map(|topic| match topic {
        Topic::Screen(id) => Some(visit.title(id)),
        _ => None,
    });
    let vars = json!({ "screen": broken.next() });
    let texts = own().into_iter().find(|its| its.manifest.id == "notice");
    let texts = texts.and_then(|its| Texts::new(&layers(&its.texts, &visit.lang)).ok());
    let title = texts
        .zip(vars.as_object())
        .and_then(|(texts, vars)| texts.get(&format!("{key}.title"), vars));
    title.unwrap_or_default()
}

/// What became of a press without effect: `?pressed=B&blinks=3` names the button, and how many
/// blinks there had been before.
fn said(visit: &Visit) -> String {
    let status = &visit.status;
    let button = visit.query.get("pressed");
    let button = button.filter(|name| status.buttons.iter().any(|(its, _)| its == name));
    let before = visit.query.get("blinks").and_then(|its| its.parse().ok());
    let Some((button, before)) = button.zip(before) else {
        return String::new();
    };
    if status.blinks <= before {
        return String::new();
    }
    let name = visit.page.as_ref().and_then(|page| page.screen());
    let vars = json!({ "button": button, "name": name.map(|id| quoted(visit, id)) });
    let key = match status.blink {
        Some(Blink::Failed) => "failed",
        _ if status.drawing.is_some() => "busy",
        _ if name.is_some() => "nothing",
        _ => "nothing_here",
    };
    visit.text_with(&format!("now.{key}"), vars)
}

/// A place on the shelf.
fn place(visit: &Visit, screen: &Screen) -> Value {
    let setup = &visit.state.setup;
    let is_on = visit.status.screen.as_ref() == Some(&screen.id);
    let is_stopped = visit.state.is_stopped(&screen.id);
    let rests = screen.rests_on.is_some() && screen.rests_on == visit.today();
    let is_out = screen.out || hidden_by(setup, &screen.id).is_some();
    let note = match is_stopped {
        true => visit.text("shelf.stopped"),
        false if rests || is_out => visit.when(screen),
        false => String::new(),
    };
    context! {
        id => &screen.id,
        name => visit.title(&screen.id),
        src => visit.state.draws(&screen.id).then(|| tile(&screen.id)),
        is_on,
        is_stopped,
        note,
    }
}
