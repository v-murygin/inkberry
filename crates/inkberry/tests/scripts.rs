mod common;

use std::fs;
use std::path::Path;

use common::request;
use inkberry::job::run_job;
use inkberry::new::create;
use inkberry::plugins::all;
use inkberry::problems::Kind;
use inkberry_core::job::{JobError, JobReply, JobRequest};
use serde_json::json;

/// A page with the script `source` and the state `{"n":1}`.
fn scripted(source: &str) -> JobRequest {
    let mut request = request("");
    request.plugin.script = Some(source.to_owned());
    request.state.insert("n".to_owned(), json!(1));
    request
}

/// The same in Python.
fn python(source: &str) -> JobRequest {
    let mut request = scripted(source);
    request.plugin.script_file = Some("main.py".to_owned());
    request
}

fn run(request: &JobRequest) -> Result<JobReply, JobError> {
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    run_job(program, request).map(|(reply, _)| reply)
}

#[cfg(feature = "scripts")]
mod with_scripts {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use inkberry::job::TIME_LIMIT;
    use inkberry_core::job::PluginEvent;
    use serde_json::Value;

    use super::*;

    /// Runs a script whose function `run` has the lines of `body`.
    fn run_body(body: &str) -> Result<JobReply, JobError> {
        run(&scripted(&format!(
            "export function run(event, ctx) {{ {body} }}"
        )))
    }

    fn failure(source: &str) -> String {
        match run(&scripted(source)) {
            Err(JobError::Failed(message)) => message,
            other => panic!("{source}: {other:?}"),
        }
    }

    /// What the script's expression gives, read from the state that it returns.
    fn value_of(expression: &str, event: PluginEvent) -> Value {
        let source =
            format!("export const run = (event, ctx) => ({{ state: {{ value: {expression} }} }})");
        let mut request = scripted(&source);
        request.event = event;
        request.data.insert("sky".to_owned(), json!("clear"));
        request.settings.insert("large".to_owned(), json!(true));
        run(&request).unwrap().state["value"].clone()
    }

    #[test]
    fn a_script_returns_view_state_and_items() {
        let mut request = scripted(
            "export function run(event, ctx) {
                ctx.state.n += 1;
                return { view: { sky: 'clear' }, state: ctx.state, items: { done: 'a' } };
            }",
        );
        request.plugin.template = "{{ t(result.sky) }}{{ t('n' ~ state.n) }}".to_owned();
        let reply = run(&request).unwrap();
        let expected = ["missing text: clear", "missing text: n2"];
        assert_eq!(reply.problems, expected);
        assert_eq!(Value::Object(reply.state), json!({ "n": 2 }));
        assert_eq!(Value::Object(reply.items), json!({ "done": "a" }));

