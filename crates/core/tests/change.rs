//! Changes of the settings: two phones at once, and forms that do not show everything.

use std::collections::BTreeMap;
use std::sync::Arc;

use inkberry_core::Map;
use inkberry_core::app::Setup;
use inkberry_core::change::{Change, Edit, MOST_CALENDARS, Refusal, SignIn};
use inkberry_core::data::Place;
use inkberry_core::image::Palette;
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::known;
use inkberry_core::settings::{
    Account, Calendar, Fingerprint, Hours, Link, Margins, Role, Screen, Secret, Settings, Source,
    Turn, Weekday,
};
use jiff::civil::time;
use serde_json::json;

const LANGS: [&str; 2] = ["en", "ru"];
const MARGINS: Margins = Margins {
    top: 3,
    right: 12,
    bottom: 5,
    left: 10,
};
const THEMES: [&str; 2] = ["plain", "loud"];

/// `card` has looks, views and the weather, `weather` and `today` have the weather.
fn manifest(id: &str) -> Arc<Manifest> {
    let more = match id {
        "card" => {
            "uses = [\"weather\"]\nviews = [\"days\", \"hours\"]\n\
             looks = [\"plain\", \"loud\", \"glass\"]\n"
        }
        "weather" | "today" => "uses = [\"weather\"]\n",
        _ => "",
    };
    let text = format!(
        "id = \"{id}\"\napi = 0\nname = \"x\"\nupdate = \"1h\"\n{more}\
        [[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"\"\n\
        [[settings]]\nkey = \"size\"\ntype = \"choice\"\noptions = [\"s\", \"l\"]\ndefault = \"s\"\n\
        [[settings]]\nkey = \"color\"\ntype = \"bool\"\ndefault = false\nneeds = \"color\"\n"
    );
    Arc::new(Manifest::parse(&text).unwrap())
}

fn map(value: serde_json::Value) -> Map {
    serde_json::from_value(value).unwrap()
}

fn screen(id: &str) -> Screen {
    Screen {
        id: id.to_owned(),
        plugin: "card".to_owned(),
        settings: map(json!({ "text": "old", "color": true, "later": [1] })),
        ..Screen::default()
    }
}

/// The screens a, b and c on a panel with the buttons A to D.
fn setup() -> Setup {
    let plugins = ["card", "weather", "tasks", "calendar"].map(|id| (id.to_owned(), manifest(id)));
    Setup {
        settings: Settings {
            screens: ["a", "b", "c"].map(screen).into(),
            ..Settings::default()
        },
        plugins: plugins.into(),
        panel: known()[0].panel(Turn::None),
    }
}

fn berlin() -> Place {
    Place {
        name: "Berlin".to_owned(),
        latitude: 52.52,
        longitude: 13.41,
        time_zone: "Europe/Berlin".to_owned(),
    }
}

fn place(place: Place, region: &str) -> Change {
    let region = Some(region.to_owned());
    Change::Place { place, region }
}

fn text(id: &str, text: &str) -> Change {
    edit_of(id, json!({ "text": text }))
}

fn edit_of(id: &str, settings: serde_json::Value) -> Change {
    Change::Screen {
        id: Some(id.to_owned()),
        plugin: "card".to_owned(),
        name: None,
        view: None,
        out: None,
        when: None,
        theme: None,
        place: None,
        imperial: None,
        secrets: BTreeMap::new(),
        settings: map(settings),
    }
}

fn add(plugin: &str) -> Change {
    Change::Screen {
        id: None,
        plugin: plugin.to_owned(),
        name: None,
        view: None,
        out: None,
        when: None,
        theme: None,
        place: None,
        imperial: None,
        secrets: BTreeMap::new(),
        settings: Map::new(),
    }
}

/// Changes the look and the hours alone.
fn timed(theme: Option<&str>, when: Option<Option<Hours>>) -> Change {
    let mut change = edit_of("a", json!({}));
    if let Change::Screen {
        theme: its,
        when: hours,
        ..
    } = &mut change
    {
        (*its, *hours) = (theme.map(str::to_owned), when);
    }
    change
}

fn mondays() -> Hours {
    Hours {
        days: vec![Weekday::Mon],
        ..Hours::default()
    }
}

/// A new screen of this plugin.
fn new_with(
    plugin: &str,
    name: Option<&str>,
    view: Option<&str>,
    theme: Option<&str>,
    place: Option<Place>,
) -> Change {
    Change::Screen {
        id: None,
        plugin: plugin.to_owned(),
        name: name.map(str::to_owned),
        view: view.map(str::to_owned),
        out: None,
        when: None,
        theme: theme.map(str::to_owned),
        place: place.map(Some),
        imperial: None,
        secrets: BTreeMap::new(),
        settings: Map::new(),
    }
}

fn remove(id: &str) -> Change {
    Change::Remove { id: id.to_owned() }
}

fn order(ids: &[&str]) -> Change {
    schedule(ids, BTreeMap::new())
}

fn schedule(ids: &[&str], when: BTreeMap<String, Option<Hours>>) -> Change {
    Change::Schedule {
        order: ids.iter().map(|&id| id.to_owned()).collect(),
        when,
        change_every_minutes: 0,
        by_hand_minutes: 10,
    }
}

fn buttons(roles: &[(&str, Role)]) -> Change {
    let roles = roles.iter().cloned();
    Change::Buttons {
        roles: roles.map(|(name, role)| (name.to_owned(), role)).collect(),
        labels: true,
    }
}

fn opens(id: &str) -> Role {
    Role::Screen(id.to_owned())
}

/// A form that was made from the settings of `made`.
fn form(made: &Setup, change: Change) -> Edit {
    let seen = change.seen(&made.settings);
    Edit { change, seen }
}

fn apply(setup: &Setup, edit: Edit) -> Result<Settings, Refusal> {
    edit.apply(setup, &LANGS, &THEMES)
}

/// The setup after a form that was made just before.
fn after(setup: &Setup, change: Change) -> Setup {
    let settings = apply(setup, form(setup, change)).unwrap();
    let setup = setup.clone();
    Setup { settings, ..setup }
}

fn ids(settings: &Settings) -> Vec<&str> {
    let screens = settings.screens.iter();
    screens.map(|screen| screen.id.as_str()).collect()
}

