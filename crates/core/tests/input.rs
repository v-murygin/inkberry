use inkberry_core::Map;
use inkberry_core::change::Refusal;
use inkberry_core::data::Fit;
use inkberry_core::input::{Entry, Line, LineButton, Note, Seen, SentLine, enter, mark};
use inkberry_core::manifest::Manifest;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

const SENT: &str = "2026-12-29T09:00:00Z";

fn time() -> Timestamp {
    SENT.parse().unwrap()
}

#[test]
fn states_have_their_form() {
    let note = Note {
        text: "Soup is in the fridge".to_owned(),
        sent: time(),
        until: None,
    };
    let json = json!({ "text": "Soup is in the fridge", "sent": SENT, "until": null });
    assert_eq!(serde_json::to_value(&note).unwrap(), json);
    assert_eq!(serde_json::from_value::<Note>(json).unwrap(), note);

    let line = |done| Line {
        id: 1_767_000_000_000,
        text: "Milk".to_owned(),
        done,
    };
    for (line, done) in [(line(None), Value::Null), (line(Some(time())), json!(SENT))] {
        let json = json!({ "id": 1_767_000_000_000_u64, "text": "Milk", "done": done });
        assert_eq!(serde_json::to_value(&line).unwrap(), json);
        assert_eq!(serde_json::from_value::<Line>(json).unwrap(), line);
    }
    // A script may leave it out.
    let open = json!({ "id": 1_767_000_000_000_u64, "text": "Milk" });
    assert_eq!(serde_json::from_value::<Line>(open).unwrap(), line(None));
}

#[test]
fn entries_have_their_form() {
    let sent = SentLine {
        id: 7,
        text: None,
        done: true,
        seen: Seen {
            mark: 3,
            done: true,
            place: 2,
        },
    };
    let line = json!({ "id": 7, "done": true, "seen": { "mark": 3, "done": true, "place": 2 } });
    for (json, entry) in [
        (
            json!({ "text": { "text": "Hello", "seen": SENT } }),
            Entry::Text {
                text: "Hello".to_owned(),
                seen: Some(time()),
            },
        ),
        (
            json!({ "clear": { "seen": SENT } }),
            Entry::Clear { seen: time() },
        ),
        (
            json!({ "list": { "lines": [line], "new": ["Milk"], "button": { "up": 7 } } }),
            Entry::List {
                lines: vec![sent],
                new: vec!["Milk".to_owned()],
                button: Some(LineButton::Up(7)),
            },
        ),
        (
            json!({ "tick": { "line": 7, "done": false } }),
            Entry::Tick {
                line: 7,
                done: false,
            },
        ),
        (
            json!({ "fit": { "photo": "1767000000.png", "fit": "whole" } }),
            Entry::Fit {
                photo: "1767000000.png".to_owned(),
                fit: Some(Fit::Whole),
            },
        ),
        (
            json!({ "fit": { "photo": "1.png", "fit": { "hand": { "x": 0, "y": 0.5, "size": 2 } } } }),
            Entry::Fit {
                photo: "1.png".to_owned(),
                fit: Some(Fit::Hand {
                    x: 0.0,
                    y: 0.5,
                    size: 2.0,
                }),
            },
        ),
    ] {
        assert_eq!(serde_json::from_value::<Entry>(json).unwrap(), entry);
    }
}

const NOTE: &str = r#"
[[settings]]
key = "at_once"
type = "bool"
default = true

[[input]]
key = "message"
type = "text"
label = "Message"
takes_over = "at_once"
"#;

const TASKS: &str = r#"
[[input]]
key = "tasks"
type = "list"
label = "Tasks"
"#;

fn manifest(more: &str) -> Manifest {
    let first = "id = \"x\"\napi = 0\nname = \"X\"\nupdate = \"1d\"\n";
    Manifest::parse(&format!("{first}{more}")).unwrap()
}