        let reply = run_body("return { view: {} };").unwrap();
        assert_eq!(Value::Object(reply.state), json!({ "n": 1 }));
        assert!(reply.items.is_empty());
    }

    #[test]
    fn a_script_sees_the_event_and_the_request() {
        let action = |item| PluginEvent::Action {
            id: "done".to_owned(),
            item,
        };
        for (event, expected) in [
            (PluginEvent::Draw, json!({ "type": "draw" })),
            (
                action(Some(json!(["a", 1]))),
                json!({ "type": "action", "id": "done", "item": ["a", 1] }),
            ),
            (
                action(None),
                json!({ "type": "action", "id": "done", "item": null }),
            ),
        ] {
            assert_eq!(value_of("event", event), expected);
        }
        let expected = json!({
            "data": { "sky": "clear" },
            "settings": { "large": true },
            "state": { "n": 1 },
            "now": "2026-12-29T05:15:00Z",
            "panel": {
                "language": "en", "page_language": "en", "units": "metric", "place": null,
                "region": null, "time_zone": "Europe/Berlin", "first_weekday": 1, "clock": 24,
                "width": 200, "height": 100, "color": true,
            },
            "view": null,
        });
        assert_eq!(value_of("ctx", PluginEvent::Draw), expected);
    }

    #[test]
    fn templates_and_scripts_see_the_view() {
        let mut request =
            scripted("export const run = (event, ctx) => ({ state: { view: ctx.view } })");
        for view in [Some("hours"), None] {
            request.view = view.map(str::to_owned);
            assert_eq!(run(&request).unwrap().state["view"], json!(view));
        }
    }

    #[test]
    fn scripts_see_the_panel_without_the_line() {
        let source = "export const run = (event, ctx) => ({ state: { height: ctx.panel.height } })";
        let mut request = scripted(source);
        request.line = vec![("A".to_owned(), "Next".to_owned())];
        assert_eq!(run(&request).unwrap().state["height"], 94);
    }

    #[test]
    fn a_scripts_clock_is_the_requests() {
        for (expression, expected) in [
            ("Date.now()", json!(1_798_521_300_000_u64)),
            (
                "new Date().toISOString()",
                json!("2026-12-29T05:15:00.000Z"),
            ),
            ("new Date().getHours()", json!(6)),
            ("new Date(0).getTime()", json!(0)),
            ("Date().slice(0, 24)", json!("Tue Dec 29 2026 06:15:00")),
            ("new Date() instanceof Date", json!(true)),
            (
                "new (class extends Date {})().getTime()",
                json!(1_798_521_300_000_u64),
            ),
            (
                "new (new Date().constructor)().getTime()",
                json!(1_798_521_300_000_u64),
            ),
            ("typeof performance", json!("undefined")),
        ] {
            assert_eq!(
                value_of(expression, PluginEvent::Draw),
                expected,
                "{expression}"
            );
        }
    }

    /// The C library reads it from a file, which the job can do only before it is shut in.
    #[test]
    fn a_script_has_the_local_time() {
        let hour = |zone: &str, month: u8| {
            let mut request = scripted(&format!(
                "export const run = () => (
                    {{ state: {{ hour: new Date(Date.UTC(2026, {month}, 15, 12)).getHours() }} }})"
            ));
            request.locale.time_zone = zone.to_owned();
            run(&request).unwrap().state["hour"].clone()
        };
        for (zone, winter, summer) in [
            ("UTC", 12, 12),
            ("Europe/Berlin", 13, 14),
            ("America/New_York", 7, 8),
            ("Australia/Sydney", 23, 22),
        ] {
            assert_eq!(
                (hour(zone, 0), hour(zone, 6)),
                (winter.into(), summer.into())
            );
        }
    }

    /// The messages stay short, or the main program would refuse them.
    #[test]
    fn a_long_mistake_is_cut_but_says_where() {
        for error in ["new Error(all)", "all", "{ toString: () => all }"] {
            let message = failure(&format!(
                "export function run() {{\n  const all = 'no '.repeat(2e6); throw {error}; }}"
            ));
            assert!(message.chars().count() < 500, "{}", message.len());
            assert!(message.contains("no no no"), "{message}");
            assert_eq!(message.contains("main.js:2:"), error.starts_with("new"));
        }
    }

    #[test]
    fn a_script_gives_back_only_so_much() {
        let give = |key: &str, count: usize| {
            run_body(&format!(
                "return {{ {key}: {{ all: 'a'.repeat({count}) }} }};"
            ))
        };
        assert!(give("state", 60_000).is_ok() && give("items", 250_000).is_ok());
        assert!(give("view", 2_000_000).is_ok(), "it stays in the job");
        for (key, count, expected) in [
            ("state", 70_000, "`state` has more than 64 KB"),
            (
                "items",
                300_000,
                "`state` and `items` have more than 256 KB",
            ),
        ] {
            let Err(JobError::Failed(message)) = give(key, count) else {
                panic!("{key}")
            };
            assert_eq!(message, expected);
        }
    }

    #[test]
    fn chance_depends_on_the_request() {
        let numbers = "[Math.random(), Math.random(), Math.random()]";
        let first = value_of(numbers, PluginEvent::Draw);
        assert_eq!(value_of(numbers, PluginEvent::Draw), first);
        let first: Vec<_> = first
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_f64().unwrap())
            .collect();
        assert!(first.iter().all(|n| (0.0..1.0).contains(n)), "{first:?}");
        assert!(first[0] != first[1] && first[1] != first[2], "{first:?}");
    }

    #[test]
    fn a_state_is_read_back_or_refused() {
        let nested = |depth: usize| {
            run_body(&format!(
                "let o = {{}}; for (let i = 1; i < {depth}; i++) o = {{ o }}; return {{ state: o }};"
            ))
        };
        assert!(nested(125).is_ok());
        for depth in 126..=128 {
            let refused = nested(depth);
            let Err(JobError::Failed(message)) = &refused else {
                panic!("{depth}: {refused:?}");
            };
            assert!(message.contains("recursion"), "{message}");
        }
    }

    /// The program must not run for ever if the one that started it is killed.
    #[test]
    fn a_job_ends_without_its_parent() {
        let json = serde_json::to_vec(&scripted("for (;;) {}")).unwrap();
        let mut job = Command::new(env!("CARGO_BIN_EXE_inkberry"))
            .arg("job")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = job.stdin.take().unwrap();
        stdin.write_all(&(json.len() as u32).to_le_bytes()).unwrap();
        stdin.write_all(&json).unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) && job.try_wait().unwrap().is_none() {
            thread::sleep(Duration::from_millis(100));
        }
        let ended = job.try_wait().unwrap();
        let _ = job.kill(); // an error means that it has ended already
        let _ = job.wait();
        assert!(ended.is_some());
        assert!(
            start.elapsed() > TIME_LIMIT,
            "the parent's limit comes first"
        );
    }

    #[test]
    fn an_endless_script_is_stopped() {
        let start = Instant::now();
        assert_eq!(run_body("for (;;) {}"), Err(JobError::TimedOut));
        let time = start.elapsed();
        let expected = Duration::from_secs(5)..Duration::from_secs(8);
        assert!(expected.contains(&time), "{time:?}");
    }

    #[test]
    fn greedy_scripts_are_stopped() {
        for body in [
            "const a = []; for (;;) a.push(new Array(1000).fill(1));",
            "let o = null; for (;;) o = { o };",
            "'ab'.repeat(1e6).replace(/(?:a|b|ab)*c/g, '');",
        ] {
            assert_eq!(run_body(body), Err(JobError::TooMuchMemory), "{body}");
        }
    }

    #[test]
    fn a_failing_script_says_where() {
        for (source, expected) in [
            (
                "export function run() {\n  throw new Error('no rates today'); }",
                "no rates today, at run (main.js:2:",
            ),
            (
                "export function run() {\n  JSON.parse('{'); }",
                "at run (main.js:2:",
            ),
            ("export function run() {\n  return {", "main.js:2:"),
            (
                "export function run() { return run() + 1; }",
                "at run (main.js:1:",
            ),
            ("\nthrow new TypeError('no')", "no, at "),
            (
                "export function run() { throw 'no rates'; }",
                "main.js threw no rates",
            ),
            (
                "export function run() { throw 'no\\nrates\\u001b[31m'; }",
                "main.js threw no, rates[31m",
            ),
            (
                "export function run() { throw new Error('no\\nrates\\u001b[31m'); }",
                "no, rates[31m, at run (main.js:1:",
            ),
        ] {
            let message = failure(source);
            assert!(message.contains(expected), "{source}: {message}");
            assert!(!message.contains(char::is_control), "{message:?}");
        }
    }

    #[test]
    fn other_mistakes_are_explained() {
        for (source, expected) in [
            ("function run() {}", "export"),
            ("export const run = 5", "export"),
            ("export async function run() { return {}; }", "async"),
            ("export const run = () => 5", "object"),
            ("export const run = () => {}", "object"),
            ("export const run = () => []", "object"),
            ("export const run = () => ({ state: 5 })", "`state` must"),
            ("export const run = () => ({ items: 5 })", "`items` must"),
            ("import x from 'os'; export const run = () => ({})", "os"),
        ] {
            let message = failure(source);
            assert!(message.contains(expected), "{source}: {message}");
        }
    }
}