#[test]
fn different_things_do_not_meet() {
    let start = setup();
    let lang = Change::Language {
        lang: "ru".to_owned(),
        imperial: None,
        twelve_hours: None,
    };
    for (first, second) in [
        (timed(Some("loud"), None), place(berlin(), "DE")),
        (text("a", "new"), text("b", "new")),
        (text("b", "new"), order(&["c", "b", "a"])),
        (order(&["c", "b", "a"]), text("b", "new")),
        (add("card"), add("card")),
        (add("card"), text("a", "new")),
        (lang, place(berlin(), "US")), // which brings the units
    ] {
        let one = after(&start, first.clone());
        let both = apply(&one, form(&start, second.clone())).unwrap();
        assert_ne!(both, one.settings, "{second:?}");
        let other = after(&start, second);
        assert_eq!(
            both,
            after(&other, first.clone()).settings,
            "{first:?} is lost"
        );
    }

    // The setup turns the panel with a form that has no margins.
    let panel = |rotation, margins| Change::Panel {
        rotation,
        fast: None,
        light: None,
        margins,
    };
    let one = after(&start, panel(Turn::None, Some(MARGINS)));
    let both = apply(&one, form(&start, panel(Turn::Half, None))).unwrap();
    assert_eq!((both.rotation, both.margins), (Turn::Half, MARGINS));
}

#[test]
fn the_same_thing_meets() {
    let start = setup();
    let hung = |rotation, margins| Change::Panel {
        rotation,
        fast: Some(true),
        light: Some(true),
        margins,
    };
    let panel = |rotation| hung(rotation, None);
    for (first, second) in [
        (text("a", "one"), text("a", "two")),
        (order(&["b", "a", "c"]), order(&["c", "b", "a"])),
        (
            buttons(&[("B", Role::Refresh)]),
            buttons(&[("C", Role::Nothing)]),
        ),
        (text("a", "one"), remove("a")),
        (timed(Some("loud"), None), timed(Some("plain"), None)),
        (panel(Turn::Half), panel(Turn::Left)),
        (
            hung(Turn::None, Some(MARGINS)),
            hung(Turn::None, Some(Margins { top: 1, ..MARGINS })),
        ),
    ] {
        let one = after(&start, first);
        let late = form(&start, second.clone());
        assert_eq!(apply(&one, late), Err(Refusal::Changed), "{second:?}");
        let both = after(&one, second.clone());
        assert_ne!(both.settings, one.settings, "{second:?}");

        // Whoever sends the same twice has no conflict with themselves.
        let again = form(&one, second);
        assert_eq!(apply(&both, again), Ok(both.settings.clone()));
    }

    let more = after(&start, add("card"));
    let late = form(&start, order(&["c", "b", "a"]));
    assert_eq!(apply(&more, late), Err(Refusal::Changed));
}

fn hours_of(hours: Hours) -> Option<Option<Hours>> {
    Some(Some(hours))
}

/// The same change for another screen of `card`.
fn of(id: Option<&str>, mut change: Change) -> Change {
    if let Change::Screen { id: its, .. } = &mut change {
        *its = id.map(str::to_owned);
    }
    change
}

fn rest(id: &str) -> Change {
    Change::Rest {
        id: id.to_owned(),
        day: "2026-12-29".parse().ok(),
    }
}

fn take_out(id: &str) -> Change {
    Change::Out {
        id: id.to_owned(),
        out: true,
    }
}

#[test]
fn the_schedule_is_one_change() {
    let start = setup();
    let morning = |days: &[Weekday]| Hours {
        days: days.to_vec(),
        from: time(6, 0, 0, 0),
        to: time(9, 0, 0, 0),
    };
    let all = |days: &[Weekday], every, by_hand| Change::Schedule {
        order: ["c", "b", "a"].map(str::to_owned).into(),
        when: [
            ("c".to_owned(), Some(mondays())),
            ("b".to_owned(), Some(morning(days))),
        ]
        .into(),
        change_every_minutes: every,
        by_hand_minutes: by_hand,
    };
    let new = after(&start, all(&[Weekday::Tue], 3, 1440)).settings;
    assert_eq!(ids(&new), ["c", "b", "a"]);
    let whens: Vec<_> = new.screens.iter().map(|its| its.when.clone()).collect();
    let tuesdays = morning(&[Weekday::Tue]);
    assert_eq!(whens, [Some(mondays()), Some(tuesdays), None]);
    assert_eq!((new.change_every_minutes, new.by_hand_minutes), (3, 1440));

    let refused = apply(&start, form(&start, all(&[], 3, 1440)));
    let field = "days.b".to_owned();
    let reason = "no_day";
    assert_eq!(refused, Err(Refusal::Wrong { field, reason }));

    // Every day is kept as no day at all.
    use Weekday::{Fri, Mon, Sat, Sun, Thu, Tue, Wed};
    let week = [Mon, Tue, Wed, Thu, Fri, Sat, Sun];
    let new = after(&start, all(&week, 0, 0)).settings;
    assert_eq!(new.screens[1].when, Some(morning(&[])));
}

#[test]
fn the_schedule_meets_hours_and_nothing_else() {
    let start = setup();
    let mondays_for =
        |id: &str| schedule(&["a", "b", "c"], [(id.to_owned(), Some(mondays()))].into());
    let open = mondays_for("a");
    let mut name = text("b", "old");
    if let Change::Screen { name: its, .. } = &mut name {
        *its = Some("Mine".to_owned());
    }
    for other in [
        timed(Some("loud"), None),
        text("b", "new"),
        name,
        rest("a"),
        take_out("b"),
    ] {
        let one = after(&start, other.clone());
        let both = apply(&one, form(&start, open.clone())).unwrap();
        assert_ne!(both, one.settings);
        let other_way = after(&after(&start, open.clone()), other.clone());
        assert_eq!(both, other_way.settings, "{other:?}");
    }

    // What a dialog does counts from any page, however old.
    let changed = after(&start, text("a", "new"));
    for now in [rest("a"), take_out("a")] {
        let both = apply(&changed, form(&start, now.clone())).unwrap();
        assert_eq!(both, after(&changed, now).settings);
    }
    let rests = after(&start, rest("a"));
    let both = apply(&rests, form(&start, text("a", "new"))).unwrap();
    assert_eq!(both.screens[0].rests_on, "2026-12-29".parse().ok());

    // The hours of one that is not named stay.
    let timed_b = after(&start, of(Some("b"), timed(None, hours_of(mondays()))));
    let new = after(&timed_b, schedule(&["b", "a", "c"], BTreeMap::new()));
    assert_eq!(new.settings.screens, timed_b.settings.screens);

    let hours = timed(None, hours_of(mondays()));
    for other in [
        hours.clone(),
        add("card"),
        remove("c"),
        order(&["b", "a", "c"]),
    ] {
        let one = after(&start, other.clone());
        let late = apply(&one, form(&start, mondays_for("b")));
        assert_eq!(late, Err(Refusal::Changed), "{other:?}");
    }
    let one = after(&start, open);
    let tuesdays = Hours {
        days: vec![Weekday::Tue],
        ..Hours::default()
    };
    let late = timed(None, hours_of(tuesdays));
    let late = apply(&one, form(&start, late));
    assert_eq!(late, Err(Refusal::Changed));
    let of_b = form(&start, text("b", "new"));
    assert!(apply(&one, of_b).is_ok());
}

