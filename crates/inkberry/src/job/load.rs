//! Runs the function `load` of a plugin in a short process of its own, see `inkberry_core::load`.

use std::cell::{Cell, RefCell};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::thread;

use inkberry_core::job::JobError;
use inkberry_core::load::{Answer, Asked, Body, LoadReply, LoadRequest, LoadStep, Secrets};
use serde_json::json;

use super::confine::{CONFINES, confine};
use super::{STACK, limit, message, read_exactly, read_message, script, set_limits};
use crate::plugins::cut;

/// What `load` may return, in bytes of JSON.
const LARGEST_DATA: usize = 1 << 20;
/// Of a reply, with the bodies of all requests in it.
const LARGEST_REPLY: usize = 2 << 20;
const MOST_LINES: usize = 100;
const LONGEST_LINE: usize = 1000;

/// What a run has come to.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Asks(Vec<Asked>),
    /// What `load` has returned, as JSON that nobody has read yet.
    Data(Vec<u8>),
}

/// With what the script has printed.
pub type Reply = (Vec<String>, Result<Step, JobError>);

/// Has `program` run the script. `bodies` belong to those of the answers that have bytes.
pub fn run(program: &Path, request: &LoadRequest, bodies: &[&[u8]]) -> Reply {
    let mut input = message(request);
    input.extend(bodies.iter().copied().flatten());
    // The zone of the local time in a script.
    let zone = request.context["panel"]["time_zone"].as_str();
    let zone = zone.unwrap_or("UTC");
    let write = move |mut stdin: std::process::ChildStdin| stdin.write_all(&input);
    let reply = super::ask(program, "load-job", zone, write, |mut output| {
        let reply: LoadReply = read_message(&mut output, LARGEST_REPLY)?;
        let step = match reply.step {
            Ok(LoadStep::Asks(asks)) => Ok(Step::Asks(asks)),
            Ok(LoadStep::Data(length)) => {
                Ok(Step::Data(read_exactly(&mut output, length, LARGEST_DATA)?))
            }
            Err(error) => Err(error),
        };
        Ok((reply.log, step))
    });
    reply.unwrap_or_else(|error| (Vec::new(), Err(error)))
}

