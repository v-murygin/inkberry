//! Runs a plugin's script: here in JavaScript, and in `python` in Python. The ending of its file tells
//! which.
#![cfg_attr(not(any(feature = "scripts", feature = "python")), allow(dead_code))]

use std::rc::Rc;

use inkberry_core::Map;
use inkberry_core::job::{JobError, JobRequest};
use inkberry_core::load::LoadRequest;
use inkberry_core::manifest::Manifest;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::Value;

use super::load::Talk;
use super::panel;
#[cfg(feature = "python")]
use super::python;
#[cfg(not(feature = "scripts"))]
use nothing as engine;
#[cfg(not(feature = "python"))]
use nothing as python;

/// On top of the job's own limit, until the engine is dropped.
pub(super) const MEMORY_LIMIT: usize = 16 << 20;
/// So many letters of what a script throws.
pub(super) const LONGEST: usize = 350;

pub struct ScriptResult {
    /// What the template sees as `result`.
    pub view: Value,
    pub state: Map,
    pub items: Map,
}

/// The second argument of `run`.
#[derive(Serialize)]
pub(super) struct Surroundings<'a> {
    data: &'a Map,
    settings: &'a Map,
    state: &'a Map,
    now: Timestamp,
    panel: Value,
    view: &'a Option<String>,
}

/// The first so many letters of a text, for people.
pub(super) type Start<'a> = &'a dyn Fn(&str, usize) -> String;

/// Whether this program runs all scripts of a plugin.
pub fn runs(manifest: &Manifest) -> bool {
    let (scripts, python) = (cfg!(feature = "scripts"), cfg!(feature = "python"));
    let mut files = manifest.code_files().into_iter();
    files.all(|file| if is_python(file) { python } else { scripts })
}

fn is_python(file: &str) -> bool {
    file.ends_with(".py")
}

/// Runs the script for `request`. An endless one is stopped only by the end of the process.
pub fn run(source: &str, request: &JobRequest) -> Result<ScriptResult, JobError> {
    let surroundings = Surroundings {
        data: &request.data,
        settings: &request.settings,
        state: &request.state,
        now: request.now,
        panel: panel(request),
        view: &request.view,
    };
    let file = request.plugin.script_file.as_deref();
    let returned = match is_python(file.unwrap_or_default()) {
        true => python::run(source, request, &surroundings),
        false => engine::run(source, request, &surroundings),
    }?;
    // In a list, because the reply of the job wraps the state once more, and the parent reads
    // only so many levels.
    let list = format!("[{returned}]");
    let [returned] = serde_json::from_str(&list)
        .map_err(|error| JobError::Failed(format!("what `run` returned: {error}")))?;
    let Value::Object(mut returned) = returned else {
        return Err(JobError::Failed("`run` must return an object".to_owned()));
    };
    let view = returned.remove("view").unwrap_or_default();
    let mut object = |key| match returned.remove(key) {
        None => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(JobError::Failed(format!("`{key}` must be an object"))),
    };
    Ok(ScriptResult {
        view,
        state: object("state")?.unwrap_or_else(|| request.state.clone()),
        items: object("items")?.unwrap_or_default(),
    })
}

/// Runs `load` as far as it goes with the answers in `talk`, which hears what else it asks. What it
/// returns as JSON, or nothing if it waits.
pub fn load(request: &LoadRequest, talk: &Rc<Talk>) -> Result<String, JobError> {
    match is_python(&request.file) {
        true => python::load(request, talk),
        false => engine::load(request, talk),
    }
}

/// Puts the script's text on one line without control characters.
pub(super) fn failed(message: &str) -> JobError {
    let line = message.replace('\n', ", ").replace(char::is_control, "");
    JobError::Failed(line)
}

/// Stands for a language that this program does not have.
#[cfg(not(all(feature = "scripts", feature = "python")))]
mod nothing {
    use super::*;

    pub fn run(_: &str, _: &JobRequest, _: &Surroundings) -> Result<String, JobError> {
        Err(failed("this build cannot run scripts"))
    }

    pub fn load(_: &LoadRequest, _: &Rc<Talk>) -> Result<String, JobError> {
        Err(failed("this build cannot run scripts"))
    }
}

