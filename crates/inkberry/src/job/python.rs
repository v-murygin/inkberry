//! Runs a plugin's script in Python, by the interpreter Monty. It gets nothing of the system: no file,
//! no network, no clock.

use std::sync::atomic::Ordering::Relaxed;

use inkberry_core::job::{JobError, JobRequest};
use inkberry_core::load::{Asked, LoadRequest};
use jiff::Timestamp;
use monty::{MontyRepl, ReplFunctionCall, ReplProgress, ReplStartError};
use monty_types::unstable::{MontyNode, node};
use monty_types::{
    BASELINE_MEMORY, CompileOptions, DateTimeSource, ExcType, ExtFunctionResult, LIVE_MEMORY,
    ModuleRead, MontyException, MontyObject, NameLookupResult, NamedValues, OsFunctionCall,
    OsPolicy, PrintWriter, ProcessTime, RandomSeed, RandomStart, ResourceLimits, ResourceTracker,
    SandboxTimeZone, SleepMode, find_module_file,
};

use super::load::Talk;
use super::script::{LONGEST, MEMORY_LIMIT, Start, Surroundings, failed};
use crate::plugins::cut;

/// The name of every script that draws, whatever its file is called.
const NAME: &str = "main.py";
/// Runs the script and calls its function, with JSON on both sides.
const CALL: &str = include_str!("python/call.py");
/// What a script finds that asks: `fetch`.
const WEB: &str = include_str!("python/web.py");
/// The file of a script in the eyes of Monty, because `exec` runs it.
const FILE: &str = "<string>";
/// The functions that `web.py` takes from here.
const OURS: [&str; 4] = ["_ask", "_text", "_bytes", "_start"];
/// Modules of Python that Monty does not have, as far as a plugin needs them.
const MODULES: [(&str, &str); 3] = [
    ("/hmac.py", include_str!("python/hmac.py")),
    ("/urllib/__init__.py", ""),
    ("/urllib/parse.py", include_str!("python/parse.py")),
];

/// What `run` of the script returns, as JSON.
pub fn run(source: &str, request: &JobRequest, ctx: &Surroundings) -> Result<String, JobError> {
    let script = Script {
        name: NAME,
        start: &cut,
        talk: None,
        printed: String::new(),
    };
    let policy = policy(request.now, &request.locale.time_zone);
    let arguments = json_of(&(&request.event, ctx));
    script.call(source, "run", Some(arguments), policy)
}

/// What `load` of the script returns, as JSON, or nothing if it waits. `talk` hears what it asks.
pub fn load(request: &LoadRequest, talk: &Talk) -> Result<String, JobError> {
    let script = Script {
        name: &request.file,
        start: &|text, longest| talk.start(text, longest),
        talk: Some(talk),
        printed: String::new(),
    };
    let zone = request.context["panel"]["time_zone"].as_str();
    let policy = policy(request.now, zone.unwrap_or("UTC"));
    let arguments = (!request.only_looks).then(|| json_of(&(&request.context,)));
    match script.call(&request.code, "load", arguments, policy) {
        // The run has ended at that request, so that no `except` could see it.
        Err(_) if talk.waits() => Ok(String::new()),
        returned => returned,
    }
}

struct Script<'a> {
    name: &'a str,
    start: Start<'a>,
    /// None: it may not ask.
    talk: Option<&'a Talk>,
    printed: String,
}

impl Script<'_> {
    /// Without `arguments` it only looks whether the script has the function. An endless one is
    /// stopped only by the end of the process.
    fn call(
        mut self,
        source: &str,
        function: &str,
        arguments: Option<String>,
        policy: OsPolicy,
    ) -> Result<String, JobError> {
        let returned = self.run(source, function, arguments, policy);
        if let Some(talk) = self.talk {
            self.printed.lines().for_each(|line| talk.print(line));
        }
        returned
    }

    fn run(
        &mut self,
        source: &str,
        function: &str,
        arguments: Option<String>,
        policy: OsPolicy,
    ) -> Result<String, JobError> {
        // Monty measures from here.
        BASELINE_MEMORY.store(LIVE_MEMORY.load(Relaxed), Relaxed);
        let limits = ResourceLimits {
            max_memory: Some(MEMORY_LIMIT),
            ..ResourceLimits::default()
        };
        let tracker = ResourceTracker::new(limits);
        let session = MontyRepl::new(self.name, tracker, CompileOptions::default());
        let mut session = session.with_os_policy(policy);
        (session, _) = self.feed(session, CALL, Vec::new())?;
        let mut names = "'__name__': 'plugin'".to_owned();
        if self.talk.is_some() {
            let ours = OURS.map(|name| (name.to_owned(), MontyObject::function(name, None)));
            (session, _) = self.feed(session, WEB, ours.into())?;
            names += ", 'fetch': fetch";
        }
        let inputs = [
            (
                "_source",
                MontyObject::string(source.trim_start_matches('\u{feff}')),
            ),
            (
                "_arguments",
                arguments.map_or(MontyObject::none(), MontyObject::string),
            ),
        ];
        let inputs = inputs.map(|(name, value)| (name.to_owned(), value));
        let call = format!("_call(_source, {{{names}}}, '{function}', _arguments)");
        let (_, returned) = self.feed(session, &call, inputs.into())?;
        let missing = || {
            failed(&format!(
                "{} has no function called `{function}`",
                self.name
            ))
        };
        returned
            .as_ref()
            .as_str()
            .map(str::to_owned)
            .ok_or_else(missing)
    }

    /// Runs `code` to its end.
    fn feed(
        &mut self,
        session: MontyRepl,
        code: &str,
        inputs: Vec<(String, MontyObject)>,
    ) -> Result<(MontyRepl, MontyObject), JobError> {
        let (name, start) = (self.name, self.start);
        let explain = |error: Box<ReplStartError>| explain(name, start, &error.error);
        let inputs = NamedValues::from(inputs);
        let mut progress = session
            .feed_start(code, inputs, PrintWriter::collect_string(&mut self.printed))
            .map_err(explain)?;
        loop {
            let print = PrintWriter::collect_string(&mut self.printed);
            progress = match progress {
                ReplProgress::Complete { repl, value } => return Ok((repl, value)),
                ReplProgress::FunctionCall(call) => {
                    let answer = answer(self.talk, &call).ok_or(JobError::Crashed)?;
                    call.resume(answer, print)
                }
                ReplProgress::OsCall(call) => {
                    let module = match &call.function_call {
                        OsFunctionCall::Import(import) => find_module_file(import, read_module),
                        _ => None,
                    };
                    let result = module.unwrap_or_else(|| call.function_call.no_handler_result());
                    call.resume(result, print)
                }
                ReplProgress::NameLookup(name) => name.resume(NameLookupResult::Undefined, print),
                ReplProgress::ResolveFutures(_) => {
                    let message = "waits for something that never comes";
                    return Err(failed(&format!("{name} {message}")));
                }
            }
            .map_err(explain)?;
        }
    }
}