#[cfg(feature = "python")]
mod in_python {
    use inkberry_core::job::PluginEvent;
    use serde_json::Value;

    use super::*;

    /// Runs a script whose function `run` has these lines.
    fn run_lines(lines: &str) -> Result<JobReply, JobError> {
        let lines = lines.replace('\n', "\n    ");
        run(&python(&format!("def run(event, ctx):\n    {lines}")))
    }

    #[test]
    fn a_script_returns_view_state_and_items() {
        let mut request = python(
            "
from datetime import datetime

def run(event, ctx):
    print('nobody reads it')
    state = {'n': ctx['state']['n'] + 1, 'event': event, 'hour': datetime.now().hour}
    return {'view': {'sky': ctx['data']['sky']}, 'state': state, 'items': {'done': ctx['panel']['width']}}
",
        );
        request.event = PluginEvent::Action {
            id: "done".to_owned(),
            item: None,
        };
        request.data.insert("sky".to_owned(), json!("clear"));
        request.plugin.template = "{{ t(result.sky) }}".to_owned();
        let reply = run(&request).unwrap();
        assert_eq!(reply.problems, ["missing text: clear"]);
        let event = json!({ "type": "action", "id": "done", "item": null });
        let state = json!({ "n": 2, "event": event, "hour": 6 });
        assert_eq!(Value::Object(reply.state), state);
        assert_eq!(Value::Object(reply.items), json!({ "done": 200 }));

        let reply = run_lines("return {'view': {}}").unwrap();
        assert_eq!(Value::Object(reply.state), json!({ "n": 1 }));
    }