#[cfg(feature = "scripts")]
mod engine {
    use inkberry_core::load::Asked;
    use rquickjs::convert::Coerced;
    use rquickjs::function::Opt;
    use rquickjs::{
        ArrayBuffer, CatchResultExt, CaughtError, Context, Ctx, Error, Exception, Function, Module,
        Runtime, Value as JsValue,
    };

    use super::*;
    use crate::plugins::cut;

    /// The name of every script that draws, whatever its file is called.
    const NAME: &str = "main.js";
    /// What a script finds that asks: `fetch` and what belongs to it.
    const WEB: &str = include_str!("web.js");
    const STACK: usize = 256 << 10;
    /// So many letters of the place where a script throws.
    const LONGEST_PLACE: usize = 100;

    pub fn run(
        source: &str,
        request: &JobRequest,
        surroundings: &Surroundings,
    ) -> Result<String, JobError> {
        with_engine(NAME, &cut, |ctx| call(ctx, source, request, surroundings))
    }

    pub fn load(request: &LoadRequest, talk: &Rc<Talk>) -> Result<String, JobError> {
        let start = |text: &str, longest| talk.start(text, longest);
        with_engine(&request.file, &start, |ctx| call_load(ctx, request, talk))
    }

    /// The engine and all its memory are gone when this returns. `name` is that of the script.
    fn with_engine(
        name: &str,
        start: Start,
        work: impl FnOnce(&Ctx) -> Result<String, Error>,
    ) -> Result<String, JobError> {
        let failed = |error| explain(name, start, CaughtError::Error(error));
        let runtime = Runtime::new().map_err(failed)?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(STACK);
        let context = Context::full(&runtime).map_err(failed)?;
        context.with(|ctx| {
            let result = work(&ctx).catch(&ctx);
            result.map_err(|error| explain(name, start, error))
        })
    }

