//! The page of the virtual panel.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::response::Html;
use axum::routing::{get, post};
use inkberry_core::Map;
use inkberry_core::image::{Edge, Palette};
use inkberry_core::input::Entry;
use inkberry_core::panel::Panel;
use jiff::civil::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::live::{self, Inks, Live, lock, pass_on, routes_with, script, to_json};
use crate::languages::LOCALES;
use crate::themes;

const BUTTONS: [&str; 5] = ["A", "B", "C", "D", "E"];
const LARGEST_SIDE: u32 = 2000;

/// The switches of the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switches {
    pub width: u32,
    pub height: u32,
    pub palette: Palette,
    pub lang: String,
    /// That of every screen without one of its own.
    pub theme: String,
    /// How many there are.
    pub buttons: usize,
    /// The refresh times of a real panel instead of none.
    pub slow: bool,
    /// Local time like `2026-12-29T18:00`; none is the real time, or the sample's.
    pub time: Option<DateTime>,
    /// The name of the recorded data; none is live data.
    pub sample: Option<String>,
}

/// What the page sends.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Input {
    Panel(live::Input),
    Switches {
        switches: Switches,
    },
    /// What a phone would send for a screen, by its id.
    Entry {
        screen: String,
        entry: Entry,
    },
}

/// The input of a plugin.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Field {
    /// `text` or `list`.
    pub kind: &'static str,
    /// Where the state has it.
    pub key: String,
    pub label: String,
}

/// What the page shows beside the panel.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    /// What is wrong now: files that cannot be read, settings that do not fit, data that have not
    /// arrived, and the last job until the next success.
    pub error: Option<String>,
    pub samples: Vec<String>,
    /// Those of each screen, by its id.
    pub looks: BTreeMap<String, Vec<&'static str>>,
    /// Of the screens whose plugins have one, by their ids.
    pub inputs: BTreeMap<String, Field>,
    pub switches: Switches,
    /// Of the last picture, as the next.
    pub data: Value,
    pub state: Value,
    /// Those that are kept now, by the screen's id. An entry can have changed one since the picture.
    pub states: BTreeMap<String, Map>,
    /// The last 100 lines.
    pub log: Vec<String>,
}

/// Shared by the main loop, the virtual panel and the server.
#[derive(Clone)]
pub struct Page {
    /// Always locked before `live`.
    pub status: Arc<Mutex<Status>>,
    pub live: Arc<Mutex<Live>>,
}

impl Switches {
    /// The times are those of the Inky Impression 7.3".
    pub fn panel(&self) -> Panel {
        let time = |millis| match self.slow {
            true => Duration::from_millis(millis),
            false => Duration::ZERO,
        };
        let names = BUTTONS.iter().take(self.buttons);
        Panel {
            width: self.width,
            height: self.height,
            edge: Edge::default(),
            dot_um: 0,
            most_margin: 0,
            palette: self.palette,
            buttons: names.map(|&name| name.to_owned()).collect(),
            normal: time(19_000),
            fast: Some(time(9_500)),
            min_interval: time(180_000),
            light: true,
        }
    }
}

/// Serves the page. `send` must not wait: the server has only one thread.
pub fn router(page: Page, send: impl Fn(Input) + Clone + Send + Sync + 'static) -> Router {
    let options = |names: Vec<&str>| -> String {
        let names = names.iter();
        names
            .map(|name| format!("<option>{name}</option>"))
            .collect()
    };
    let langs = LOCALES.iter().map(|(lang, _)| *lang).collect();
    let html = include_str!("../../pages/dev.html")
        .replace("<!-- languages -->", &options(langs))
        .replace("<!-- themes -->", &options(themes::names()));
    let live = page.live.clone();
    let input = async move |body: Bytes| pass_on(read(&body), send);
    let status = move || whole_status(&page);
    routes_with(live, Inks::Pure, status, post(input))
        .route("/", get(async || Html(html)))
        .route("/live.js", script(live::SCRIPT))
        .route("/virtual.js", script(live::VIRTUAL))
}

fn whole_status(page: &Page) -> Vec<u8> {
    #[derive(Serialize)]
    struct Whole<'a> {
        #[serde(flatten)]
        live: &'a live::Status,
        #[serde(flatten)]
        own: &'a Status,
    }
    let own = &lock(&page.status);
    let live = &lock(&page.live).status;
    to_json(&Whole { live, own })
}

fn read(body: &[u8]) -> Result<Input, String> {
    let input = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    if let Input::Switches { switches } = &input {
        let sides = 1..=LARGEST_SIDE;
        if !sides.contains(&switches.width) || !sides.contains(&switches.height) {
            return Err(format!("width and height go from 1 to {LARGEST_SIDE}"));
        }
        if switches.buttons > BUTTONS.len() {
            return Err(format!("at most {} buttons", BUTTONS.len()));
        }
    }
    Ok(input)
}