#[test]
fn hours_move_a_plugin_up() {
    let with_hours = |ids: &[&str]| {
        let mut setup = setup();
        for screen in &mut setup.settings.screens {
            screen.when = ids.contains(&&*screen.id).then(mondays);
        }
        setup
    };
    let both_ways = |start: &Setup, id: &str, when: Option<Hours>| {
        let shown = ids(&start.settings);
        let by_schedule = schedule(&shown, [(id.to_owned(), when.clone())].into());
        let by_page = of(Some(id), timed(None, Some(when)));
        let new = after(start, by_schedule).settings;
        assert_eq!(new, after(start, by_page).settings);
        ids(&new).join(" ")
    };
    let hours = || Some(mondays());
    assert_eq!(both_ways(&setup(), "c", hours()), "c a b");
    assert_eq!(both_ways(&setup(), "a", hours()), "a b c");
    // No higher than needed: who had hours before keeps its place above.
    assert_eq!(both_ways(&with_hours(&["a"]), "c", hours()), "a c b");
    let first = after(&with_hours(&["b"]), order(&["c", "b", "a"]));
    assert_eq!(both_ways(&first, "c", hours()), "c b a");
    // Hours that it has already, or loses, move nothing.
    let sundays = Some(Hours {
        days: vec![Weekday::Sun],
        ..Hours::default()
    });
    assert_eq!(both_ways(&with_hours(&["c"]), "c", sundays), "a b c");
    assert_eq!(both_ways(&with_hours(&["a"]), "a", None), "a b c");
    // One that is out takes no time from others.
    let without_a = after(&setup(), take_out("a"));
    assert_eq!(both_ways(&without_a, "c", hours()), "a c b");
    // All day and every day is no time of its own.
    use Weekday::{Fri, Mon, Sat, Sun, Thu, Tue, Wed};
    let always = Some(Hours {
        days: vec![Mon, Tue, Wed, Thu, Fri, Sat, Sun],
        ..Hours::default()
    });
    assert_eq!(both_ways(&setup(), "c", always), "a b c");

    let two = ["b", "c"].map(|id| (id.to_owned(), hours()));
    let new = after(&setup(), schedule(&["a", "c", "b"], two.into()));
    assert_eq!(ids(&new.settings), ["c", "b", "a"]);
    let new = after(&setup(), of(None, timed(None, Some(hours()))));
    assert_eq!(ids(&new.settings), ["card", "a", "b", "c"]);
}

#[test]
fn a_removed_screen_stays_removed() {
    let start = setup();
    let gone = after(&start, remove("a"));
    assert_eq!(ids(&gone.settings), ["b", "c"]);
    for made in [&start, &gone] {
        let late = form(made, text("a", "new"));
        assert_eq!(apply(&gone, late), Err(Refusal::Changed));
        let again = form(made, remove("a"));
        assert_eq!(apply(&gone, again), Ok(gone.settings.clone()));
    }
}

#[test]
fn uninstalling_takes_every_copy_and_its_buttons() {
    let mut start = setup();
    start.settings.screens[1].plugin = "weather".to_owned();
    let start = after(
        &start,
        buttons(&[("B", opens("a")), ("C", opens("b")), ("D", Role::Refresh)]),
    );
    let card = || Change::Uninstall {
        plugin: "card".to_owned(),
    };
    let gone = after(&start, card());
    assert_eq!(ids(&gone.settings), ["b"]);
    let left = [("C", opens("b")), ("D", Role::Refresh)];
    let left = left.map(|(name, role)| (name.to_owned(), role));
    assert_eq!(gone.settings.buttons, left.into());
    // Twice is no conflict, and neither is a screen that somebody has added meanwhile.
    assert_eq!(after(&gone, card()).settings, gone.settings);
    let more = after(&start, add("card"));
    let late = apply(&more, form(&start, card())).unwrap();
    assert_eq!(ids(&late), ["b"]);
}

#[test]
fn uninstalling_what_nobody_uses_changes_nothing() {
    let start = after(&setup(), buttons(&[("B", opens("a"))]));
    for plugin in ["weather", "gone", ""] {
        let plugin = plugin.to_owned();
        let same = after(&start, Change::Uninstall { plugin });
        assert_eq!(same.settings, start.settings);
    }
}

#[test]
fn what_a_form_does_not_show_stays() {
    let mut start = setup();
    let settings = &mut start.settings;
    (settings.fast, settings.light, settings.imperial) = (false, false, true);
    let others = [("E", Role::Refresh), ("B", Role::Nothing)];
    settings.buttons = others
        .map(|(name, role)| (name.to_owned(), role))
        .into_iter()
        .collect();
    start.panel.palette = Palette::Mono;

    let new = after(
        &start,
        Change::Panel {
            rotation: Turn::Right,
            fast: None,
            light: None,
            margins: None,
        },
    );
    let expected = Settings {
        rotation: Turn::Right,
        ..start.settings.clone()
    };
    assert_eq!(new.settings, expected);

    let new = after(
        &start,
        Change::Language {
            lang: "ru".to_owned(),
            imperial: None,
            twelve_hours: None,
        },
    );
    let expected = Settings {
        lang: Some("ru".to_owned()),
        ..start.settings.clone()
    };
    assert_eq!(new.settings, expected);

    let new = after(&start, buttons(&[("C", opens("b"))])).settings;
    let expected = [("C", opens("b")), ("E", Role::Refresh)];
    let expected = expected.map(|(name, role)| (name.to_owned(), role));
    assert_eq!(new.buttons, expected.into());

    let new = after(&start, edit_of("a", json!({ "text": "new", "size": "l" }))).settings;
    let expected = json!({ "text": "new", "size": "l", "color": true, "later": [1] });
    assert_eq!(new.screens[0].settings, map(expected));

    let full = Screen {
        name: Some("Mine".to_owned()),
        when: Some(mondays()),
        theme: Some("loud".to_owned()),
        view: Some("hours".to_owned()),
        place: Some(berlin()),
        imperial: Some(true),
        rests_on: "2026-12-29".parse().ok(),
        out: true,
        ..screen("a")
    };
    start.settings.screens[0] = full.clone();
    let new = after(&start, text("a", "old")).settings;
    assert_eq!(new.screens[0], full);
}