fn object(value: Value) -> Map {
    serde_json::from_value(value).unwrap()
}

/// So many minutes after the first message.
fn after(minutes: i64) -> Timestamp {
    time() + SignedDuration::from_mins(minutes)
}

fn wrong(field: &str, reason: &'static str) -> Refusal {
    Refusal::Wrong {
        field: field.to_owned(),
        reason,
    }
}

/// Enters something for the plugin with the text, with its box as given.
fn write(state: &mut Map, entry: Entry, at_once: bool, now: Timestamp) -> Result<(), Refusal> {
    let manifest = manifest(NOTE);
    let settings = manifest.settings_with(&object(json!({ "at_once": at_once })));
    let before = state.clone();
    let result = enter(state, &manifest, &settings, entry, now);
    assert!(result.is_ok() || *state == before);
    result
}

fn text(text: &str, seen: Option<Timestamp>) -> Entry {
    let text = text.to_owned();
    Entry::Text { text, seen }
}

fn note(state: &Map) -> Option<Note> {
    let note = state.get("message")?;
    Some(serde_json::from_value(note.clone()).unwrap())
}

#[test]
fn a_message_is_kept() {
    let kept = |typed: &str| {
        let mut state = Map::new();
        write(&mut state, text(typed, None), true, time()).map(|()| note(&state).unwrap())
    };
    assert_eq!(
        kept("  Soup is\tin  the fridge "),
        Ok(Note {
            text: "Soup is in the fridge".to_owned(),
            sent: time(),
            until: Some(after(60)),
        })
    );
    for (typed, text) in [
        ("One\r\n two \n\nthree\n", "One\ntwo\n\nthree"),
        ("1\n2\n3\n4\n5\n6", "1\n2\n3\n4 5 6"),
        ("One\n\n\n\n\ntwo", "One\n\n\ntwo"),
        ("誕生日", "誕生日"),
        ("7", "7"),
        (&"ж".repeat(160), &"ж".repeat(160)),
        (&format!("{}   {}", "a".repeat(80), "b".repeat(79)), &{
            "a".repeat(80) + " " + &"b".repeat(79)
        }),
    ] {
        assert_eq!(kept(typed).unwrap().text, text);
    }
    for (typed, reason) in [
        ("ж".repeat(161).as_str(), "too_long"),
        ("", "no_letters"),
        (" \n ", "no_letters"),
        ("🎂", "no_letters"),
        ("...", "no_letters"),
    ] {
        assert_eq!(kept(typed), Err(wrong("input.text", reason)), "{typed}");
    }

    let mut state = object(json!({ "other": 1 }));
    write(&mut state, text("Soup", None), false, time()).unwrap();
    assert_eq!(note(&state).unwrap().until, None);
    assert_eq!(state["other"], 1);

    let without = manifest("[[input]]\nkey = \"message\"\ntype = \"text\"\nlabel = \"M\"");
    let mut state = Map::new();
    enter(
        &mut state,
        &without,
        &Map::new(),
        text("Soup", None),
        time(),
    )
    .unwrap();
    assert_eq!(note(&state).unwrap().until, None);
}

#[test]
fn a_newer_message_is_not_overwritten() {
    let sent = |text: &str, at| {
        let note = Note {
            text: text.to_owned(),
            sent: at,
            until: None,
        };
        object(json!({ "message": note }))
    };
    let there = sent("Newer", after(5));
    for seen in [None, Some(time())] {
        let mut state = there.clone();
        let result = write(&mut state, text("Mine", seen), true, after(6));
        assert_eq!(result, Err(Refusal::Changed));
        // Whoever presses "Send" twice has sent it once.
        assert_eq!(
            write(&mut state, text(" Newer", seen), true, after(6)),
            Ok(())
        );
        assert_eq!(state, there);
    }
    let mut state = there.clone();
    write(&mut state, text("Mine", Some(after(5))), true, after(6)).unwrap();
    assert_eq!(note(&state).unwrap().text, "Mine");
    let mut state = Map::new();
    write(&mut state, text("Mine", Some(time())), true, after(6)).unwrap();
    assert_eq!(note(&state).unwrap().sent, after(6));
    // The same text once more is a new message.
    write(&mut state, text("Mine", Some(after(6))), true, after(90)).unwrap();
    assert_eq!(note(&state).unwrap().until, Some(after(150)));

    let mut state = there.clone();
    let clear = |seen| Entry::Clear { seen };
    let result = write(&mut state, clear(time()), true, after(6));
    assert_eq!(result, Err(Refusal::Changed));
    for _ in 0..2 {
        write(&mut state, clear(after(5)), true, after(6)).unwrap();
        assert_eq!(state, Map::new());
    }
}

