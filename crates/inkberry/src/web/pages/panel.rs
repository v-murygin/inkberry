//! The page of the panel, which shows it and every plugin.

use inkberry_core::app::{Blink, Notice, Page};
use inkberry_core::i18n::Texts;
use inkberry_core::schedule::{Stretch, stretches, until};
use inkberry_core::settings::Screen;
use jiff::Timestamp;
use jiff::civil::DateTime;
use minijinja::{Value, context};
use serde_json::json;

use super::Visit;
use super::plugins::address;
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
    let no_panel = visit.no_panel();
    let lacks_panel = no_panel.is_some();
    // The panel may not have begun with the code that this phone has just asked for.
    let is_asked =
        !lacks_panel && visit.query.get("code") == Some("asked") && shown != Some(&Page::Home);
    let press = seconds(setup.refresh_time());
    let draws = visit.status.drawing.or(is_asked.then_some(press));
    let on = if is_asked { Some(&Page::Home) } else { shown };

    let (title, lead, back) = match (no_panel, draws) {
        (Some((title, lead)), _) => (title, lead, false),
        (None, Some(seconds)) => {
            let takes = visit.text_with("live.takes", json!({ "seconds": seconds }));
            (drawing(visit, on), takes, false)
        }
        (None, None) => now(visit, on),
    };
    let src = match on {
        // The panel has not begun with it.
        Some(Page::Home) if is_asked => "/img/code.svg".to_owned(),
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
    // The title says already that there is no panel.
    let panel = panel.into_iter().filter(|its| {
        let of = its.get_attr("title").unwrap_or_default();
        !lacks_panel || of.as_str() != Some(&title)
    });
    let problems: Vec<_> = plugins.into_iter().chain(panel).collect();
    let more = problems.len().saturating_sub(NAMED);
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
        problems => problems.into_iter().take(NAMED).collect::<Vec<_>>(),
        more,
        day,
        stays => setup.settings.by_hand_minutes,
        places => setup.settings.screens.iter().map(|its| place(visit, its)).collect::<Vec<_>>(),
        data => visit.data(&["live"], json!({ "status": visit.status, "press": press, "lacks_panel": lacks_panel })),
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

/// Whether the loop would show it when its time comes.
fn can_show(visit: &Visit, id: &str) -> bool {
    !visit.state.is_stopped(id) && visit.has_content(id)
}

/// Those that have a moment by the schedule: one, all that take turns, or none.
fn due(visit: &Visit, time: DateTime) -> Vec<String> {
    let parts = stretches(&visit.state.setup, time.date(), |id| can_show(visit, id));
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
            let state = &visit.state;
            let message = state.taken_over.as_ref().filter(|(its, _)| its == id);
            let lead = match (message, state.by_hand) {
                (Some((_, until)), _) => by_message(visit, id, *until),
                (None, Some(end)) => by_hand(visit, id, end),
                (None, None) => by_schedule(visit, id),
            };
            (title, lead, message.is_some() || state.by_hand.is_some())
        }
        Some(Page::Home) => home(visit),
        Some(Page::Notice(notice)) => {
            let to_do = match notice {
                Notice::Unset(missing) => format!("now.{}", missing.key()),
                _ => "now.goes_on".to_owned(),
            };
            (notice_title(visit, *notice), visit.text(&to_do), false)
        }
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
    let next = until(setup, now, |id| can_show(visit, id));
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
    let vars = json!({ "time": visit.time_of_day(time.time()), "name": name });
    visit.text_with(&format!("now.{key}{day}"), vars)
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
    let vars = json!({ "time": visit.time_of_day(end.time()), "name": name });
    visit.text_with(&format!("now.{key}"), vars)
}

/// Until when a message has the panel, and what takes it away before.
fn by_message(visit: &Visit, id: &str, until: Timestamp) -> String {
    let state = &visit.state;
    let screen = state.setup.screen(id).map(|(screen, _)| screen);
    let plugin = screen.and_then(|its| state.plugins.get(&its.plugin));
    let vars = json!({ "time": visit.time_of_day(state.setup.zone().to_datetime(until).time()) });
    let text = plugin.map(|plugin| visit.stays(plugin, "now.message", vars));
    text.unwrap_or_default()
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
    let how = until.map_or(how.clone(), |until| {
        let until = visit.text_with(
            "now.code_until",
            json!({ "time": visit.time_of_day(until.time()) }),
        );
        visit.sentences(&how, &until)
    });
    (visit.text("now.code"), how, true)
}

/// The words that the panel itself shows.
pub(super) fn notice_title(visit: &Visit, notice: Notice) -> String {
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
        .and_then(|(texts, vars)| texts.get(&format!("{}.title", notice.key()), vars));
    title.unwrap_or_default()
}

/// What became of a press that waits or has no effect: `?pressed=B&blinks=3` names the button, and
/// how many blinks there had been before.
fn said(visit: &Visit) -> String {
    let status = &visit.status;
    if status.drawing.is_some() && visit.state.waits {
        return visit.text("now.waits");
    }
    let button = visit.query.get("pressed");
    let button = button.and_then(|name| status.buttons.iter().find(|(its, _)| its == name));
    let before = visit.query.get("blinks").and_then(|its| its.parse().ok());
    let Some(((button, label), before)) = button.zip(before) else {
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
        _ if !label.is_empty() => "empty",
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
    let waiting = visit.waiting(screen);
    let waits = waiting.is_some();
    let rests = screen.rests_on.is_some() && screen.rests_on == visit.today();
    let is_out = screen.out || visit.hidden_by(setup, &screen.id).is_some();
    let draws = visit.state.draws(&screen.id).then(|| tile(&screen.id));
    let (src, note) = match waiting {
        Some(sample) => sample,
        None if is_stopped => (draws, visit.text("shelf.stopped")),
        None if rests || is_out => (draws, visit.when(screen)),
        None => (draws, String::new()),
    };
    context! {
        id => &screen.id,
        name => visit.title(&screen.id),
        src,
        is_on,
        is_off => is_stopped || visit.state.lacks_panel(),
        // Where one that only waits gets what it lacks.
        address => (waits && !is_stopped).then(|| address(&screen.id)),
        note,
    }
}