#[test]
fn a_place_like_the_panels_is_none_of_its_own() {
    let place_of = |setup: &Setup| setup.settings.screens[0].place.clone();
    let own = |place| {
        let mut change = text("a", "old");
        if let Change::Screen { place: its, .. } = &mut change {
            *its = Some(Some(place));
        }
        change
    };
    let start = after(&setup(), place(berlin(), "DE"));
    let paris = || Place {
        name: "Paris".to_owned(),
        latitude: 48.86,
        longitude: 2.35,
        time_zone: "Europe/Paris".to_owned(),
    };
    assert_eq!(place_of(&after(&start, own(berlin()))), None);
    let away = after(&start, own(paris()));
    assert_eq!(place_of(&away), Some(paris()));
    // The panel moves, the screen does not.
    let moved = after(&away, place(paris(), "FR"));
    assert_eq!(place_of(&moved), Some(paris()));
}

#[test]
fn units_of_ones_own() {
    let own = |units| {
        let mut change = text("a", "old");
        if let Change::Screen { imperial, .. } = &mut change {
            *imperial = Some(units);
        }
        change
    };
    let units = |setup: &Setup| setup.settings.screens[0].imperial;
    let start = setup();
    assert_eq!(units(&start), None);
    // Those that somebody has chosen stay when those at home become the same, and other ones again.
    let mut metric = after(&start, own(Some(false)));
    for imperial in [false, true] {
        metric.settings.imperial = imperial;
        assert_eq!(units(&after(&metric, text("a", "new"))), Some(false));
    }
    assert_eq!(units(&after(&metric, own(None))), None);

    let mut start = start;
    for plugin in start.plugins.values_mut() {
        Arc::make_mut(plugin).uses.clear();
    }
    let edit = |change: Change| Edit {
        seen: change.seen(&start.settings),
        change,
    };
    let refused = edit(own(Some(true))).apply(&start, &LANGS, &THEMES);
    let wrong = Refusal::Wrong {
        field: "units".to_owned(),
        reason: "unknown",
    };
    assert_eq!(refused, Err(wrong));
    assert!(edit(own(None)).apply(&start, &LANGS, &THEMES).is_ok());
}

#[test]
fn a_change_does_what_it_says() {
    let start = setup();
    let hours = mondays();
    let named = |name: &str, when, place| Change::Screen {
        id: Some("b".to_owned()),
        plugin: "card".to_owned(),
        name: Some(name.to_owned()),
        view: Some("hours".to_owned()),
        out: Some(true),
        when: Some(when),
        theme: Some("loud".to_owned()),
        place: Some(place),
        imperial: None,
        secrets: BTreeMap::new(),
        settings: Map::new(),
    };
    let all = after(&start, named("Mine", Some(hours.clone()), Some(berlin())));
    let expected = Screen {
        name: Some("Mine".to_owned()),
        view: Some("hours".to_owned()),
        out: true,
        when: Some(hours.clone()),
        theme: Some("loud".to_owned()),
        place: Some(berlin()),
        ..screen("b")
    };
    assert_eq!(all.settings.screens[0], expected); // above `a`, which is always on
    let less = after(&all, named(" ", None, None));
    let expected = Screen {
        name: None,
        when: None,
        place: None,
        ..expected
    };
    assert_eq!(less.settings.screens[0], expected);

    let new = after(
        &all,
        Change::Schedule {
            order: ["c", "a", "b"].map(str::to_owned).into(),
            // The hours of `a` are not named, and those of `b` go.
            when: [("c", Some(hours.clone())), ("b", None)]
                .map(|(id, when)| (id.to_owned(), when))
                .into(),
            change_every_minutes: 5,
            by_hand_minutes: 0,
        },
    );
    let [b, a, c] = &all.settings.screens[..] else {
        unreachable!()
    };
    let timed = |screen: &Screen, when| Screen {
        when,
        ..screen.clone()
    };
    let expected = Settings {
        screens: vec![timed(c, Some(hours)), a.clone(), timed(b, None)],
        change_every_minutes: 5,
        by_hand_minutes: 0,
        ..all.settings.clone()
    };
    assert_eq!(new.settings, expected);

    let today = "2026-12-29".parse().unwrap();
    let id = || "a".to_owned();
    let rests = after(
        &start,
        Change::Rest {
            id: id(),
            day: Some(today),
        },
    );
    assert_eq!(rests.settings.screens[0].rests_on, Some(today));
    let is_out = after(
        &start,
        Change::Out {
            id: id(),
            out: true,
        },
    );
    assert!(is_out.settings.screens[0].out);
    assert_eq!(
        after(
            &rests,
            Change::Rest {
                id: id(),
                day: None
            }
        ),
        start
    );
    assert_eq!(
        after(
            &is_out,
            Change::Out {
                id: id(),
                out: false
            }
        ),
        start
    );

    let new = after(
        &start,
        Change::Panel {
            rotation: Turn::None,
            fast: Some(false),
            light: Some(false),
            margins: Some(MARGINS),
        },
    );
    let expected = Settings {
        fast: false,
        light: false,
        margins: MARGINS,
        ..start.settings.clone()
    };
    assert_eq!(new.settings, expected);

    let new = after(&start, Change::Zone("Europe/Paris".to_owned()));
    assert_eq!(new.settings.time_zone.as_deref(), Some("Europe/Paris"));
}

