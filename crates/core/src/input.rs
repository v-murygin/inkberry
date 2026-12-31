//! What people type into a screen, and what they choose for its photos. It is part of the state of the
//! screen, so a script and a phone change the same object.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Map;
use crate::change::Refusal;
use crate::data::{Fit, Shared};
use crate::manifest::{InputKind, Manifest};

/// In letters.
pub const LONGEST_NOTE: usize = 160;
pub const LONGEST_TASK: usize = 80;
pub const MOST_OPEN: usize = 50;
/// Of those that are done, the newest are kept, so that one can be put back.
pub const MOST_DONE: usize = 20;
/// How long a message has the panel.
pub const TAKES_OVER: SignedDuration = SignedDuration::from_hours(1);
/// Where the state of a screen keeps how its photos are shown, by their names.
pub const FITS: &str = "fits";

/// The state of an input of the type `text`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    pub sent: Timestamp,
    /// Until then it takes over the panel. None: it does not, or no longer.
    pub until: Option<Timestamp>,
}

/// One line of an input of the type `list`, whose state is a list of them, open and done ones mixed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// The time of adding in milliseconds, or one more than the largest there is.
    pub id: u64,
    pub text: String,
    /// None: open.
    pub done: Option<Timestamp>,
}

/// What a page sends.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    Text {
        text: String,
        /// When the message was sent that the form showed.
        seen: Option<Timestamp>,
    },
    /// Removes the text that was sent then.
    Clear { seen: Timestamp },
    List {
        lines: Vec<SentLine>,
        new: Vec<String>,
        button: Option<LineButton>,
    },
    /// One box of a list, which is saved at once.
    Tick { line: u64, done: bool },
    /// How one photo is shown. None: as is usual for its shape.
    Fit { photo: String, fit: Option<Fit> },
}

/// A line as the form has it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SentLine {
    pub id: u64,
    /// None: the form has no field for it, because it is done.
    pub text: Option<String>,
    pub done: bool,
    pub seen: Seen,
}

/// What the form had shown of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Seen {
    /// Of its text, see `mark`.
    pub mark: u32,
    pub done: bool,
    /// Among the lines of the form, from 0.
    pub place: usize,
}

/// A button beside a line, with the line's id. It saves the rest of the form as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineButton {
    Up(u64),
    Down(u64),
    Delete(u64),
}

/// A short number for a text, so that a form need not send the old one too.
pub fn mark(text: &str) -> u32 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish() as u32
}

/// Changes the state of a screen, or leaves it as it is and says why. `settings` are those of
/// `Manifest::settings_with`.
pub fn enter(
    state: &mut Map,
    manifest: &Manifest,
    settings: &Map,
    entry: Entry,
    now: Timestamp,
) -> Result<(), Refusal> {
    let input = manifest.inputs.first();
    match (entry, input.map(|input| (input.kind, input))) {
        (Entry::Text { text, seen }, Some((InputKind::Text, input))) => {
            let is_ticked = |key: &String| settings.get(key).is_some_and(|value| value == true);
            let takes_over = input.takes_over.as_ref().is_some_and(is_ticked);
            enter_text(state, &input.key, &text, seen, takes_over, now)
        }
        (Entry::Clear { seen }, Some((InputKind::Text, input))) => {
            if Note::of(state, &input.key).is_some_and(|note| note.sent != seen) {
                return Err(Refusal::Changed);
            }
            state.remove(&input.key);
            Ok(())
        }
        (Entry::List { lines, new, button }, Some((InputKind::List, input))) => {
            let old = lines_of(state, &input.key, now);
            let changed = enter_list(old.clone(), lines, &new, button, now)?;
            if changed != old {
                state.insert(input.key.clone(), json!(changed));
            }
            Ok(())
        }
        (Entry::Tick { line, done }, Some((InputKind::List, input))) => {
            let old = lines_of(state, &input.key, now);
            let mut changed = old.clone();
            if !tick(&mut changed, line, done, now) {
                return Err(Refusal::Changed);
            }
            if changed != old {
                if !done {
                    check_room(&changed, line)?;
                }
                state.insert(input.key.clone(), json!(changed));
            }
            Ok(())
        }
        (Entry::Fit { photo, fit }, _) if manifest.uses.contains(&Shared::Photos) => {
            let Some(fit) = fit else {
                if let Some(Value::Object(fits)) = state.get_mut(FITS) {
                    fits.remove(&photo);
                }
                return Ok(());
            };
            if !fit.is_sound() {
                return Err(wrong("fit", "unknown"));
            }
            let fits = state.entry(FITS).or_insert_with(|| json!({}));
            if !fits.is_object() {
                *fits = json!({});
            }
            fits[photo] = json!(fit);
            Ok(())
        }
        _ => Err(wrong("input", "unknown")),
    }
}