/// Of a list of tasks: the id, the text and whether it is done.
type Task<'a> = (u64, &'a str, bool);

fn tasks(lines: &[Task]) -> Map {
    let lines = lines.iter().map(|&(id, text, done)| Line {
        id,
        text: text.to_owned(),
        done: done.then(time),
    });
    object(json!({ "tasks": lines.collect::<Vec<_>>() }))
}

fn lines(state: &Map) -> Vec<Line> {
    serde_json::from_value(state["tasks"].clone()).unwrap()
}

fn ids(state: &Map) -> Vec<u64> {
    lines(state).iter().map(|line| line.id).collect()
}

fn texts(state: &Map) -> Vec<String> {
    lines(state).into_iter().map(|line| line.text).collect()
}

fn is_done(state: &Map, id: u64) -> bool {
    let mut lines = lines(state).into_iter();
    lines.find(|line| line.id == id).unwrap().done.is_some()
}

/// The form as the page shows it: the open lines, then the done ones without a field.
fn form(shown: &[Task]) -> Vec<SentLine> {
    let mut shown = shown.to_vec();
    shown.sort_by_key(|&(_, _, done)| done);
    let lines = shown.iter().enumerate();
    let lines = lines.map(|(place, &(id, text, done))| SentLine {
        id,
        text: (!done).then(|| text.to_owned()),
        done,
        seen: Seen {
            mark: mark(text),
            done,
            place,
        },
    });
    lines.collect()
}

fn list(lines: Vec<SentLine>, new: &[&str], button: Option<LineButton>) -> Entry {
    Entry::List {
        lines,
        new: new.iter().map(|text| text.to_string()).collect(),
        button,
    }
}

fn edit_at(state: &mut Map, entry: Entry, now: Timestamp) -> Result<(), Refusal> {
    let before = state.clone();
    let result = enter(state, &manifest(TASKS), &Map::new(), entry, now);
    assert!(result.is_ok() || *state == before);
    result
}

fn edit(state: &mut Map, entry: Entry) -> Result<(), Refusal> {
    edit_at(state, entry, after(10))
}

const THREE: [Task; 3] = [(1, "One", false), (2, "Two", false), (3, "Three", false)];

fn change<const N: usize>(mut form: Vec<SentLine>, texts: [(usize, &str); N]) -> Vec<SentLine> {
    for (index, text) in texts {
        form[index].text = Some(text.to_owned());
    }
    form
}

fn tick(mut form: Vec<SentLine>, index: usize) -> Vec<SentLine> {
    form[index].done = !form[index].done;
    form
}