#[test]
fn wrong_fields_are_named() {
    let start = setup();
    let lang = Change::Language {
        lang: "xx".to_owned(),
        imperial: None,
        twelve_hours: None,
    };
    let at = |latitude, longitude| {
        let place = Place {
            latitude,
            longitude,
            ..berlin()
        };
        self::place(place, "DE")
    };
    let with = |settings| edit_of("a", settings);
    let named = |name: &str, time_zone: &str| {
        let place = Place {
            name: name.to_owned(),
            time_zone: time_zone.to_owned(),
            ..berlin()
        };
        self::place(place, "DE")
    };
    let minutes = |change_every_minutes, by_hand_minutes| Change::Schedule {
        order: ["a", "b", "c"].map(str::to_owned).into(),
        when: BTreeMap::new(),
        change_every_minutes,
        by_hand_minutes,
    };
    after(&start, minutes(720, 1440));
    let long = "ж".repeat(1001);
    let margins = |margins| Change::Panel {
        rotation: Turn::None,
        fast: None,
        light: None,
        margins: Some(margins),
    };
    let most = Margins {
        left: 15,
        ..MARGINS
    };
    after(&start, margins(most));
    let mut cases = vec![
        (
            margins(Margins { top: 16, ..MARGINS }),
            "margin.top",
            "millimetres",
        ),
        (
            margins(Margins {
                left: 16,
                ..MARGINS
            }),
            "margin.left",
            "millimetres",
        ),
        (lang, "lang", "unknown"),
        (Change::Zone("Europe/xx".to_owned()), "time_zone", "unknown"),
        (Change::Zone(String::new()), "time_zone", "unknown"),
        (named("x", "Europe/xx"), "time_zone", "unknown"),
        (named(&long, "Europe/Berlin"), "place", "too_long"),
        (place(berlin(), "de"), "region", "unknown"),
        (place(berlin(), "Germany"), "region", "unknown"),
        (add("xx"), "plugin", "unknown"),
        (buttons(&[("A", Role::Nothing)]), "buttons.A", "first"),
        (buttons(&[("E", Role::Nothing)]), "buttons.E", "unknown"),
        (buttons(&[("B", Role::Action(0))]), "buttons.B", "unknown"),
        (buttons(&[("B", opens("xx"))]), "buttons.B", "unknown"),
        (order(&["a", "b", "xx"]), "order", "unknown"),
        (order(&["a", "b", "b"]), "order", "unknown"),
        (order(&["a", "b"]), "order", "unknown"),
        (order(&["a", "b", "c", "a"]), "order", "unknown"),
        (timed(Some("xx"), None), "theme", "unknown"),
        (timed(None, Some(Some(Hours::default()))), "days", "no_day"),
        (
            schedule(
                &["a", "b", "c"],
                [("b".to_owned(), Some(Hours::default()))].into(),
            ),
            "days.b",
            "no_day",
        ),
        (
            new_with("card", Some(&"ж".repeat(41)), None, None, None),
            "name",
            "too_long",
        ),
        (
            new_with("card", None, Some("weeks"), None, None),
            "view",
            "unknown",
        ),
        // One of a newer program, and one that this plugin does not have.
        (
            new_with("card", None, None, Some("glass"), None),
            "theme",
            "unknown",
        ),
        (
            new_with("tasks", None, None, Some("plain"), None),
            "theme",
            "unknown",
        ),
        (
            new_with("tasks", None, None, None, Some(berlin())),
            "place",
            "unknown",
        ),
        (minutes(2, 10), "change_every_minutes", "out_of_range"), // the panel needs three
        (minutes(721, 10), "change_every_minutes", "out_of_range"),
        (minutes(0, 1441), "by_hand_minutes", "out_of_range"),
        (with(json!({ "size": "xl" })), "settings.size", "unknown"),
        (with(json!({ "text": 5 })), "settings.text", "unknown"),
        (with(json!({ "later": 5 })), "settings.later", "unknown"),
        (with(json!({ "text": long })), "settings.text", "too_long"),
    ];
    for (latitude, longitude) in [
        (91.0, 0.0),
        (-91.0, 0.0),
        (0.0, 181.0),
        (f64::NAN, 0.0),
        (0.0, f64::INFINITY),
    ] {
        cases.push((at(latitude, longitude), "place", "out_of_range"));
    }
    let mut another = add("weather");
    if let Change::Screen { id, .. } = &mut another {
        *id = Some("a".to_owned());
    }
    cases.push((another, "plugin", "unknown"));
    for (change, field, reason) in cases {
        let field = field.to_owned();
        let expected = Err(Refusal::Wrong { field, reason });
        assert_eq!(
            apply(&start, form(&start, change.clone())),
            expected,
            "{change:?}"
        );
    }
    let longest = json!({ "text": "ж".repeat(1000) });
    after(&start, edit_of("a", longest));
    let name = format!(" {} ", "ж".repeat(40));
    after(&start, new_with("card", Some(&name), None, None, None));

    let mut mono = setup();
    mono.panel.palette = Palette::Mono;
    let hidden = Refusal::Wrong {
        field: "settings.color".to_owned(),
        reason: "unknown",
    };
    let edit = form(&mono, edit_of("a", json!({ "color": false })));
    assert_eq!(apply(&mono, edit), Err(hidden));

    let mut full = setup();
    full.settings.screens = (1..40).map(|i| screen(&format!("s{i}"))).collect();
    let full = after(&full, add("card"));
    let many = Refusal::Wrong {
        field: "plugin".to_owned(),
        reason: "too_many",
    };
    assert_eq!(apply(&full, form(&full, add("card"))), Err(many));
}

#[test]
fn new_screens_get_free_ids() {
    let mut start = setup();
    // They are parts of addresses.
    for id in ["add", "again"] {
        start.plugins.insert(id.to_owned(), manifest(id));
        let one = after(&start, add(id));
        assert_eq!(ids(&one.settings), ["a", "b", "c", &format!("{id}-2")]);
    }

    let two = after(&after(&setup(), add("card")), add("card"));
    assert_eq!(ids(&two.settings), ["a", "b", "c", "card", "card-2"]);
    let expected = Screen {
        id: "card-2".to_owned(),
        settings: Map::new(),
        ..screen("a")
    };
    assert_eq!(two.settings.screens[4], expected);
    let free = after(&after(&two, remove("card")), add("card"));
    assert_eq!(ids(&free.settings), ["a", "b", "c", "card-2", "card"]);
}

#[test]
fn removing_a_screen_frees_its_button() {
    let roles = [("B", Role::Refresh), ("C", opens("a")), ("D", opens("b"))];
    let mut start = after(&setup(), buttons(&roles));
    let settings = &mut start.settings;
    settings.buttons.insert("E".to_owned(), opens("b")); // of another panel
    let left = after(&start, remove("b")).settings.buttons;
    let expected = [("B", Role::Refresh), ("C", opens("a"))];
    let expected = expected.map(|(name, role)| (name.to_owned(), role));
    assert_eq!(left, expected.into());
}

#[test]
fn the_first_list() {
    let mut empty = setup();
    empty.settings.screens.clear();
    // Without a place there is no weather yet.
    let late = after(&empty, Change::Start);
    assert_eq!(ids(&late.settings), ["calendar", "tasks", "weather"]);
    empty.plugins.insert("today".to_owned(), manifest("today"));
    let late = after(&empty, Change::Start);
    assert_eq!(
        ids(&late.settings),
        ["calendar", "tasks", "today", "weather"]
    );

    empty.settings.place = Some(berlin());
    let first = after(&empty, Change::Start);
    let all = ["today", "weather", "calendar", "tasks"];
    assert_eq!(ids(&first.settings), all);
    let plugins: Vec<_> = first.settings.screens.iter().map(|s| &s.plugin).collect();
    assert_eq!(plugins, all);

    let full = setup();
    assert_eq!(after(&full, Change::Start), full);
    // Two phones at the last step of the setup.
    let late = form(&empty, Change::Start);
    assert_eq!(apply(&first, late), Ok(first.settings.clone()));
}

