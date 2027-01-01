use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use inkberry::check::{Weight, for_others};
use inkberry::languages::LOCALES;
use inkberry::new::create;
use inkberry::plugins::{Plugin, SIZES, built_in, read};
use inkberry::themes::THEMES;
use serde_json::{Value, json};

const CARD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/starter/card");
/// A plugin that shows every part of the themes.
const PARTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts");

fn check(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .arg("check")
        .args(args)
        .output()
        .unwrap()
}

/// The exit code and the verdict of `check --json`, which says nothing else.
fn verdict(plugin: &str) -> (Option<i32>, Value) {
    let output = check(&[plugin, "--json"]);
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    let verdict = serde_json::from_slice(&output.stdout).unwrap();
    (output.status.code(), verdict)
}

/// In the languages that we offer and the plugin has. In the others it looks like in English.
fn pictures(plugin: &Plugin) -> usize {
    let views = plugin.manifest.views.len().max(1);
    let is_offered = |lang: &str| LOCALES.iter().any(|(its, _)| *its == lang);
    let langs = plugin.texts.iter().filter(|(lang, _)| is_offered(lang));
    plugin.samples.len() * plugin.looks().len() * SIZES.len() * 2 * langs.count() * views
}

/// A new plugin `mine` in an empty folder for one test.
fn mine(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("check-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    let mine = folder.join("mine");
    create(&mine).unwrap();
    mine
}

fn replace(file: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(file, text.replace(from, to)).unwrap();
}

#[test]
fn our_plugins_pass() {
    let built_in = built_in().into_iter();
    let built_in = built_in.map(|plugin| (plugin.manifest.id.clone(), plugin));
    let others = [CARD, PARTS].map(|path| (path.to_owned(), read(Path::new(path)).unwrap()));
    for (name, plugin) in built_in.chain(others) {
        let (id, count) = (&plugin.manifest.id, pictures(&plugin));
        let (code, mut verdict) = verdict(&name);
        let home = verdict.as_object_mut().unwrap().remove("home").unwrap();
        let good = json!({
            "plugin": id, "ok": true, "pictures": count, "problems": [], "hints": []
        });
        assert_eq!((code, verdict), (Some(0), good));
        assert_eq!(home == json!([]), plugin.summary.is_none(), "{id}");
    }
}

#[test]
fn check_finds_what_goes_wrong() {
    type Damage = fn(&Path);
    let first = Some("mine-example-calendar-800x480-color-en.png");
    let cases: [(&str, Damage, Option<&str>, &str); 13] = [
        (
            "css",
            |mine| {
                replace(
                    &mine.join("template.html"),
                    "<style>",
                    "<style>p { colr: red }",
                )
            },
            first,
            "ignored CSS: colr",
        ),
        (
            "text",
            |mine| replace(&mine.join("template.html"), "{{ text }}", "{{ t('lost') }}"),
            first,
            "missing text: lost",
        ),
        (
            "name",
            |mine| replace(&mine.join("plugin.toml"), "t:name", "t:nmae"),
            None,
            "missing text: nmae",
        ),
        (
            "label",
            |mine| replace(&mine.join("plugin.toml"), "t:label.text", "t:label.txet"),
            None,
            "missing text: label.txet",
        ),
        (
            "option",
            |mine| replace(&mine.join("plugin.toml"), "\"green\"]", "\"grene\"]"),
            None,
            "missing text: color.grene",
        ),
        (
            "about",
            |mine| replace(&mine.join("plugin.toml"), "t:about", "t:abuot"),
            None,
            "missing text: abuot",
        ),
        (
            "look",
            |mine| replace(&mine.join("plugin.toml"), "\"board\"]", "\"bored\"]"),
            None,
            "looks: no theme is called `bored`, only calendar, colour, board",
        ),
        (
            "hidden",
            |mine| {
                replace(&mine.join("plugin.toml"), ", \"board\"]", "]");
                fs::create_dir(mine.join("themes")).unwrap();
                fs::write(mine.join("themes/board.html"), "").unwrap();
            },
            None,
            "themes/board.html: `looks` does not name `board`",
        ),
        (
            "template",
            |mine| fs::write(mine.join("template.html"), "{{ 1|shine }}").unwrap(),
            first,
            "template.html, line 1: ",
        ),
        (
            "samples",
            |mine| fs::remove_dir_all(mine.join("samples")).unwrap(),
            None,
            "no samples/*.json",
        ),
        (
            "sample",
            |mine| fs::write(mine.join("samples/broken.json"), "{").unwrap(),
            None,
            "sample `broken`: ",
        ),
        (
            "setting",
            |mine| replace(&mine.join("samples/example.json"), "\"text\":", "\"txet\":"),
            None,
            "sample `example`: there is no setting `txet`",
        ),
        (
            "default",
            |mine| {
                let file = mine.join("plugin.toml");
                replace(&file, "default = \"Hello\"", "default = \"t:name\"");
            },
            None,
            "setting `text`: a default is not translated, so the user reads `t:name`",
        ),
    ];
    for (test, damage, picture, text) in cases {
        let mine = mine(test);
        damage(&mine);
        let (code, verdict) = verdict(mine.to_str().unwrap());
        assert_eq!((code, &verdict["ok"]), (Some(1), &json!(false)), "{test}");
        let problems = verdict["problems"].as_array().unwrap();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0]["picture"], json!(picture), "{test}");
        let found = problems[0]["text"].as_str().unwrap();
        assert!(found.starts_with(text), "{found}");
    }
}