#[test]
fn lines_are_added() {
    let mut state = Map::new();
    edit(&mut state, list(vec![], &["", " "], None)).unwrap();
    assert_eq!(state, Map::new());
    edit(&mut state, list(vec![], &["Milk", " Two  eggs", "7"], None)).unwrap();
    assert_eq!(texts(&state), ["Milk", "Two eggs", "7"]);
    assert!(lines(&state).iter().all(|line| line.done.is_none()));
    let pasted = "Salt\r\n\r\nOil\n  \nRice";
    edit(&mut state, list(vec![], &["", pasted], None)).unwrap();
    assert_eq!(texts(&state)[3..], ["Salt", "Oil", "Rice"]);

    let many: Vec<_> = (1..=49).map(|id| (id, "Task", false)).collect();
    let mut state = tasks(&many);
    state["tasks"]
        .as_array_mut()
        .unwrap()
        .insert(3, json!({ "id": 99, "text": "Done", "done": SENT }));
    let too_many = Err(wrong("input.new.3", "too_many"));
    let entry = list(vec![], &["Fiftieth", "", "One more"], None);
    assert_eq!(edit(&mut state, entry), too_many);
    edit(&mut state, list(vec![], &["Fiftieth"], None)).unwrap();
    assert_eq!(ids(&state).len(), 51);

    let mut state = tasks(&THREE);
    let long = "ж".repeat(81);
    for (new, field, reason) in [
        (&["Good", &long][..], "input.new.2", "too_long"),
        (&["🎂"], "input.new.1", "no_letters"),
        (&["Good\n🎂"], "input.new.1", "no_letters"),
    ] {
        let result = edit(&mut state, list(form(&THREE), new, None));
        assert_eq!(result, Err(wrong(field, reason)));
    }
    for (typed, reason) in [(long.as_str(), "too_long"), ("🎂", "no_letters")] {
        let changed = change(form(&THREE), [(0, "Good"), (1, typed)]);
        let result = edit(&mut state, list(changed.clone(), &["Good"], None));
        assert_eq!(result, Err(wrong("input.text.2", reason)));
        // Who deletes the line need not repair it first.
        let mut state = state.clone();
        edit(&mut state, list(changed, &[], Some(LineButton::Delete(2)))).unwrap();
        assert_eq!(texts(&state), ["Good", "Three"]);
    }
    let emptied = change(form(&THREE), [(1, "  ")]);
    edit(&mut state, list(emptied, &[&"ж".repeat(80)], None)).unwrap();
    assert_eq!(ids(&state)[..2], [1, 3]);
}

/// The answer got lost, or the card was full, and the same form comes once more.
#[test]
fn a_form_that_comes_twice_adds_its_lines_once() {
    let mut state = tasks(&THREE);
    let sent = || list(form(&THREE), &["Milk", "Eggs", "Milk"], None);
    edit(&mut state, sent()).unwrap();
    let once = state.clone();
    assert_eq!(texts(&state)[3..], ["Milk", "Eggs", "Milk"]);
    edit_at(&mut state, sent(), after(11)).unwrap();
    assert_eq!(state, once);

    // Whoever sees a line can write another of the same kind.
    let all = lines(&state);
    let shown: Vec<_> = all
        .iter()
        .map(|line| (line.id, &*line.text, false))
        .collect();
    edit(&mut state, list(form(&shown), &["One"], None)).unwrap();
    assert_eq!(texts(&state)[6..], ["One"]);
    // One that is done by now is needed again.
    let mut state = tasks(&[(1, "One", false), (9, "Milk", true)]);
    edit(&mut state, list(form(&THREE[..1]), &["Milk"], None)).unwrap();
    assert_eq!(texts(&state), ["One", "Milk", "Milk"]);
}