/// Neither a country nor a language says how many hours a clock has.
#[test]
fn only_its_own_field_changes_the_clock() {
    let language = |lang: &str, twelve_hours| Change::Language {
        lang: lang.to_owned(),
        imperial: Some(true),
        twelve_hours,
    };
    let mut setup = setup();
    setup.settings.place = None;
    for twelve_hours in [false, true] {
        let chosen = after(&setup, language("en", Some(twelve_hours)));
        assert_eq!(chosen.settings.twelve_hours, twelve_hours);
        for change in [language("ru", None), place(berlin(), "US")] {
            let new = after(&chosen, change).settings;
            assert_eq!(new.twelve_hours, twelve_hours);
        }
        // Somebody else has just chosen the other one.
        let late = form(&setup, language("en", Some(twelve_hours)));
        let mut other = setup.clone();
        other.settings.twelve_hours = !setup.settings.twelve_hours;
        assert!(apply(&other, late).is_err());
    }
}

#[test]
fn the_place_brings_its_region() {
    let start = setup();
    let german = after(&start, place(berlin(), "DE")).settings;
    assert_eq!(german.place, Some(berlin()));
    assert_eq!(
        (german.region.as_deref(), german.imperial),
        (Some("DE"), false)
    );
    let american = after(&start, place(berlin(), "US"));
    assert!(american.settings.imperial);

    let moved = after(&after(&start, place(berlin(), "DE")), place(berlin(), "US"));
    let moved = moved.settings;
    assert_eq!(
        (moved.region.as_deref(), moved.imperial),
        (Some("US"), false)
    );

    // The old country is not that of a new place.
    let unknown = Change::Place {
        place: Place {
            name: "Somewhere".to_owned(),
            ..berlin()
        },
        region: None,
    };
    let unknown = after(&american, unknown).settings;
    assert_eq!((unknown.region, unknown.imperial), (None, true));
}

fn calendar(name: &str, link: &str) -> Calendar {
    Calendar {
        name: name.to_owned(),
        source: Source::Link(Link::new(&format!("https://a.example/{link}")).unwrap()),
    }
}

/// The calendars Home and Work. The screens `all`, `none` and `new` show all, the others name them;
/// that of `gone` is no longer there.
fn with_calendars() -> Setup {
    let manifest = "id = \"agenda\"\napi = 0\nname = \"x\"\nupdate = \"1h\"\nuses = [\"calendars\"]\n\
        [[settings]]\nkey = \"text\"\ntype = \"text\"\ndefault = \"\"\n\
        [[settings]]\nkey = \"which\"\ntype = \"calendar\"\ndefault = \"\"\n";
    let mut setup = setup();
    let manifest = Arc::new(Manifest::parse(manifest).unwrap());
    setup.plugins.insert("agenda".to_owned(), manifest);
    setup.settings.calendars = vec![calendar("Home", "1"), calendar("Work", "2")];
    let screens = [
        ("all", json!({ "text": "Work" })),
        ("none", json!({ "which": [] })),
        ("home", json!({ "which": "Home" })), // written by hand
        ("work", json!({ "which": ["Work"] })),
        ("both", json!({ "which": ["Work", "Home"] })),
        ("gone", json!({ "which": ["Club"] })),
    ];
    setup.settings.screens = screens
        .map(|(id, settings)| Screen {
            id: id.to_owned(),
            plugin: "agenda".to_owned(),
            settings: map(settings),
            ..Screen::default()
        })
        .into();
    setup
}

/// Which calendars each screen asks for.
fn chosen(setup: &Setup) -> Vec<(&str, serde_json::Value)> {
    let screens = setup.settings.screens.iter();
    screens
        .map(|its| {
            let settings = setup.plugins["agenda"].settings_with(&its.settings);
            (its.id.as_str(), settings["which"].clone())
        })
        .collect()
}

fn connect(name: &str, link: &str, shown_by: &[&str]) -> Change {
    Change::Calendar {
        calendar: calendar(name, link),
        replaces: false,
        shown_by: shown_by.iter().map(|&id| id.to_owned()).collect(),
    }
}

fn new_link(name: &str, link: &str) -> Change {
    Change::Calendar {
        calendar: calendar(name, link),
        replaces: true,
        shown_by: Vec::new(),
    }
}

fn rename(name: &str, to: &str) -> Change {
    Change::RenameCalendar {
        name: name.to_owned(),
        to: to.to_owned(),
    }
}

fn disconnect(name: &str) -> Change {
    Change::RemoveCalendar {
        name: name.to_owned(),
    }
}

#[test]
fn a_new_calendar_is_shown_where_one_wants() {
    let start = with_calendars();
    let shown = ["all", "home", "gone"];
    let made = after(&start, connect(" Club 2 ", "3", &shown));
    let last = made.settings.calendars.last();
    assert_eq!(last, Some(&calendar("Club 2", "3")));
    let expected = [
        ("all", json!([])),
        ("none", json!(["Home", "Work"])),
        ("home", json!(["Home", "Club 2"])),
        ("work", json!(["Work"])),
        ("both", json!(["Work", "Home"])),
        ("gone", json!(["Club 2"])),
    ];
    assert_eq!(chosen(&made), expected);
    let screens = made.settings.screens.iter().zip(&start.settings.screens);
    let same: Vec<_> = screens.map(|(new, old)| new == old).collect();
    assert_eq!(same, [true, false, false, true, true, false]);

    // Without another one there is nothing to name.
    let mut first = with_calendars();
    first.settings.calendars.clear();
    let first = after(&first, connect("Home", "1", &[]));
    assert_eq!(chosen(&first)[0], ("all", json!([])));
}

#[test]
fn a_new_link_keeps_the_name() {
    let start = with_calendars();
    let made = after(&start, new_link("Home", "9"));
    let calendars = [calendar("Home", "9"), calendar("Work", "2")];
    assert_eq!(made.settings.calendars, calendars);
    assert_eq!(made.settings.screens, start.settings.screens);

    let late = form(&start, new_link("Home", "8"));
    assert_eq!(apply(&made, late), Err(Refusal::Changed));
    let twice = form(&start, new_link("Home", "9"));
    assert_eq!(apply(&made, twice), Ok(made.settings.clone()));
    let other = form(&start, new_link("Work", "8"));
    assert!(apply(&made, other).is_ok());
    let gone = form(&start, new_link("Club", "8"));
    assert_eq!(apply(&start, gone), Err(Refusal::Changed));
}

#[test]
fn a_new_name_is_used_everywhere() {
    let start = with_calendars();
    let made = after(&start, rename("Work", " Club "));
    let calendars = [calendar("Home", "1"), calendar("Club", "2")];
    assert_eq!(made.settings.calendars, calendars);
    let expected = [
        ("all", json!([])),
        ("none", json!([])),
        ("home", json!(["Home"])),
        ("work", json!(["Club"])),
        ("both", json!(["Club", "Home"])),
        ("gone", json!(["Club"])),
    ];
    assert_eq!(chosen(&made), expected);
    assert_eq!(made.settings.screens[0].settings["text"], "Work");

    after(&start, rename("Work", "Work"));
    let late = form(&start, rename("Work", "Office"));
    assert_eq!(apply(&made, late), Err(Refusal::Changed));
}