/// What a function of ours gives. None: it has to be fetched first, and the run ends.
fn answer(talk: Option<&Talk>, call: &ReplFunctionCall) -> Option<ExtFunctionResult> {
    let name = &call.function_name;
    // Monty also asks for every function that the script calls and nobody has defined.
    let Some(talk) = talk.filter(|_| OURS.contains(&name.as_str())) else {
        return Some(ExtFunctionResult::NotFound(name.clone()));
    };
    let text = |index| {
        let text = call.args.arg(index)?.as_str()?;
        Some(text.to_owned())
    };
    let place = || {
        let place = call.args.arg(0)?.as_int()?;
        usize::try_from(place).ok()
    };
    let value = match name.as_str() {
        "_ask" => {
            let body = call.args.arg(3).map(node);
            let asked = Asked {
                url: text(0).unwrap_or_default(),
                method: text(1).unwrap_or_default(),
                headers: serde_json::from_str(&text(2).unwrap_or_default()).unwrap_or_default(),
                body: match body {
                    Some(MontyNode::Bytes(body)) => Some(body.clone()),
                    _ => None,
                },
            };
            match talk.ask(asked) {
                Ok(answer) => MontyObject::string(answer?),
                Err(problem) => {
                    return Some(MontyException::new(ExcType::ValueError, Some(problem)).into());
                }
            }
        }
        "_text" => MontyObject::string(talk.text(place().unwrap_or(usize::MAX))),
        "_bytes" => MontyObject::bytes(talk.bytes(place().unwrap_or(usize::MAX))),
        _ => MontyObject::string(talk.start(&text(0).unwrap_or_default(), 60)),
    };
    Some(value.into())
}

fn read_module(path: &str) -> ModuleRead {
    let found = MODULES.iter().find(|(name, _)| *name == path);
    found.map_or(ModuleRead::Missing, |(_, source)| {
        ModuleRead::Text((*source).to_owned())
    })
}

/// The clock stands still and chance repeats itself, as in JavaScript.
fn policy(now: Timestamp, zone: &str) -> OsPolicy {
    let now = now.as_millisecond();
    OsPolicy {
        datetime: DateTimeSource::Fixed {
            unix_seconds: now.div_euclid(1000),
            microsecond: now.rem_euclid(1000) as u32 * 1000,
        },
        timezone: SandboxTimeZone::named(zone).unwrap_or_default(),
        sleep: SleepMode::Zero,
        process_time: ProcessTime::Zero,
        random_start: RandomStart::Seed(RandomSeed::Int(now.into())),
    }
}

fn json_of(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("plain data always becomes JSON")
}

/// With the innermost line of the script.
fn explain(name: &str, start: Start, error: &MontyException) -> JobError {
    if error.exc_type() == ExcType::MemoryError {
        return JobError::TooMuchMemory;
    }
    let message = match error.summary() {
        // Monty cannot stop there and wait for an answer.
        its if its.contains("cannot suspend") => {
            "`fetch` and its answers do not work here, within `key=` or a generator for `sum`, `any`, \
             `join` and the like: put them into a list first, `[... for ...]`"
                .to_owned()
        }
        its => start(&its, LONGEST),
    };
    let mut frames = error.traceback().iter().rev();
    if let Some(frame) = frames.find(|frame| frame.filename == FILE) {
        return failed(&format!("{message}, {name}, line {}", frame.start.line));
    }
    // What is no Python at all has its line only in the message.
    let place = message.strip_suffix(')');
    let place = place.and_then(|its| its.rsplit_once(" (<string>, line "));
    failed(&match place {
        Some((what, line)) => format!("{what}, {name}, line {line}"),
        None => message,
    })
}
