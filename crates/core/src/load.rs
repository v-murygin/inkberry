//! The messages between the program and the short process that runs the function `load` of a plugin.
//!
//! No process waits for the network. As soon as the script can go no further without an answer, the
//! process ends and names its requests. The program sends them and runs the script again from its
//! start, with all answers so far.

use std::{fmt, mem};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::job::JobError;
use crate::settings::Screen;

/// All of them for one run of `load`.
pub const MOST_REQUESTS: usize = 20;
/// Of one request, in bytes. The program keeps all of them until `load` has ended.
pub const LARGEST_BODY: usize = 64 << 10;
const LONGEST_URL: usize = 8 << 10;
const LARGEST_HEADERS: usize = 16 << 10;

/// The bodies of the answers follow it, one after the other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadRequest {
    /// The name of the script. Its ending says in which language it is.
    pub file: String,
    pub code: String,
    pub now: Timestamp,
    /// What the script gets as `ctx`.
    pub context: Value,
    pub answers: Vec<(Asked, Answer)>,
    pub secrets: Secrets,
    /// Does not run `load`, only looks whether the script has it.
    #[serde(default)]
    pub only_looks: bool,
}

/// What a script asks with `fetch`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub url: String,
    /// In capitals.
    pub method: String,
    /// Their names in lower case, each once.
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

impl Asked {
    /// What of it is too large to be sent.
    pub fn excess(&self) -> Option<&'static str> {
        let headers = self.headers.iter();
        let headers = headers.map(|(name, value)| name.len() + value.len());
        let body = self.body.as_ref().map_or(0, Vec::len);
        if self.url.len() + self.method.len() > LONGEST_URL {
            Some("fetch: an address can have 8 KB")
        } else if headers.sum::<usize>() > LARGEST_HEADERS {
            Some("fetch: all headers together can have 16 KB")
        } else if body > LARGEST_BODY {
            Some("fetch: a body can have 64 KB")
        } else {
            None
        }
    }
}

/// The texts of all secrets of a screen, which nothing may repeat: many sites repeat what they were
/// asked. A script could still hide one in its data, but no site gets it besides those that the
/// plugin names.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secrets(Vec<String>);

/// Of a shorter secret, such as `1`, every text would lose letters.
const SHORTEST: usize = 6;

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} secrets", self.0.len())
    }
}

impl Secrets {
    /// `spellings` writes one in all the ways in which it can come back.
    pub fn of(screen: &Screen, spellings: fn(&str) -> Vec<String>) -> Secrets {
        let secrets = screen.secrets.values().map(|its| its.reveal());
        let secrets = secrets.filter(|its| its.chars().count() >= SHORTEST);
        let mut secrets: Vec<_> = secrets.flat_map(spellings).collect();
        // One can be the beginning of another.
        secrets.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        secrets.dedup();
        Secrets(secrets)
    }

    pub fn hide(&self, mut text: String) -> String {
        for secret in &self.0 {
            if text.contains(secret) {
                text = text.replace(secret, "…");
            }
        }
        text
    }

    /// Of a message for people, which the engine can have cut within a secret.
    pub fn hide_parts(&self, text: String) -> String {
        let mut text = self.hide(text);
        for secret in &self.0 {
            let start = secret.char_indices().nth(SHORTEST);
            let start = &secret[..start.map_or(secret.len(), |(end, _)| end)];
            while let Some(at) = text.find(start) {
                let same = text[at..].chars().zip(secret.chars());
                let same = same.take_while(|(its, mine)| its == mine);
                let length: usize = same.map(|(letter, _)| letter.len_utf8()).sum();
                text.replace_range(at..at + length, "…");
            }
        }
        text
    }

    pub fn hide_in(&self, value: &mut Value) {
        if self.0.is_empty() {
            return;
        }
        match value {
            Value::String(text) => *text = self.hide(mem::take(text)),
            Value::Number(number) => {
                let text = number.to_string();
                let hidden = self.hide(text.clone());
                if hidden != text {
                    *value = hidden.into();
                }
            }
            Value::Array(all) => all.iter_mut().for_each(|its| self.hide_in(its)),
            Value::Object(all) => {
                if all.keys().any(|key| self.hide(key.clone()) != *key) {
                    let old = mem::take(all).into_iter();
                    *all = old.map(|(key, its)| (self.hide(key), its)).collect();
                }
                all.values_mut().for_each(|its| self.hide_in(its));
            }
            _ => {}
        }
    }
}

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Answer {
    Came(Came),
    /// No site has answered. The reason, in English.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Came {
    pub status: u16,
    /// After all redirects.
    pub url: String,
    /// Their names in lower case, each once.
    pub headers: Vec<(String, String)>,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Body {
    /// So many bytes follow the message.
    Bytes(u32),
    /// A JPEG or PNG, which the program keeps. The script gets this name for it.
    Picture(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadReply {
    /// What the script has printed.
    pub log: Vec<String>,
    pub step: Result<LoadStep, JobError>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LoadStep {
    /// It waits for the answers to these.
    Asks(Vec<Asked>),
    /// What `load` has returned: so many bytes of JSON follow the message.
    Data(u32),
}

/// How the names of pictures begin that data can have. In a sample the name of a file follows it.
pub const PICTURE: &str = "picture:";