#[test]
fn an_old_form_changes_only_what_it_changed() {
    // Meanwhile 1 is done, 2 has another text, 3 is deleted and 4 is new.
    let now = [(1, "One", true), (2, "Zwei", false), (4, "Four", false)];
    let sent = |form| {
        let mut state = tasks(&now);
        edit(&mut state, list(form, &[], None)).unwrap();
        state
    };
    assert_eq!(sent(form(&THREE)), tasks(&now));
    let mine = [(1, "One", true), (2, "Mine", false), (4, "Four", false)];
    let state = sent(change(form(&THREE), [(1, " Mine ")]));
    assert_eq!(state, tasks(&mine));
    let state = sent(tick(form(&THREE), 1));
    assert_eq!(texts(&state), ["One", "Zwei", "Four"]);
    assert_eq!(lines(&state)[0].done, Some(time()));
    assert_eq!(lines(&state)[1].done, Some(after(10)));
    // Someone else has ticked it as well; the first time stays.
    assert_eq!(sent(tick(form(&THREE), 0)), tasks(&now));
    assert_eq!(sent(change(form(&THREE), [(2, "Drei")])), tasks(&now));

    // A script may write a text that no field would give back as it is.
    let untidy = [(1, "One  and\na half", false)];
    let mut state = tasks(&untidy);
    edit(&mut state, list(form(&untidy), &[], None)).unwrap();
    assert_eq!(state, tasks(&untidy));
    // It may also leave `done` out. Nothing has changed, so nothing is written.
    let mut state = object(json!({ "tasks": [{ "id": 1, "text": "One" }] }));
    let before = state.clone();
    edit(&mut state, list(form(&THREE[..1]), &[], None)).unwrap();
    assert_eq!(state, before);
}

#[test]
fn order_is_changed_by_the_form_only() {
    let reordered = |order: [usize; 3]| {
        let form = form(&THREE);
        order.map(|index| form[index].clone()).to_vec()
    };
    let sent = |now: &[u64], form| {
        let now: Vec<_> = now.iter().map(|&id| (id, "Task", false)).collect();
        let mut state = tasks(&now);
        edit(&mut state, list(form, &[], None)).unwrap();
        ids(&state)
    };
    // Meanwhile 1 was put off.
    assert_eq!(sent(&[2, 3, 1], form(&THREE)), [2, 3, 1]);
    assert_eq!(sent(&[2, 3, 1], reordered([2, 0, 1])), [3, 1, 2]);
    assert_eq!(sent(&[2, 4, 3, 1], reordered([2, 0, 1])), [3, 4, 1, 2]);
    // Meanwhile 3 was deleted as well, and nothing else was moved in the form.
    assert_eq!(sent(&[2, 4, 1], reordered([2, 0, 1])), [2, 4, 1]);
    assert_eq!(sent(&[2, 4, 1], reordered([1, 2, 0])), [2, 4, 1]);
    assert_eq!(sent(&[1, 4, 2], reordered([1, 2, 0])), [2, 4, 1]);
    let twice = [reordered([2, 0, 1]), reordered([2, 0, 1])].concat();
    assert_eq!(sent(&[1, 2, 3], twice), [3, 1, 2]);
}

#[test]
fn buttons_beside_a_line() {
    use LineButton::{Delete, Down, Up};
    let press = |form, button| {
        let mut state = tasks(&THREE);
        edit(&mut state, list(form, &[], Some(button))).unwrap();
        state
    };
    for (button, order) in [
        (Up(2), &[2, 1, 3][..]),
        (Down(2), &[1, 3, 2]),
        (Delete(2), &[1, 3]),
        (Up(1), &[1, 2, 3]),
        (Down(3), &[1, 2, 3]),
        (Up(9), &[1, 2, 3]),
        (Delete(9), &[1, 2, 3]),
    ] {
        assert_eq!(ids(&press(form(&THREE), button)), order, "{button:?}");
    }
    let state = press(change(form(&THREE), [(0, "Mine")]), Down(1));
    assert_eq!(texts(&state), ["Two", "Mine", "Three"]);

    let between = [(1, "One", false), (2, "Two", true), (3, "Three", false)];
    for button in [Up(3), Down(1)] {
        let mut state = tasks(&between);
        edit(&mut state, list(form(&between), &[], Some(button))).unwrap();
        assert_eq!(ids(&state), [3, 2, 1]);
    }
}

