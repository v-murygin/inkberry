//! Runs a plugin's script.

use inkberry_core::Map;
use inkberry_core::job::{JobError, JobRequest};
use serde_json::Value;

pub struct ScriptResult {
    /// What the template sees as `result`.
    pub view: Value,
    pub state: Map,
    pub items: Map,
}

#[cfg(feature = "scripts")]
pub use engine::run;

#[cfg(not(feature = "scripts"))]
pub fn run(_source: &str, _request: &JobRequest) -> Result<ScriptResult, JobError> {
    let refusal = "this build cannot run scripts";
    Err(JobError::Failed(refusal.to_owned()))
}

#[cfg(feature = "scripts")]
mod engine {
    use jiff::Timestamp;
    use rquickjs::convert::Coerced;
    use rquickjs::{
        CatchResultExt, CaughtError, Context, Ctx, Error, Exception, Module, Runtime,
        Value as JsValue,
    };
    use serde::Serialize;

    use super::*;
    use crate::job::panel;
    use crate::plugins::cut;

    /// The name of every script, whatever its file is called.
    const NAME: &str = "main.js";
    /// On top of the job's own limit, until the engine is dropped.
    const MEMORY_LIMIT: usize = 16 << 20;
    const STACK: usize = 256 << 10;
    /// So many letters of what a script throws, and of the place where it did.
    const LONGEST: usize = 350;
    const LONGEST_PLACE: usize = 100;

    /// The second argument of `run`.
    #[derive(Serialize)]
    struct Surroundings<'a> {
        data: &'a Map,
        settings: &'a Map,
        state: &'a Map,
        now: Timestamp,
        panel: Value,
        view: &'a Option<String>,
    }

    /// Runs the script for `request`. An endless one is stopped only by the end of the process.
    pub fn run(source: &str, request: &JobRequest) -> Result<ScriptResult, JobError> {
        // In a list, because the reply of the job wraps the state once more, and the parent reads
        // only so many levels.
        let list = format!("[{}]", returned_json(source, request)?);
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

    /// The engine and all its memory are gone when this returns.
    fn returned_json(source: &str, request: &JobRequest) -> Result<String, JobError> {
        let runtime = Runtime::new().map_err(|error| explain(CaughtError::Error(error)))?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(STACK);
        let context =
            Context::full(&runtime).map_err(|error| explain(CaughtError::Error(error)))?;
        context.with(|ctx| call(&ctx, source, request).catch(&ctx).map_err(explain))
    }

    fn call(ctx: &Ctx, source: &str, request: &JobRequest) -> Result<String, Error> {
        ctx.eval::<(), _>(stopped_clock(request.now))?;
        let (module, loaded) = Module::declare(ctx.clone(), NAME, source)?.eval()?;
        loaded.finish::<()>()?;
        let Some(run) = module.get::<_, JsValue>("run")?.into_function() else {
            let message = format!("{NAME} must export a function called `run`");
            return Err(Exception::throw_message(ctx, &message));
        };
        let surroundings = Surroundings {
            data: &request.data,
            settings: &request.settings,
            state: &request.state,
            now: request.now,
            panel: panel(request),
            view: &request.view,
        };
        let returned =
            run.call::<_, JsValue>((to_js(ctx, &request.event)?, to_js(ctx, &surroundings)?))?;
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

    fn explain(error: CaughtError) -> JobError {
        match error {
            CaughtError::Error(Error::Allocation) => JobError::TooMuchMemory,
            CaughtError::Error(error) => failed(&format!("{NAME}: {error}")),
            CaughtError::Exception(exception) => explain_exception(&exception),
            // Thrown when not even an error object fits into the memory.
            CaughtError::Value(value) if value.is_null() => JobError::TooMuchMemory,
            CaughtError::Value(value) => {
                let text = value.get::<Coerced<String>>().map(|Coerced(text)| text);
                let text = text.unwrap_or_else(|_| format!("{value:?}"));
                failed(&format!("{NAME} threw {}", cut(&text, LONGEST)))
            }
        }
    }

    fn explain_exception(exception: &Exception) -> JobError {
        let name = exception.get::<_, Coerced<String>>("name");
        let name = name.map_or_else(|_| String::new(), |Coerced(name)| name);
        let message = exception.message().unwrap_or_default();
        if name == "InternalError" && (message.is_empty() || message.starts_with("out of memory")) {
            return JobError::TooMuchMemory;
        }
        let message = if message.is_empty() { name } else { message };
        let stack = exception.stack().unwrap_or_default();
        let place = stack.lines().find(|line| line.contains(NAME));
        // The place must stay, however long the message is.
        let message = cut(&message, LONGEST);
        failed(&match place {
            Some(place) => format!("{message}, {}", cut(place.trim(), LONGEST_PLACE)),
            None => message,
        })
    }

    /// Puts the script's text on one line without control characters.
    fn failed(message: &str) -> JobError {
        let line = message.replace('\n', ", ").replace(char::is_control, "");
        JobError::Failed(line)
    }
}