fn wrong(field: impl Into<String>, reason: &'static str) -> Refusal {
    let field = field.into();
    Refusal::Wrong { field, reason }
}

impl Note {
    /// The message in the state of a screen, under the key of its input.
    pub fn of(state: &Map, key: &str) -> Option<Note> {
        Note::deserialize(state.get(key)?).ok()
    }
}

fn enter_text(
    state: &mut Map,
    key: &str,
    text: &str,
    seen: Option<Timestamp>,
    takes_over: bool,
    now: Timestamp,
) -> Result<(), Refusal> {
    // The fourth line takes in all that follow.
    let parts: Vec<_> = text.trim().splitn(4, '\n').map(on_one_line).collect();
    let text = parts.join("\n");
    match Note::of(state, key) {
        // Sent twice, or two people want the same.
        Some(note) if Some(note.sent) != seen && note.text == text => return Ok(()),
        Some(note) if Some(note.sent) != seen => return Err(Refusal::Changed),
        _ => {}
    }
    check(&text, LONGEST_NOTE, "input.text")?;
    let note = Note {
        text,
        sent: now,
        until: takes_over.then(|| now + TAKES_OVER),
    };
    state.insert(key.to_owned(), json!(note));
    Ok(())
}

fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The fonts of the panel have no emoji, so a text of nothing else would be empty there.
fn check(text: &str, longest: usize, field: &str) -> Result<(), Refusal> {
    if !text.contains(char::is_alphanumeric) {
        return Err(wrong(field, "no_letters"));
    }
    if text.chars().count() > longest {
        return Err(wrong(field, "too_long"));
    }
    Ok(())
}

/// Far below 2^53, up to which JavaScript counts exactly.
const LARGEST_ID: u64 = 1 << 52;

fn new_id(largest: u64, now: Timestamp) -> u64 {
    let time = u64::try_from(now.as_millisecond()).unwrap_or(0);
    time.max(largest + 1)
}

/// Those lines of the state that are right. A script may have given a number twice.
fn lines_of(state: &Map, key: &str, now: Timestamp) -> Vec<Line> {
    let lines = state.get(key).and_then(Value::as_array);
    let lines = lines.into_iter().flatten();
    let mut lines: Vec<_> = lines
        .filter_map(|line| Line::deserialize(line).ok())
        .collect();
    let ids = lines.iter().map(|line| line.id);
    let mut largest = ids.filter(|&id| id <= LARGEST_ID).max().unwrap_or(0);
    let mut known = HashSet::new();
    for line in &mut lines {
        if line.id > LARGEST_ID || !known.insert(line.id) {
            line.id = new_id(largest, now);
            largest = line.id;
        }
    }
    lines
}

