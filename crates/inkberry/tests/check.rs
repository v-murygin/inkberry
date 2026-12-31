use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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
    replace(&manifest, "api = 0", "api = 0\nviews = [\"one\", \"two\"]");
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
    replace(&mine.join("plugin.toml"), "api = 0", "api = 1");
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
        "api = 0",
        &format!("about = \"{about}\"\nlooks = []\napi = 0"),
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
    let summary = "{% if settings.text %}{{ settings.text }}\n\n{{ now|date('long') }}{% endif %}";
    fs::write(mine.join("summary.txt"), summary).unwrap();
    let empty = r#"{ "now": "2026-12-30T09:15:00Z", "time_zone": "Europe/Berlin", "data": {},
        "settings": { "text": "" } }"#;
    fs::write(mine.join("samples/empty.json"), empty).unwrap();
    replace(&mine.join("template.html"), "{{ text }}", "Text");
    let sample = fs::read_to_string(mine.join("samples/example.json")).unwrap();
    let sample: Value = serde_json::from_str(&sample).unwrap();
    let text = sample["settings"]["text"].as_str().unwrap();
    let (_, found) = verdict(mine.to_str().unwrap());
    let date = found["home"][1]["lines"][1].as_str().unwrap();
    let home = json!([
        { "sample": "empty", "lang": "en", "lines": [] },
        { "sample": "example", "lang": "en", "lines": [text, date] },
    ]);
    assert_eq!(found["home"], home);
    let output = check(&[mine.to_str().unwrap()]);
    let lines = String::from_utf8(output.stdout).unwrap();
    let expected = format!("Home, empty, en: only the name\nHome, example, en: {text} / {date}\n");
    assert!(lines.starts_with(&expected), "{lines}");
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
