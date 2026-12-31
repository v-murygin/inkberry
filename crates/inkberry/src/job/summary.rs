//! Fills the `summary.txt` of the screens on Home.

use inkberry_core::job::{JobRequest, Part, page_lang};
use minijinja::context;
use minijinja::value::Serde;
use serde::Serialize;

use crate::job::of_panel;
use crate::job::template::render;

/// Less than a page has, because Home waits for all of them. It also limits the memory.
const FUEL: u64 = 20_000;
/// So many characters of a line are more than any page has room for.
const LONGEST: usize = 200;

/// A screen on Home, as its page sees it.
#[derive(Serialize)]
pub(super) struct Tile<'a> {
    title: &'a str,
    button: Option<&'a str>,
    presses: usize,
    /// The first line of the summary, which is the main fact.
    fact: String,
    /// The second line.
    rest: String,
}

/// Gives the tiles, and what is wrong with their summaries. Without a good one there is only the
/// title.
pub(super) fn tiles(request: &JobRequest) -> (Vec<Tile<'_>>, Vec<String>) {
    let mut problems = Vec::new();
    let tiles = request.parts.iter().map(|part| {
        let (text, found) =
            fill(request, part).unwrap_or_else(|error| (String::new(), vec![error]));
        problems.extend(found.iter().map(|problem| {
            let problem = problem.strip_prefix("summary.txt, ").unwrap_or(problem);
            format!("{}, summary.txt: {problem}", part.title)
        }));
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let mut lines = lines.map(|line| line.chars().take(LONGEST).collect());
        Tile {
            title: &part.title,
            button: part.button.as_deref(),
            presses: part.presses,
            fact: lines.next().unwrap_or_default(),
            rest: lines.next().unwrap_or_default(),
        }
    });
    (tiles.collect(), problems)
}

/// What Home shows of the first screen: no line, one or two.
pub(crate) fn lines(request: &JobRequest) -> Vec<String> {
    let first = tiles(request).0.into_iter().next();
    let lines = first.map(|tile| [tile.fact, tile.rest]);
    let lines = lines.into_iter().flatten();
    lines.filter(|line| !line.is_empty()).collect()
}

/// The text of the summary, and the problems that it has all the same.
fn fill(request: &JobRequest, part: &Part) -> Result<(String, Vec<String>), String> {
    let Some(summary) = &part.summary else {
        return Ok(Default::default());
    };
    let mut locale = request.locale.clone();
    if let Some(zone) = &part.time_zone {
        locale.time_zone.clone_from(zone);
    }
    locale.imperial = part.imperial.unwrap_or(locale.imperial);
    locale.place = part.place.clone().or(locale.place);
    let page_lang = page_lang(&part.texts, &locale.lang);
    let values = context! {
        data => Serde(&part.data),
        settings => Serde(&part.settings),
        state => Serde(&part.state),
        now => request.now.to_string(),
        panel => Serde(of_panel(&locale, page_lang)),
    };
    let file = ("summary.txt", summary.as_str());
    let filled = render(request, &locale, file, &part.texts, values, None, FUEL)?;
    Ok((filled.html, filled.problems))
}
