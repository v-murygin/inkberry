//! The messages between the program and the short process that makes one picture.

use std::fmt;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Map;
use crate::data::Place;
use crate::i18n::Locale;
use crate::image::{Edge, Palette};

/// Everything that a picture depends on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobRequest {
    pub plugin: PluginText,
    /// What the screen is called: its own name, or that of its plugin.
    pub title: String,
    pub event: PluginEvent,
    pub now: Timestamp,
    pub locale: Locale,
    /// What a mat leaves of the panel, with the line at the bottom.
    pub surface: Surface,
    /// What comes around the finished picture on the panel. The process does not need it.
    pub edge: Edge,
    /// The name of the look.
    pub theme: String,
    /// The active one of the plugin's views.
    pub view: Option<String>,
    /// The one to draw, from 0; the last one if there are not so many.
    pub page: usize,
    /// A button's name and its text, which is empty for an unused button. None: no line.
    pub line: Vec<(String, String)>,
    pub settings: Map,
    pub state: Map,
    pub data: Map,
    /// When old data were fetched; none: they are fresh.
    pub data_from: Option<Timestamp>,
    /// The screens on Home, whose page sees them as `tiles`; empty for every other page.
    pub parts: Vec<Part>,
    pub output: Output,
    /// Also look for ignored CSS, missing pictures and characters, and overflow. Without it no
    /// message about a template quotes what the template was given.
    pub check: bool,
}

/// A screen on Home, with what its `summary.txt` needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub title: String,
    /// The one that opens it from Home.
    pub button: Option<String>,
    /// So many of the first button reach it from Home.
    pub presses: usize,
    pub summary: Option<String>,
    /// Pairs of language and JSON, as in `PluginText`.
    pub texts: Vec<(String, String)>,
    pub settings: Map,
    pub state: Map,
    pub data: Map,
    /// That of its page, for the times in `summary`. None: that of Home.
    pub time_zone: Option<String>,
    /// Its units there. None: those of Home.
    pub imperial: Option<bool>,
    /// None: its plugin may not know where it is, or nobody has said it.
    pub place: Option<Place>,
}

/// The files of a plugin, so that the process needs none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginText {
    pub id: String,
    /// It comes with the program.
    pub is_ours: bool,
    /// The name of the template's file.
    pub file: String,
    pub template: String,
    pub script: Option<String>,
    /// The name of its file. Its ending says in which language it is.
    pub script_file: Option<String>,
    /// Pairs of language and JSON. The first is the language in which the page appears.
    pub texts: Vec<(String, String)>,
}

impl JobRequest {
    /// The language of the page: the chosen one, or the first that its plugin has instead.
    pub fn page_lang(&self) -> &str {
        page_lang(&self.plugin.texts, &self.locale.lang)
    }
}

/// The language in which a page with these texts appears. A plugin without texts speaks none, and its
/// dates are in the chosen one.
pub fn page_lang<'a>(texts: &'a [(String, String)], chosen: &'a str) -> &'a str {
    texts.first().map_or(chosen, |(lang, _)| lang)
}

/// Its JSON is the `event` that scripts see.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PluginEvent {
    Draw,
    Action { id: String, item: Option<Value> },
}

/// What the picture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub palette: Palette,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    /// The colours of the panel, one palette index per pixel.
    Frame,
    /// The page before its colours are reduced.
    Rgba,
}

/// Describes the picture; its bytes follow the message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobReply {
    pub width: u32,
    pub height: u32,
    pub picture_bytes: u32,
    pub state: Map,
    /// The item that each action refers to, by the action's id.
    pub items: Map,
    /// The page that was drawn, from 0.
    pub page: usize,
    /// How many there are, at least 1.
    pub pages: usize,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobError {
    TimedOut,
    TooMuchMemory,
    Crashed,
    Failed(String),
    /// The kernel does not shut the process in, and the plugin has a script by somebody else.
    NotConfined,
    /// There was no process at all.
    NotStarted(String),
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            JobError::TimedOut => "took longer than 5 s",
            JobError::TooMuchMemory => "needed too much memory",
            JobError::Crashed => "stopped unexpectedly",
            JobError::Failed(message) | JobError::NotStarted(message) => message,
            JobError::NotConfined => "cannot be shut in, so its script does not run",
        })
    }
}