    /// The function that a script exports, with the clock already standing still.
    fn exported<'js>(
        ctx: &Ctx<'js>,
        name: &str,
        source: &str,
        function: &str,
    ) -> Result<Function<'js>, Error> {
        let (module, loaded) = Module::declare(ctx.clone(), name, source)?.eval()?;
        loaded.finish::<()>()?;
        let exported = module.get::<_, JsValue>(function)?.into_function();
        exported.ok_or_else(|| {
            let message = format!("{name} must export a function called `{function}`");
            Exception::throw_message(ctx, &message)
        })
    }

    fn call_load(ctx: &Ctx, request: &LoadRequest, talk: &Rc<Talk>) -> Result<String, Error> {
        ctx.eval::<(), _>(stopped_clock(request.now))?;
        open_web(ctx, talk)?;
        let load = exported(ctx, &request.file, &request.code, "load")?;
        if request.only_looks {
            return Ok("null".to_owned());
        }
        let returned = load.call::<_, JsValue>((to_js(ctx, &request.context)?,))?;
        let returned = match returned.as_promise().map(|promise| promise.finish()) {
            None => returned,
            Some(Err(Error::WouldBlock)) if talk.waits() => return Ok(String::new()),
            Some(Err(Error::WouldBlock)) => {
                let message = "`load` waits for something that never comes";
                return Err(Exception::throw_message(ctx, message));
            }
            Some(returned) => returned?,
        };
        let json = ctx.json_stringify(returned)?;
        json.map_or(Ok("null".to_owned()), |json| json.to_string())
    }

    #[expect(unsafe_code, reason = "the engine has no other way to read its bytes")]
    fn copy(buffer: &ArrayBuffer) -> Option<Vec<u8>> {
        // SAFETY: no script runs before the bytes are copied.
        unsafe { buffer.as_bytes() }.map(<[u8]>::to_vec)
    }

    /// Gives the script `fetch` and what belongs to it, see `web.js`.
    fn open_web(ctx: &Ctx, talk: &Rc<Talk>) -> Result<(), Error> {
        let its = talk.clone();
        let ask =
            move |ctx: Ctx, url: String, method: String, headers: String, body: Opt<JsValue>| {
                let body = body.0.as_ref().and_then(JsValue::as_object);
                let body = body.and_then(|body| ArrayBuffer::from_object(body.clone()));
                let asked = Asked {
                    url,
                    method,
                    headers: serde_json::from_str(&headers).unwrap_or_default(),
                    body: body.and_then(|body| copy(&body)),
                };
                let answer = its.ask(asked);
                answer.map_err(|problem| Exception::throw_message(&ctx, &problem))
            };
        let its = talk.clone();
        let text_of = move |body: usize| its.text(body);
        let its = talk.clone();
        let bytes_of = move |ctx, body: usize| ArrayBuffer::new_copy(ctx, its.bytes(body));
        let encode = |ctx, text: Coerced<String>| ArrayBuffer::new_copy(ctx, text.0.as_bytes());
        let decode = |bytes: ArrayBuffer, encoding: String| {
            crate::job::load::text(&copy(&bytes).unwrap_or_default(), &encoding)
        };
        let its = talk.clone();
        let print = move |line: Coerced<String>| its.print(&line.0);
        let its = talk.clone();
        let start = move |text: String| its.start(&text, 60);
        let open = ctx.eval::<Function, _>(WEB)?;
        open.call::<_, ()>((
            Function::new(ctx.clone(), ask)?,
            Function::new(ctx.clone(), text_of)?,
            Function::new(ctx.clone(), bytes_of)?,
            Function::new(ctx.clone(), encode)?,
            Function::new(ctx.clone(), decode)?,
            Function::new(ctx.clone(), print)?,
            Function::new(ctx.clone(), start)?,
        ))
    }

    fn call(
        ctx: &Ctx,
        source: &str,
        request: &JobRequest,
        surroundings: &Surroundings,
    ) -> Result<String, Error> {
        ctx.eval::<(), _>(stopped_clock(request.now))?;
        let run = exported(ctx, NAME, source, "run")?;
        let returned =
            run.call::<_, JsValue>((to_js(ctx, &request.event)?, to_js(ctx, surroundings)?))?;
        if returned.is_promise() {
            return Err(Exception::throw_message(ctx, "`run` must not be async"));
        }
        ctx.json_stringify(returned)?
            .map_or(Ok("null".to_owned()), |json| json.to_string())
    }

    /// Makes the clock stand still and chance repeat itself, so that a picture depends only on its
    /// request.
    fn stopped_clock(now: Timestamp) -> String {
        let now = now.as_millisecond();
        format!(
            "{{
                const D = Date, now = {now};
                D.now = () => now;
                globalThis.Date = D.prototype.constructor = new Proxy(D, {{
                    apply: () => new D(now).toString(),
                    construct: (_, a, target) => Reflect.construct(D, a.length ? a : [now], target),
                }});
                delete globalThis.performance;
                let chance = 1 + now % 2147483646;
                Math.random = () => (chance = chance * 48271 % 2147483647) / 2147483647;
            }}"
        )
    }

    fn to_js<'js>(ctx: &Ctx<'js>, value: &impl Serialize) -> Result<JsValue<'js>, Error> {
        ctx.json_parse(serde_json::to_vec(value).expect("plain data always becomes JSON"))
    }

    /// `name` is that of the script.
    fn explain(name: &str, start: Start, error: CaughtError) -> JobError {
        match error {
            CaughtError::Error(Error::Allocation) => JobError::TooMuchMemory,
            CaughtError::Error(error) => failed(&format!("{name}: {error}")),
            CaughtError::Exception(exception) => explain_exception(name, start, &exception),
            // Thrown when not even an error object fits into the memory.
            CaughtError::Value(value) if value.is_null() => JobError::TooMuchMemory,
            CaughtError::Value(value) => {
                let text = value.get::<Coerced<String>>().map(|Coerced(text)| text);
                let text = text.unwrap_or_else(|_| format!("{value:?}"));
                failed(&format!("{name} threw {}", start(&text, LONGEST)))
            }
        }
    }

    fn explain_exception(script: &str, start: Start, exception: &Exception) -> JobError {
        let name = exception.get::<_, Coerced<String>>("name");
        let name = name.map_or_else(|_| String::new(), |Coerced(name)| name);
        let message = exception.message().unwrap_or_default();
        if name == "InternalError" && (message.is_empty() || message.starts_with("out of memory")) {
            return JobError::TooMuchMemory;
        }
        let message = if message.is_empty() { name } else { message };
        let stack = exception.stack().unwrap_or_default();
        let place = stack.lines().find(|line| line.contains(script));
        // The place must stay, however long the message is.
        let message = start(&message, LONGEST);
        failed(&match place {
            Some(place) => format!("{message}, {}", cut(place.trim(), LONGEST_PLACE)),
            None => message,
        })
    }
}