#[test]
fn a_calendar_is_removed() {
    let start = with_calendars();
    let made = after(&start, disconnect("Work"));
    assert_eq!(made.settings.calendars, [calendar("Home", "1")]);
    let expected = [
        ("all", json!([])),
        ("none", json!([])),
        ("home", json!(["Home"])),
        ("work", json!(["Work"])), // none, not all
        ("both", json!(["Home"])),
        ("gone", json!(["Club"])),
    ];
    assert_eq!(chosen(&made), expected);
    assert_eq!(after(&made, disconnect("Work")).settings, made.settings);

    let empty = after(&made, disconnect("Home"));
    assert_eq!(chosen(&empty)[4], ("both", json!(["Home"])));
}

#[test]
fn names_of_calendars_are_free_and_short() {
    let start = with_calendars();
    let long = "ж".repeat(41);
    for (name, reason) in [
        ("", "no_name"),
        (" ", "no_name"),
        ("Work", "taken"),
        (" Work ", "taken"),
        (&long, "too_long"),
    ] {
        for (change, field) in [
            (connect(name, "3", &[]), "name"),
            (rename("Home", name), "to"),
        ] {
            let field = field.to_owned();
            let expected = Err(Refusal::Wrong { field, reason });
            assert_eq!(apply(&start, form(&start, change)), expected, "{name:?}");
        }
    }
    let mut full = after(&start, connect(&long[2..], "3", &[]));
    for number in 4..=MOST_CALENDARS {
        full = after(&full, connect(&number.to_string(), "x", &[]));
    }
    let many = Refusal::Wrong {
        field: "name".to_owned(),
        reason: "too_many",
    };
    let edit = form(&full, connect("one more", "x", &[]));
    assert_eq!(apply(&full, edit), Err(many));
    after(&full, new_link("10", "y"));
}

/// A plugin with a secret and an address that a person types.
fn setup_with_keys() -> Setup {
    let mut setup = setup();
    let text = r#"
id = "news"
api = 1
name = "News"
update = "1h"

[[settings]]
key = "key"
type = "secret"

[[settings]]
key = "feed"
type = "address"

[[sources]]
name = "news"
load = "load.js"
every = "1h"
"#;
    let manifest = Arc::new(Manifest::parse(text).unwrap());
    setup.plugins.insert("news".to_owned(), manifest);
    setup.settings.screens.push(Screen {
        id: "news".to_owned(),
        plugin: "news".to_owned(),
        ..Screen::default()
    });
    setup
}

fn keys(feed: &str, given: &[(&str, Option<&str>)]) -> Change {
    let mut change = edit_of("news", json!({ "feed": feed }));
    if let Change::Screen {
        plugin, secrets, ..
    } = &mut change
    {
        *plugin = "news".to_owned();
        *secrets = given
            .iter()
            .map(|(key, secret)| {
                let secret = secret.map(|secret| Secret::new(secret).unwrap());
                (key.to_string(), secret)
            })
            .collect();
    }
    change
}

#[test]
fn a_secret_is_set_kept_and_taken_away() {
    let mut setup = setup_with_keys();
    let mut make = |change: Change| {
        let seen = change.seen(&setup.settings);
        let made = Edit { change, seen }.apply(&setup, &LANGS, &THEMES);
        setup.settings = made?;
        let screen = setup.settings.screens.last().unwrap();
        let secret = screen.secrets.get("key").map(|its| its.reveal().to_owned());
        Ok::<_, Refusal>((secret, screen.settings.clone()))
    };
    let feed = "https://a.example/feed";
    let settings = map(json!({ "feed": feed }));
    let first = Some("first".to_owned());
    let with = |secret| keys(feed, &[("key", secret)]);
    assert_eq!(
        make(with(Some("first"))),
        Ok((first.clone(), settings.clone()))
    );
    assert_eq!(make(keys(feed, &[])), Ok((first, settings.clone())));
    let second = Some("second".to_owned());
    assert_eq!(make(with(Some("second"))), Ok((second, settings.clone())));
    assert_eq!(make(with(None)), Ok((None, settings)));

    // Whoever changes the address could otherwise send the secret to a site of their own.
    assert!(make(with(Some("mine"))).is_ok());
    let kept = |made: Result<(Option<String>, Map), Refusal>| made.unwrap().0;
    let path = "https://A.example/other?a=1";
    assert_eq!(kept(make(keys(path, &[]))), Some("mine".to_owned()));
    for elsewhere in [
        "https://b.example/feed",
        "http://b.example/feed",
        "https://b.example:444/feed",
        "",
    ] {
        assert_eq!(kept(make(keys(elsewhere, &[]))), None, "{elsewhere}");
        let again = keys(elsewhere, &[("key", Some("mine"))]);
        assert_eq!(kept(make(again)), Some("mine".to_owned()));
    }

    // An older version of the plugin had it as a text, which pages show.
    let mut old = setup_with_keys();
    let screen = old.settings.screens.last_mut().unwrap();
    screen.settings.insert("key".to_owned(), json!("old"));
    let change = with(Some("new"));
    let seen = change.seen(&old.settings);
    let made = Edit { change, seen }.apply(&old, &LANGS, &THEMES).unwrap();
    assert!(!made.screens.last().unwrap().settings.contains_key("key"));

    let unknown = make(keys(feed, &[("feed", Some("x"))])).unwrap_err();
    let expected = Refusal::Wrong {
        field: "secret.feed".to_owned(),
        reason: "unknown",
    };
    assert_eq!(unknown, expected);
    let no_address = make(keys("nothing", &[])).unwrap_err();
    let expected = Refusal::Wrong {
        field: "settings.feed".to_owned(),
        reason: "no_address",
    };
    assert_eq!(no_address, expected);
}

/// It belongs to one host and port, like a secret.
#[test]
fn a_device_is_trusted_until_its_address_changes() {
    let trust = |id: &str, number: u8| Change::Trust {
        id: id.to_owned(),
        site: "nas.lan:8006".to_owned(),
        fingerprint: Fingerprint([number; 32]),
    };
    let trusted = |setup: &Setup| setup.settings.screens.last().unwrap().trusted.clone();
    let only =
        |number: u8| BTreeMap::from([("nas.lan:8006".to_owned(), Fingerprint([number; 32]))]);
    let start = after(&setup_with_keys(), keys("https://nas.lan:8006", &[]));
    let agreed = after(&start, trust("news", 1));
    assert_eq!(trusted(&agreed), only(1));
    // A page that was open before still counts.
    let open = form(&start, keys("https://nas.lan:8006/other", &[]));
    let setup = Setup {
        settings: apply(&agreed, open).unwrap(),
        ..agreed.clone()
    };
    assert_eq!(trusted(&setup), only(1));
    assert_eq!(trusted(&after(&agreed, trust("news", 2))), only(2));
    for elsewhere in ["https://nas.lan:8007", "https://b.lan:8006", ""] {
        assert!(trusted(&after(&agreed, keys(elsewhere, &[]))).is_empty());
    }
    let gone = form(&start, trust("nobody", 1));
    assert_eq!(apply(&start, gone), Err(Refusal::Changed));
}