#[test]
fn a_line_is_put_back() {
    let now = [(1, "One", true), (2, "Two", false), (3, "Three", false)];
    for entry in [
        list(tick(form(&now), 2), &[], None),
        Entry::Tick {
            line: 1,
            done: false,
        },
    ] {
        let mut state = tasks(&now);
        edit(&mut state, entry).unwrap();
        let back = [(2, "Two", false), (3, "Three", false), (1, "One", false)];
        assert_eq!(state, tasks(&back));
    }

    // Not beyond the limit, unless another one is ticked with it.
    let mut full: Vec<_> = (1..=50).map(|id| (id, "Task", false)).collect();
    full.push((51, "Done", true));
    let too_many = Err(wrong("input.text.51", "too_many"));
    let mut state = tasks(&full);
    let back = Entry::Tick {
        line: 51,
        done: false,
    };
    assert_eq!(edit(&mut state, back), too_many);
    let back = tick(form(&full), 50);
    assert_eq!(edit(&mut state, list(back.clone(), &[], None)), too_many);
    edit(&mut state, list(tick(back, 0), &[], None)).unwrap();
    assert!(is_done(&state, 1) && !is_done(&state, 51));
}

#[test]
fn a_tick_is_all_that_changes() {
    let mut state = tasks(&THREE);
    let mut send = |line, done, at| {
        let result = edit_at(&mut state, Entry::Tick { line, done }, after(at));
        (result, lines(&state))
    };
    let mut expected = lines(&tasks(&THREE));
    expected[1].done = Some(after(1));
    for at in [1, 2] {
        assert_eq!(send(2, true, at), (Ok(()), expected.clone()));
    }
    assert_eq!(send(9, true, 3), (Err(Refusal::Changed), expected.clone()));
    expected[1].done = None;
    expected.swap(1, 2);
    for at in [4, 5] {
        assert_eq!(send(2, false, at), (Ok(()), expected.clone()));
    }
}

#[test]
fn a_choice_for_a_photo_is_kept() {
    let photos = manifest("uses = [\"photos\"]");
    let mut state = object(json!({ "fits": 5, "other": 1 }));
    let place = |x, y, size| Fit::Hand { x, y, size };
    let mut choose = |photo: &str, fit| {
        let photo = photo.to_owned();
        let entry = Entry::Fit { photo, fit };
        let result = enter(&mut state, &photos, &Map::new(), entry, time());
        (result, state.clone())
    };
    choose("1.png", Some(Fit::Whole)).0.unwrap();
    choose("2.png", Some(Fit::Whole)).0.unwrap();
    choose("1.png", Some(Fit::Fill)).0.unwrap();
    let (result, state) = choose("3.png", Some(place(0.25, 0.5, 1.5)));
    result.unwrap();
    let by_hand = json!({ "hand": { "x": 0.25, "y": 0.5, "size": 1.5 } });
    let kept = json!({
        "fits": { "1.png": "fill", "2.png": "whole", "3.png": by_hand }, "other": 1
    });
    assert_eq!(state, object(kept.clone()));

    for nonsense in [
        place(f64::NAN, 0.5, 1.0),
        place(0.5, 1.5, 1.0),
        place(0.5, 0.5, f64::INFINITY),
        place(0.5, 0.5, 0.0),
    ] {
        let (result, state) = choose("1.png", Some(nonsense));
        assert_eq!(result, Err(wrong("fit", "unknown")));
        assert_eq!(state, object(kept.clone()));
    }

    let (result, state) = choose("1.png", None);
    result.unwrap();
    let kept = json!({ "fits": { "2.png": "whole", "3.png": by_hand }, "other": 1 });
    assert_eq!(state, object(kept));

    // What is automatic already is no change.
    let mut state = Map::new();
    let photo = "1.png".to_owned();
    let entry = Entry::Fit { photo, fit: None };
    enter(&mut state, &photos, &Map::new(), entry, time()).unwrap();
    assert_eq!(state, Map::new());
}