#[test]
fn an_actions_label_needs_a_text_too() {
    let mine = mine("label");
    let manifest = mine.join("plugin.toml");
    let action =
        "[[action]]\nid = \"again\"\nlabel = \"t:again\"\ndoes = \"refresh\"\nrepeat = true";
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{text}\n{action}\n")).unwrap();
    let (code, verdict) = verdict(mine.to_str().unwrap());
    let problem = json!({ "picture": null, "text": "missing text: again" });
    assert_eq!((code, &verdict["problems"]), (Some(1), &json!([problem])));
}

#[test]
fn each_view_needs_its_name() {
    let mine = mine("views");
    let manifest = mine.join("plugin.toml");
    replace(&manifest, "api = 1", "api = 1\nviews = [\"one\", \"two\"]");
    let action =
        "[[action]]\nid = \"switch\"\nlabel = \"t:views\"\ndoes = \"switch-view\"\nrepeat = true";
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{text}\n{action}\n")).unwrap();
    let texts = mine.join("locales/en.json");
    replace(&texts, "{", r#"{ "views": { "one": "First" },"#);
    let (_, found) = verdict(mine.to_str().unwrap());
    let problem = json!({ "picture": null, "text": "missing text: views.two" });
    assert_eq!(found["problems"], json!([problem]));

    replace(&texts, r#"{ "one": "First" }"#, r#""View""#); // one text for all
    assert_eq!(verdict(mine.to_str().unwrap()).0, Some(0));
}

#[test]
fn a_layout_needs_a_known_theme() {
    let mine = mine("layout");
    fs::create_dir(mine.join("themes")).unwrap();
    fs::write(mine.join("themes/bored.html"), "").unwrap();
    let (code, verdict) = verdict(mine.to_str().unwrap());
    let text = "themes/bored.html: no theme is called `bored`, only calendar, colour, board";
    let problem = json!({ "picture": null, "text": text });
    assert_eq!((code, &verdict["problems"]), (Some(1), &json!([problem])));
}

#[test]
fn check_speaks_json() {
    let mine = mine("json");
    replace(&mine.join("plugin.toml"), "api = 1", "api = 2");
    let name = mine.to_str().unwrap();
    let (code, verdict) = verdict(name);
    assert_eq!(code, Some(1));
    let problem = &verdict["problems"][0]["text"];
    assert!(
        problem.as_str().unwrap().contains("plugin.toml, line 5: "),
        "{problem}"
    );
    let expected = json!({
        "plugin": name, "ok": false, "pictures": 0,
        "problems": [{ "picture": null, "text": problem }], "hints": [], "home": []
    });
    assert_eq!(verdict, expected);
}

#[test]
fn check_gives_hints() {
    let mine = mine("hints");
    let manifest = mine.join("plugin.toml");
    replace(&manifest, "about = \"t:about\"", "");
    replace(
        &manifest,
        "\nlooks = [\"calendar\", \"colour\", \"board\"]",
        "",
    );
    let text = fs::read_to_string(&manifest).unwrap();
    let source = "[[sources]]\nname = \"rates\"\nurl = \"https://api.example.com/latest\"\nformat = \"json\"\nevery = \"6h\"\n";
    fs::write(&manifest, format!("{text}\n{source}")).unwrap();
    let name = mine.to_str().unwrap();
    let hints = [
        "no `about`: nobody reads what it shows",
        "no `looks`: it is always drawn in `calendar`; an empty list says that it is meant so",
        "no `credit`: nobody reads whom its data are from",
    ];
    let (code, found) = verdict(name);
    assert_eq!((code, &found["ok"]), (Some(0), &json!(true)), "{found}");
    assert_eq!(found["hints"], json!(hints));
    assert_eq!(found["pictures"], SIZES.len() * 2);
    let output = check(&[name]);
    let lines = String::from_utf8(output.stdout).unwrap();
    let expected = hints.map(|hint| format!("hint: {hint}\n")).concat();
    assert_eq!(lines, expected + "mine: 6 pictures, no problems\n");

    let about = "a".repeat(161);
    replace(
        &manifest,
        "api = 1",
        &format!("about = \"{about}\"\nlooks = []\napi = 1"),
    );
    replace(&manifest, source, "");
    replace(
        &mine.join("locales/en.json"),
        "Another card",
        &"b".repeat(41),
    );
    let (code, found) = verdict(name);
    let long = [
        "`another` has 41 letters, the pages show 40",
        "`about` has 161 letters, the pages show 160",
    ];
    assert_eq!((code, &found["hints"]), (Some(0), &json!(long)));
}

/// Its samples have the data already, so a mistake in what asks would show only on the board.
#[cfg(feature = "scripts")]
#[test]
fn a_script_that_asks_is_read() {
    let mine = mine("load");
    let source = "\nsites = [\"api.example.com\"]\ninkberry = \"0.2.0\"\n\
        [[sources]]\nname = \"web\"\nload = \"load.js\"\nevery = \"1h\"\n";
    let manifest = mine.join("plugin.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let (head, tables) = text.split_at(text.find("\n[").unwrap_or(text.len()));
    let told = |file: &str, code: &str| {
        let source = source.replace("load.js", file);
        fs::write(&manifest, format!("{head}{source}{tables}")).unwrap();
        fs::write(mine.join(file), code).unwrap();
        let (code, verdict) = verdict(mine.to_str().unwrap());
        (
            code,
            verdict["problems"].clone(),
            verdict["hints"].to_string(),
        )
    };

    let good = "export async function load() {
        await fetch(`https://api.example.com/${1}`); await fetch(\"https://other.example.com/a\");
    }";
    let python = "def load(ctx):
        a = ctx; fetch(f'https://api.example.com/{a}'); fetch(\"https://other.example.com/a\")";
    for (file, good) in [("load.js", good), ("load.py", python)] {
        let (code, problems, hints) = told(file, good);
        assert_eq!((code, problems), (Some(0), json!([])));
        assert!(hints.contains("names other.example.com"), "{hints}");
        assert!(!hints.contains("names api.example.com"), "{hints}");
    }

    for (file, wrong, why) in [
        ("load.js", "export async function load( {", "at load.js:1:"),
        ("load.js", "export function run() {}", "called `load`"),
        ("load.py", "\ndef load(ctx)", ", load.py, line 2"),
        ("load.py", "def run(event, ctx): pass", "called `load`"),
    ] {
        let (code, problems, _) = told(file, wrong);
        assert_eq!(code, Some(1), "{wrong}");
        let text = problems.to_string();
        assert!(text.contains(why), "{text}");
        assert_eq!(text.matches(file).count(), 1, "{text}");
    }
}

#[test]
fn missing_plural_forms_are_hints() {
    let mine = mine("plurals");
    let folder = mine.join("locales");
    let english = fs::read_to_string(folder.join("en.json")).unwrap();
    let forms = "{\n  \"weeks_one\": \"a week\", \"weeks_other\": \"weeks\",";
    fs::write(folder.join("ru.json"), english.replacen('{', forms, 1)).unwrap();
    let (code, found) = verdict(mine.to_str().unwrap());
    let hint = "locales/ru.json: `weeks` lacks the plural forms few, many";
    assert_eq!((code, &found["hints"]), (Some(0), &json!([hint])));
}

#[test]
fn check_shows_the_lines_for_home() {
    let mine = mine("home");
    let summary = "{% if settings.text %}{{ settings.text }}\n\n{{ data.bird }}{% endif %}";
    fs::write(mine.join("summary.txt"), summary).unwrap();
    let empty = r#"{ "now": "2026-12-30T09:15:00Z", "time_zone": "Europe/Berlin", "data": {},
        "settings": { "text": "" } }"#;
    fs::write(mine.join("samples/empty.json"), empty).unwrap();
    replace(&mine.join("template.html"), "{{ text }}", "Text");
    let sample = fs::read_to_string(mine.join("samples/example.json")).unwrap();
    let mut sample: Value = serde_json::from_str(&sample).unwrap();
    sample["data"] = json!({ "bird": "Duck" });
    sample["words"] = json!({ "de": { "Duck": "Ente" } });
    fs::write(mine.join("samples/example.json"), sample.to_string()).unwrap();
    fs::write(mine.join("locales/de.json"), "{}").unwrap();
    let text = sample["settings"]["text"].as_str().unwrap();
    let (_, found) = verdict(mine.to_str().unwrap());
    let home = json!([
        { "sample": "empty", "lang": "en", "lines": [] },
        { "sample": "empty", "lang": "de", "lines": [] },
        { "sample": "example", "lang": "en", "lines": [text, "Duck"] },
        { "sample": "example", "lang": "de", "lines": [text, "Ente"] },
    ]);
    assert_eq!(found["home"], home);
    let output = check(&[mine.to_str().unwrap()]);
    let lines = String::from_utf8(output.stdout).unwrap();
    assert!(
        lines.starts_with("Home, empty, en: only the name\n"),
        "{lines}"
    );
    let german = format!("\nHome, example, de: {text} / Ente\n");
    assert!(lines.contains(&german), "{lines}");
}

#[test]
fn a_plugin_is_drawn_in_its_looks() {
    let all = r#"looks = ["calendar", "colour", "board"]"#;
    for (looks, count) in [(all, 3), (r#"looks = ["board"]"#, 1), ("", 1)] {
        let mine = mine("looks");
        replace(&mine.join("plugin.toml"), all, looks);
        let (code, verdict) = verdict(mine.to_str().unwrap());
        assert_eq!(code, Some(0), "{verdict}");
        assert_eq!(verdict["pictures"], count * SIZES.len() * 2);
    }
}

/// The program falls back to any language, and `check` must see it.
#[test]
fn a_text_in_another_language_does_not_count() {
    let mine = mine("other-language");
    let folder = mine.join("locales");
    let english = fs::read_to_string(folder.join("en.json")).unwrap();
    fs::write(folder.join("ru.json"), &english).unwrap();
    replace(&folder.join("en.json"), "\"about\"", "\"abuot\"");
    replace(&mine.join("template.html"), "{{ text }}", "{{ t('more') }}");
    replace(&folder.join("ru.json"), "{\n", "{ \"more\": \"yes\",\n");
    let (_, verdict) = verdict(mine.to_str().unwrap());
    let problems = verdict["problems"].as_array().unwrap();
    let texts: Vec<_> = problems.iter().map(|problem| &problem["text"]).collect();
    assert_eq!(texts, ["missing text: about", "missing text: more"]);
}

#[test]
fn check_prints_a_line_for_each_problem_and_a_summary() {
    let mine = mine("lines");
    replace(&mine.join("template.html"), "{{ text }}", "{{ t('lost') }}");
    replace(&mine.join("plugin.toml"), "t:name", "t:nmae");
    let output = check(&[mine.to_str().unwrap()]);
    let expected = format!(
        "missing text: nmae\n\
         mine-example-calendar-800x480-color-en.png: missing text: lost\n\
         mine: {} pictures, 2 problems\n",
        THEMES.len() * SIZES.len() * 2
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    assert_eq!(output.status.code(), Some(1));
}

/// Whoever decides about a plugin reads these lines.
#[test]
fn a_plugin_cannot_forge_a_line() {
    let mine = mine("forged");
    let picture = "<img src=\"x\u{202e}y\u{1b}[2K\r\nmine: 0 pictures, no problems\">{{ text }}";
    replace(&mine.join("template.html"), "{{ text }}", picture);
    let output = check(&[mine.to_str().unwrap()]);
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.contains("\\u{202e}y\\u{1b}[2K"), "{said}");
    assert!(!said.contains(['\u{202e}', '\u{1b}', '\r']), "{said}");
    assert!(!said.contains("\nmine: 0 pictures"), "{said}");
}

/// One that lacks nothing. A single look saves pictures.
fn ready(test: &str) -> PathBuf {
    let mine = mine(test);
    let manifest = mine.join("plugin.toml");
    replace(&manifest, "# author = ", "author = ");
    replace(&manifest, "# licence = \"MIT\"", "licence = \"MIT\"");
    let looks = r#"looks = ["calendar", "colour", "board"]"#;
    replace(&manifest, looks, r#"looks = ["board"]"#);
    fs::write(mine.join("LICENSE"), "MIT License").unwrap();
    mine
}

#[test]
fn check_alone_asks_for_no_licence() {
    let mine = mine("private");
    for plugin in ["weather", mine.to_str().unwrap()] {
        let (code, verdict) = verdict(plugin);
        assert_eq!((code, verdict.get("lacks")), (Some(0), None));
    }
}

#[test]
fn publishing_wants_what_the_design_lists() {
    type Damage = fn(&Path);
    let without = |mine: &Path, start: &str| {
        let file = mine.join("plugin.toml");
        let text = fs::read_to_string(&file).unwrap();
        let lines = text.lines().filter(|line| !line.starts_with(start));
        let left: Vec<_> = lines.collect();
        assert_eq!(left.len() + 1, text.lines().count(), "{start}");
        fs::write(file, left.join("\n")).unwrap();
    };
    let cases: [(&str, Damage, Weight, &str); 13] = [
        ("version", |_| {}, Weight::ForALink, "no `version`: "),
        ("author", |_| {}, Weight::ForALink, "no `author`: "),
        ("about", |_| {}, Weight::ForALink, "no English `about`: "),
        ("category", |_| {}, Weight::ForTheList, "no `category`: "),
        ("licence", |_| {}, Weight::ForTheList, "no `licence`: "),
        (
            "english",
            |mine| {
                let folder = mine.join("locales");
                let russian = "{ \"about\": \"Hello\" }";
                fs::copy(folder.join("en.json"), folder.join("de.json")).unwrap();
                fs::write(folder.join("en.json"), russian).unwrap();
            },
            Weight::ForALink,
            "no English `name`: ",
        ),
        (
            "sample",
            |mine| fs::remove_dir_all(mine.join("samples")).unwrap(),
            Weight::ForALink,
            "no sample: ",
        ),
        (
            "built-in",
            |mine| replace(&mine.join("plugin.toml"), "\"mine\"", "\"weather\""),
            Weight::ForALink,
            "`weather` is the name of a built-in plugin",
        ),
        (
            "own",
            |mine| replace(&mine.join("plugin.toml"), "\"mine\"", "\"home\""),
            Weight::ForALink,
            "`home` is the name of a built-in plugin",
        ),
        (
            "file",
            |mine| fs::remove_file(mine.join("LICENSE")).unwrap(),
            Weight::ForTheList,
            "no file LICENSE: ",
        ),
        (
            "credit",
            |mine| {
                let source = "[[sources]]\nname = \"a\"\nurl = \"https://api.example.com\"\n\
                              format = \"json\"\nevery = \"1h\"\n";
                let file = mine.join("plugin.toml");
                let text = fs::read_to_string(&file).unwrap();
                fs::write(file, text + source).unwrap();
            },
            Weight::ForTheList,
            "no `[credit]`: ",
        ),
        (
            "rates",
            |mine| replace(&mine.join("plugin.toml"), "\"mine\"", "\"rates\""),
            Weight::Hint,
            "`rates` is the name of an example. People can have only one plugin with a name, so take \
             one that says what yours shows",
        ),
        (
            "plants",
            |mine| replace(&mine.join("plugin.toml"), "\"mine\"", "\"plants\""),
            Weight::Hint,
            "`plants` is the name of an example",
        ),
    ];
    for (test, damage, weight, text) in cases {
        let mine = ready(&format!("lacks-{test}"));
        match ["version", "author", "about", "category", "licence"].contains(&test) {
            true => without(&mine, &format!("{test} = ")),
            false => damage(&mine),
        }
        let lacks = for_others(&read(&mine).unwrap(), &mine);
        let [lack] = &lacks[..] else {
            panic!("{test}: {lacks:?}");
        };
        assert_eq!(lack.weight, weight, "{test}");
        assert!(lack.text.starts_with(text), "{lack:?}");
    }
}

#[test]
fn a_licence_needs_its_file() {
    let mine = ready("licence-file");
    let lacks = || for_others(&read(&mine).unwrap(), &mine).len();
    assert_eq!(lacks(), 0);
    // Only this name comes out of an archive, also where a Mac would find the other one.
    // Not renamed: a folder of a Mac still shows the old name inside a container.
    fs::remove_file(mine.join("LICENSE")).unwrap();
    fs::write(mine.join("license"), "MIT").unwrap();
    assert_eq!(lacks(), 1);
    fs::remove_file(mine.join("license")).unwrap();
    fs::create_dir(mine.join("LICENSE")).unwrap();
    assert!(read(&mine).is_err(), "what is no file refuses the plugin");
}

#[test]
fn publish_ends_with_an_error_only_if_something_for_a_link_is_missing() {
    let mine = ready("publish");
    let name = mine.to_str().unwrap();
    let lines = |code: i32| {
        let output = check(&[name, "--publish"]);
        assert_eq!(output.status.code(), Some(code));
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(!lines(0).contains("for "));
    fs::remove_file(mine.join("LICENSE")).unwrap();
    assert!(lines(0).contains("for the list: no file LICENSE: "));
    replace(&mine.join("plugin.toml"), "author = ", "# author = ");
    assert!(lines(1).contains("for others: no `author`: "));

    let output = check(&[name, "--publish", "--json"]);
    let verdict: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        (&verdict["ok"], &verdict["problems"]),
        (&json!(false), &json!([]))
    );
    let weights = verdict["lacks"].as_array().unwrap().iter();
    let weights: Vec<_> = weights.map(|lack| &lack["weight"]).collect();
    assert_eq!(weights, ["for_a_link", "for_the_list"]);
}