/// Every page carries this number, so nobody can try secrets on it.
#[test]
fn what_a_page_has_seen_says_nothing_of_a_secret() {
    let seen = |secret: Option<&str>| {
        let mut setup = setup_with_keys();
        let screen = setup.settings.screens.last_mut().unwrap();
        let secret = secret.map(|secret| Secret::new(secret).unwrap());
        screen.secrets = secret
            .map(|its| ("key".to_owned(), its))
            .into_iter()
            .collect();
        keys("", &[]).seen(&setup.settings)
    };
    assert_eq!(seen(Some("one")), seen(Some("two")));
    assert_ne!(seen(Some("one")), seen(None));
}

fn account(id: &str, address: &str, password: &str) -> Account {
    Account {
        id: id.to_owned(),
        address: Link::new(address).unwrap(),
        user: "mila".to_owned(),
        password: Secret::new(password).unwrap(),
        trusted: BTreeMap::from([(
            "cloud.example:443".to_owned(),
            ["AB"; 32].join(":").parse().unwrap(),
        )]),
    }
}

const CLOUD: &str = "https://cloud.example/dav";

/// Ticks these calendars, each with its address.
fn tick(account: Account, calendars: &[(&str, &str)]) -> Change {
    let calendars = calendars.iter().map(|(name, path)| {
        let address = format!("https://cloud.example/{path}");
        ((*name).to_owned(), Link::new(&address).unwrap())
    });
    Change::Account {
        account,
        calendars: calendars.collect(),
        shown_by: vec!["home".to_owned()],
    }
}

fn refused<T>(field: &str, reason: &'static str) -> Result<T, Refusal> {
    let field = field.to_owned();
    Err(Refusal::Wrong { field, reason })
}

fn names(setup: &Setup) -> Vec<&str> {
    let calendars = setup.settings.calendars.iter();
    calendars.map(|its| its.name.as_str()).collect()
}

#[test]
fn an_account_has_the_calendars_with_a_tick() {
    let start = with_calendars();
    let both = [("Choir", "choir/"), ("Trips", "trips/")];
    let made = after(&start, tick(account("", CLOUD, "old"), &both));
    assert_eq!(names(&made), ["Home", "Work", "Choir", "Trips"]);
    assert_eq!(made.settings.accounts, [account("1", CLOUD, "old")]);
    let shown = json!(["Home", "Choir", "Trips"]);
    assert_eq!(chosen(&made)[2], ("home", shown));

    // A new password, and another choice.
    let less = [("Trips", "moved/"), ("Rowing", "rowing/")];
    let changed = after(&made, tick(account("1", CLOUD, "new"), &less));
    assert_eq!(names(&changed), ["Home", "Work", "Trips", "Rowing"]);
    assert_eq!(changed.settings.accounts, [account("1", CLOUD, "new")]);
    let shown = json!(["Home", "Trips", "Rowing"]);
    assert_eq!(chosen(&changed)[2], ("home", shown));
    let Source::Account(moved) = &changed.settings.calendars[2].source else {
        panic!("it is no longer one of the account")
    };
    assert_eq!(moved.address.url(), "https://cloud.example/moved/");

    let none = form(&made, tick(account("1", CLOUD, "new"), &[]));
    assert_eq!(apply(&made, none), refused("calendar", "none"));
    let late = form(&made, tick(account("1", CLOUD, "old"), &both));
    assert_eq!(apply(&changed, late), Err(Refusal::Changed));
    let taken = form(
        &start,
        tick(account("", CLOUD, "old"), &[("Work", "work/")]),
    );
    assert_eq!(apply(&start, taken), refused("name", "taken"));
}

#[test]
fn a_password_goes_with_the_last_calendar() {
    let both = [("Choir", "choir/"), ("Trips", "trips/")];
    let made = after(&with_calendars(), tick(account("", CLOUD, "old"), &both));
    let one = after(&made, disconnect("Choir"));
    assert_eq!(one.settings.accounts.len(), 1);
    assert!(
        after(&one, disconnect("Trips"))
            .settings
            .accounts
            .is_empty()
    );
    let other = after(&one, new_link("Trips", "9"));
    assert!(other.settings.accounts.is_empty());
}

#[test]
fn a_password_stays_with_its_site() {
    let settings = Settings {
        accounts: vec![account("1", CLOUD, "old")],
        ..Settings::default()
    };
    let sign_in = |id: Option<&str>, address: &str, password: Option<&str>| {
        SignIn {
            id: id.map(str::to_owned),
            address: address.to_owned(),
            user: " mila ".to_owned(),
            password: password.map(|typed| Secret::new(typed).unwrap()),
        }
        .account(&settings)
    };
    for same in [CLOUD, "cloud.example/other", "https://CLOUD.example"] {
        let account = sign_in(Some("1"), same, None).unwrap();
        assert_eq!(account.password.reveal(), "old", "{same}");
        assert_eq!(account.trusted.len(), 1, "{same}");
    }
    for other in [
        "https://cloud.example:8443/dav",
        "https://a.cloud.example/dav",
        "https://cloud.example.net/dav",
        "https://192.168.1.5/dav",
        "http://192.168.1.5/dav",
    ] {
        let moved = refused("secret.password", "moved");
        assert_eq!(sign_in(Some("1"), other, None), moved, "{other}");
        let account = sign_in(Some("1"), other, Some("new")).unwrap();
        assert_eq!(account.password.reveal(), "new", "{other}");
        assert!(account.trusted.is_empty(), "{other}");
    }
    // Who signs in once more gets the same account, and nobody else gets its password.
    let again = sign_in(None, CLOUD, Some("new")).unwrap();
    assert_eq!((&*again.id, again.password.reveal()), ("1", "new"));
    let other = sign_in(None, "https://b.example", None);
    assert_eq!(other, refused("secret.password", "no_password"));
    assert_eq!(sign_in(Some("2"), CLOUD, None), Err(Refusal::Gone));
    // Without encryption only at home.
    let far = sign_in(None, "http://b.example/dav", Some("new")).unwrap();
    assert_eq!(far.address.url(), "https://b.example/dav");
    let home = sign_in(None, "192.168.1.5:5232", Some("new")).unwrap();
    assert_eq!(home.address.url(), "http://192.168.1.5:5232");
}