#[test]
fn an_entry_needs_its_input() {
    let list = || list(vec![], &["Milk"], None);
    let tick = || Entry::Tick {
        line: 1,
        done: true,
    };
    let clear = || Entry::Clear { seen: time() };
    let fit = || Entry::Fit {
        photo: "1.png".to_owned(),
        fit: Some(Fit::Fill),
    };
    let text = || text("Hello", None);
    for (more, entries) in [
        (NOTE, vec![list(), tick(), fit()]),
        (TASKS, vec![text(), clear(), fit()]),
        ("", vec![text(), clear(), list(), tick(), fit()]),
        ("uses = [\"photos\"]", vec![text(), clear(), list(), tick()]),
    ] {
        for entry in entries {
            let mut state = Map::new();
            let manifest = manifest(more);
            let result = enter(&mut state, &manifest, &Map::new(), entry, time());
            assert_eq!(result, Err(wrong("input", "unknown")));
            assert_eq!(state, Map::new());
        }
    }
}

#[test]
fn old_done_lines_are_dropped() {
    // The one that was done last stands first.
    let done = |id: u64| Line {
        id,
        text: "Done".to_owned(),
        done: Some(after(-(id as i64))),
    };
    let open = |id| Line {
        done: None,
        ..done(id)
    };
    let mut lines = vec![open(101)];
    lines.extend((1..=25).map(done));
    lines.push(open(102));
    let mut state = object(json!({ "tasks": lines }));
    edit(&mut state, list(vec![], &["New"], None)).unwrap();
    let left = ids(&state);
    assert_eq!(left[0], 101);
    assert_eq!(left[1..21], (1..=20).collect::<Vec<_>>());
    assert_eq!((left[21], left.len()), (102, 23));
}

#[test]
fn numbers_are_never_used_twice() {
    let now = after(10).as_millisecond() as u64;
    let mut state = Map::new();
    edit(&mut state, list(vec![], &["1", "2", "3"], None)).unwrap();
    assert_eq!(ids(&state), [now, now + 1, now + 2]);
    edit_at(&mut state, list(vec![], &["4"], None), after(-1440)).unwrap();
    assert_eq!(ids(&state)[3], now + 3);

    let last = LineButton::Delete(now + 3);
    edit(&mut state, list(vec![], &["5"], Some(last))).unwrap();
    assert_eq!(ids(&state), [now, now + 1, now + 2, now + 4]);

    let mut state = tasks(&[(u64::MAX, "One", false), (1 << 53, "Two", false)]);
    edit(&mut state, list(vec![], &["3", "4"], None)).unwrap();
    let mut ids = ids(&state);
    assert_eq!(texts(&state), ["One", "Two", "3", "4"]);
    ids.dedup();
    assert!(ids.len() == 4 && ids.iter().all(|&id| id < 1 << 53));
}

#[test]
fn a_strange_state_is_no_panic() {
    for strange in [json!(5), json!({ "text": 5 }), json!([1, null])] {
        let state = object(json!({ "message": strange, "tasks": strange }));
        let mut written = state.clone();
        write(&mut written, text("Soup", None), true, time()).unwrap();
        assert_eq!(note(&written).unwrap().text, "Soup");
        let mut edited = state.clone();
        edit(&mut edited, list(form(&THREE), &["Milk"], None)).unwrap();
        assert_eq!(texts(&edited), ["Milk"]);
    }
    let mut state = object(json!({ "tasks": [
        { "text": "No number" },
        { "id": 7, "text": "Seven" },
        { "id": 7, "text": "Again", "done": SENT },
        { "id": 8, "text": "Eight", "done": "yesterday" },
        { "id": 9, "text": "Nine", "done": null },
    ] }));
    edit(&mut state, list(vec![], &["New"], None)).unwrap();
    assert_eq!(texts(&state), ["Seven", "Again", "Nine", "New"]);
    let mut ids = ids(&state);
    assert_eq!((ids[0], ids[2]), (7, 9));
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 4);
}