fn enter_list(
    mut list: Vec<Line>,
    mut sent: Vec<SentLine>,
    new: &[String],
    button: Option<LineButton>,
    now: Timestamp,
) -> Result<Vec<Line>, Refusal> {
    let mut largest = list.iter().map(|line| line.id).max().unwrap_or(0);
    if let Some(LineButton::Delete(id)) = button {
        list.retain(|line| line.id != id);
    }
    // Open lines that the form does not know: it may come for the second time, because its answer got
    // lost, and may not add the same ones again.
    let is_sent = |id| sent.iter().any(|line| line.id == id);
    let unseen = list.iter().filter(|line| line.done.is_none());
    let unseen = unseen.filter(|line| !is_sent(line.id));
    let unseen: HashSet<_> = unseen.map(|line| line.text.clone()).collect();
    let mut known = HashSet::new();
    sent.retain(|line| list.iter().any(|its| its.id == line.id) && known.insert(line.id));

    for line in &sent {
        if line.done != line.seen.done {
            tick(&mut list, line.id, line.done, now);
        }
        let text = line.text.as_deref();
        let Some(text) = text.filter(|text| mark(text) != line.seen.mark) else {
            continue;
        };
        let text = on_one_line(text);
        if text.is_empty() {
            list.retain(|its| its.id != line.id);
            continue;
        }
        check(&text, LONGEST_TASK, &format!("input.text.{}", line.id))?;
        if let Some(its) = list.iter_mut().find(|its| its.id == line.id) {
            its.text = text;
        }
    }
    let mut back = sent.iter().filter(|line| line.seen.done && !line.done);
    if let Some(line) = back.next_back() {
        check_room(&list, line.id)?;
    }

    if !sent.is_sorted_by_key(|line| line.seen.place) {
        sort(&mut list, &sent);
    }
    match button {
        Some(LineButton::Up(id)) => swap(&mut list, id, |place, other| other < place),
        Some(LineButton::Down(id)) => swap(&mut list, id, |place, other| other > place),
        Some(LineButton::Delete(_)) | None => {}
    }

    for (text, number) in new.iter().zip(1..) {
        let texts = text.lines().map(on_one_line);
        for text in texts.filter(|text| !text.is_empty() && !unseen.contains(text)) {
            let field = format!("input.new.{number}");
            check(&text, LONGEST_TASK, &field)?;
            if open(&list) >= MOST_OPEN {
                return Err(wrong(field, "too_many"));
            }
            largest = new_id(largest, now);
            list.push(Line {
                id: largest,
                text,
                done: None,
            });
        }
    }

    let done = list.iter().filter_map(|line| Some((line.done?, line.id)));
    let mut done: Vec<_> = done.collect();
    done.sort();
    done.truncate(done.len().saturating_sub(MOST_DONE));
    list.retain(|line| !done.iter().any(|(_, id)| *id == line.id));
    Ok(list)
}

fn open(list: &[Line]) -> usize {
    list.iter().filter(|line| line.done.is_none()).count()
}

/// Whether there is room for a line that was put back.
fn check_room(list: &[Line], id: u64) -> Result<(), Refusal> {
    match open(list) > MOST_OPEN {
        true => Err(wrong(format!("input.text.{id}"), "too_many")),
        false => Ok(()),
    }
}

/// Whether there is such a line. One that is put back becomes the last.
fn tick(list: &mut Vec<Line>, id: u64, done: bool, now: Timestamp) -> bool {
    let Some(place) = list.iter().position(|line| line.id == id) else {
        return false;
    };
    match (list[place].done, done) {
        (None, true) => list[place].done = Some(now),
        (Some(_), false) => {
            let line = list.remove(place);
            list.push(Line { done: None, ..line });
        }
        _ => {}
    }
    true
}

/// Lines that the form does not know stay where they are.
fn sort(list: &mut [Line], sent: &[SentLine]) {
    let find = |sent: &SentLine| list.iter().find(|line| line.id == sent.id).cloned();
    let sorted: Vec<_> = sent.iter().filter_map(find).collect();
    let places = list.iter_mut();
    let places = places.filter(|line| sent.iter().any(|sent| sent.id == line.id));
    for (place, line) in places.zip(sorted) {
        *place = line;
    }
}

/// Changes places with the nearest open line on the side that `is_there` tells.
fn swap(list: &mut [Line], id: u64, is_there: impl Fn(usize, usize) -> bool) {
    let Some(place) = list.iter().position(|line| line.id == id) else {
        return;
    };
    let others = (0..list.len()).filter(|&other| is_there(place, other));
    let others = others.filter(|&other| list[other].done.is_none());
    if let Some(other) = others.min_by_key(|other| other.abs_diff(place)) {
        list.swap(place, other);
    }
}