    #[test]
    fn a_failing_script_says_where() {
        for (lines, expected) in [
            (
                "raise ValueError('no\\nrates')",
                "ValueError: no, rates, main.py, line 2",
            ),
            ("a = 1\nreturn a.b", ", main.py, line 3"),
            ("return {", ", main.py, line 2"),
            // Only a script that is there for it can ask.
            ("fetch('https://example.com/')", "NameError"),
            ("return 5", "`run` must return an object"),
            ("return {'state': 5}", "`state` must be an object"),
        ] {
            let Err(JobError::Failed(message)) = run_lines(lines) else {
                panic!("{lines}");
            };
            assert!(message.contains(expected), "{lines}: {message}");
        }
        let missing = run(&python("def load(ctx): pass"));
        let expected = "main.py has no function called `run`".to_owned();
        assert_eq!(missing, Err(JobError::Failed(expected)));
    }

    #[test]
    fn a_script_that_goes_too_far_is_stopped() {
        let greedy = "all = []\nwhile True: all.append([1] * 1000)";
        assert_eq!(run_lines(greedy), Err(JobError::TooMuchMemory));
    }
}

#[cfg(not(all(feature = "scripts", feature = "python")))]
#[test]
fn a_build_without_scripts_says_so() {
    let refusal = JobError::Failed("this build cannot run scripts".to_owned());
    #[cfg(not(feature = "scripts"))]
    assert_eq!(run(&scripted("")), Err(refusal.clone()));
    #[cfg(not(feature = "python"))]
    assert_eq!(run(&python("")), Err(refusal));
}

#[test]
fn a_script_needs_a_program_that_runs_it() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("scripts-refused");
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    for (id, file) in [("card", "main.js"), ("snake", "main.py")] {
        create(&folder.join(id)).unwrap();
        let manifest = folder.join(id).join("plugin.toml");
        let text = fs::read_to_string(&manifest).unwrap();
        fs::write(&manifest, format!("script = \"{file}\"\n{text}")).unwrap();
        fs::write(folder.join(id).join(file), "").unwrap();
    }
    let (plugins, refused) = all(&folder, "en");
    let (has_scripts, has_python) = (cfg!(feature = "scripts"), cfg!(feature = "python"));
    assert_eq!(plugins.contains_key("card"), has_scripts);
    assert_eq!(plugins.contains_key("snake"), has_python);
    // Tasks is the one built-in plugin with a script.
    assert_eq!(plugins.contains_key("tasks"), has_scripts);
    let refused: Vec<_> = refused
        .iter()
        .map(|its| (&*its.id, its.title("en"), its.cause.kind))
        .collect();
    let expected = [
        ("card", "Card", has_scripts),
        ("snake", "Card", has_python),
        ("tasks", "Tasks", has_scripts),
    ];
    let expected = expected.iter().filter(|(.., runs)| !runs);
    let expected = expected.map(|(id, title, _)| (*id, (*title).into(), Kind::NeedsScripts));
    assert_eq!(refused, expected.collect::<Vec<_>>());
}