/// The hidden command `inkberry load-job`: reads a request from stdin and writes the reply to stdout.
pub fn child() -> ExitCode {
    let is_open = CONFINES && confine().is_err();
    set_limits();
    let work = move || {
        let input = &mut io::stdin().lock();
        let failed = |error| {
            (
                Vec::new(),
                Err(JobError::Failed(format!("request: {error}"))),
            )
        };
        let request: LoadRequest = match read_message(input, usize::MAX) {
            Ok(request) => request,
            Err(error) => return failed(error),
        };
        if is_open {
            return (Vec::new(), Err(JobError::NotConfined));
        }
        match Talk::read(&request, input) {
            Ok(talk) => make(&request, talk),
            Err(error) => failed(error),
        }
    };
    let crashed = (Vec::new(), Err(JobError::Crashed));
    let (log, mut result) = thread::Builder::new()
        .stack_size(STACK)
        .spawn(work)
        .expect("a thread starts")
        .join()
        .unwrap_or(crashed);
    if result.is_err() && limit::hit() {
        result = Err(JobError::TooMuchMemory);
    }
    match write_reply(io::stdout().lock(), log, result) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn make(request: &LoadRequest, talk: Talk) -> Reply {
    let talk = Rc::new(talk);
    let returned = script::load(request, &talk);
    let step = returned.and_then(|json| {
        let asks = talk.asks.take();
        if !asks.is_empty() {
            return Ok(Step::Asks(asks));
        }
        match json.len() > LARGEST_DATA {
            true => Err(JobError::Failed(
                "`load` returned more than 1 MB".to_owned(),
            )),
            false => Ok(Step::Data(json.into_bytes())),
        }
    });
    (talk.log.take(), step)
}

fn write_reply(
    mut output: impl Write,
    log: Vec<String>,
    result: Result<Step, JobError>,
) -> io::Result<()> {
    let (step, data) = match result {
        Ok(Step::Asks(asks)) => (Ok(LoadStep::Asks(asks)), Vec::new()),
        Ok(Step::Data(data)) => (Ok(LoadStep::Data(data.len() as u32)), data),
        Err(error) => (Err(error), Vec::new()),
    };
    let mut reply = message(&LoadReply {
        log: log.clone(),
        step,
    });
    if reply.len() > LARGEST_REPLY {
        let error = "the requests of `load` are too large".to_owned();
        let step = Err(JobError::Failed(error));
        reply = message(&LoadReply { log, step });
    }
    output.write_all(&reply)?;
    output.write_all(&data)?;
    output.flush()
}

/// What a script and the web have said to each other. The languages for scripts share it.
pub struct Talk {
    /// Each is used once: who asks the same twice gets two answers.
    answers: Vec<(Asked, Answer, Cell<bool>)>,
    /// Those of the answers that have some, by their places in `answers`.
    bodies: Vec<Vec<u8>>,
    asks: RefCell<Vec<Asked>>,
    log: RefCell<Vec<String>>,
    secrets: Secrets,
}

impl Talk {
    fn read(request: &LoadRequest, input: &mut impl Read) -> io::Result<Talk> {
        let mut bodies = Vec::new();
        for (_, answer) in &request.answers {
            bodies.push(match answer {
                Answer::Came(came) => match came.body {
                    Body::Bytes(length) => read_exactly(input, length, usize::MAX)?,
                    Body::Picture(_) => Vec::new(),
                },
                Answer::Failed(_) => Vec::new(),
            });
        }
        let answers = request.answers.iter().cloned();
        Ok(Talk {
            answers: answers
                .map(|(asked, answer)| (asked, answer, Cell::new(false)))
                .collect(),
            bodies,
            asks: RefCell::default(),
            log: RefCell::default(),
            secrets: request.secrets.clone(),
        })
    }

    /// The answer in JSON, with the number of its body for `text` and `bytes`. None: it has to be
    /// fetched first.
    pub fn ask(&self, asked: Asked) -> Result<Option<String>, String> {
        if let Some(excess) = asked.excess() {
            return Err(excess.to_owned());
        }
        let mut answers = self.answers.iter().enumerate();
        let answer = answers.find(|(_, (its, _, is_used))| !is_used.get() && *its == asked);
        let Some((place, (_, answer, is_used))) = answer else {
            self.asks.borrow_mut().push(asked);
            return Ok(None);
        };
        is_used.set(true);
        let answer = match answer {
            Answer::Failed(reason) => json!({ "failed": reason }),
            Answer::Came(came) => {
                let mut answer = json!({
                    "status": came.status,
                    "url": came.url,
                    "headers": came.headers,
                });
                match &came.body {
                    Body::Bytes(_) => answer["body"] = place.into(),
                    Body::Picture(name) => answer["picture"] = name.as_str().into(),
                }
                answer
            }
        };
        Ok(Some(answer.to_string()))
    }

    /// Whether it has asked for something that is not there yet.
    pub fn waits(&self) -> bool {
        !self.asks.borrow().is_empty()
    }

    pub fn bytes(&self, body: usize) -> &[u8] {
        self.bodies.get(body).map_or(&[], Vec::as_slice)
    }

    /// In the letters that the answer names.
    pub fn text(&self, body: usize) -> String {
        let kind = match self.answers.get(body) {
            Some((_, Answer::Came(came), _)) => {
                let mut headers = came.headers.iter();
                headers.find(|(name, _)| name == "content-type")
            }
            _ => None,
        };
        let kind = kind.map_or("", |(_, kind)| kind).to_ascii_lowercase();
        let letters = kind.split_once("charset=").map_or("", |(_, rest)| rest);
        let letters = letters.split(';').next().unwrap_or_default();
        text(self.bytes(body), letters.trim_matches([' ', '"', '\'']))
    }

    pub fn print(&self, line: &str) {
        let mut log = self.log.borrow_mut();
        if log.len() < MOST_LINES {
            log.push(self.start(line, LONGEST_LINE));
        }
    }

    /// Hides the secrets first, because later a part of one would be left.
    pub fn start(&self, text: &str, longest: usize) -> String {
        cut(&self.secrets.hide_parts(text.to_owned()), longest)
    }
}

/// Reads UTF-8, whatever name another encoding has, except the one that Western sites still use.
pub fn text(bytes: &[u8], letters: &str) -> String {
    match letters {
        "iso-8859-1" | "latin1" | "windows-1252" => bytes.iter().map(|&byte| latin(byte)).collect(),
        _ => {
            let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
            String::from_utf8_lossy(bytes).into_owned()
        }
    }
}

/// Of windows-1252, which is ISO 8859-1 with letters in the place of its control characters.
fn latin(byte: u8) -> char {
    const MORE: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => MORE[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}
