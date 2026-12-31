//! `inkberry dev` as its user sees it: files that change, and the page over HTTP.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use inkberry::job::confine::CONFINES;
use inkberry::new::create;
use serde_json::{Value, json};
use takumi::prelude::{Bitmap, ImageSource};

const YELLOW: [u8; 3] = [255, 255, 0];
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const GREEN: [u8; 3] = [0, 255, 0];
const BLACK: [u8; 3] = [0, 0, 0];
/// How long a change may take.
const SOON: Duration = Duration::from_secs(2);
const START: Duration = Duration::from_secs(20);

/// An empty folder for one test.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("dev-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// A copy of `card`; its sample is blue.
fn plugin(folder: &Path, name: &str) -> PathBuf {
    let plugin = folder.join(name);
    create(&plugin).unwrap();
    plugin
}

/// Writes a list; each screen has an id, a plugin and a colour.
fn write_list(folder: &Path, screens: &[(&str, &str, &str)]) -> PathBuf {
    let mut text = String::new();
    for (id, plugin, color) in screens {
        text += &format!(
            "[[screens]]\nid = \"{id}\"\nplugin = \"{plugin}\"\nsettings = {{ color = \"{color}\" }}\n"
        );
    }
    let list = folder.join("list.toml");
    fs::write(&list, text).unwrap();
    list
}

fn replace(file: PathBuf, from: &str, to: &str) {
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(&file, text.replace(from, to)).unwrap();
}

fn append(file: &Path, text: &str) {
    let old = fs::read_to_string(file).unwrap();
    fs::write(file, old + text).unwrap();
}

fn inkberry(args: &[&str]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_inkberry"));
    program.args(args).output().unwrap()
}

/// The running command, which ends with the test.
struct Dev {
    child: Child,
    port: u16,
}

impl Drop for Dev {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Dev {
    fn start(what: &Path) -> Dev {
        let mut child = Command::new(env!("CARGO_BIN_EXE_inkberry"))
            .arg("dev")
            .arg(what)
            .args(["--port", "0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        stdout.read_line(&mut line).unwrap();
        let port = line.trim().strip_prefix("Open http://localhost:");
        let port = port.and_then(|port| port.parse().ok());
        let port = port.unwrap_or_else(|| panic!("no address: {line}"));
        Dev { child, port }
    }

    /// The status code and the body.
    fn ask(&self, request: &str, body: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let host = format!("localhost:{}", self.port);
        write!(
            stream,
            "{request} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
            Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer.windows(4).position(|four| four == b"\r\n\r\n");
        let body = answer.split_off(end.unwrap() + 4);
        let head = String::from_utf8(answer).unwrap();
        (head.split(' ').nth(1).unwrap().to_owned(), body)
    }

    fn status(&self) -> Value {
        serde_json::from_slice(&self.ask("GET /status", "").1).unwrap()
    }

    fn picture(&self) -> Bitmap {
        let (_, png) = self.ask("GET /picture", "");
        let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&png) else {
            panic!("no picture")
        };
        let rgba = picture.data().to_vec();
        Bitmap::from_raw(picture.width(), picture.height(), rgba).unwrap()
    }

    /// The colour at the left end of the header, where a card has only its field in every theme.
    fn field(&self) -> [u8; 3] {
        let picture = self.picture();
        let place = 10 * picture.width() + 5;
        let (pixels, _) = picture.as_raw().as_chunks::<4>();
        let [r, g, b, _] = pixels[place as usize];
        [r, g, b]
    }

    fn send(&self, input: Value) {
        let (code, reason) = self.ask("POST /input", &input.to_string());
        assert_eq!(code, "204", "{}", String::from_utf8_lossy(&reason));
    }

    fn switch(&self, changes: Value) {
        let mut switches = self.status()["switches"].take();
        let changes = changes.as_object().unwrap().clone();
        switches.as_object_mut().unwrap().extend(changes);
        self.send(json!({ "switches": switches }));
    }

    fn until(&self, limit: Duration, is_so: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let status = self.status();
            if is_so(&status) {
                return status;
            }
            assert!(start.elapsed() < limit, "still {status:#}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits for the picture after `version`, which must have a field of this colour.
    fn expect(&self, limit: Duration, version: &mut u64, color: [u8; 3]) {
        let status = self.until(limit, |status| version_of(status) > *version);
        *version = version_of(&status);
        assert_eq!(self.field(), color, "{status:#}");
    }
}

fn version_of(status: &Value) -> u64 {
    status["version"].as_u64().unwrap()
}

/// Whether this notice is on the panel.
fn shows(status: &Value, notice: &str) -> bool {
    status["data"]["notice"] == notice && version_of(status) > 0 && status["drawing"].is_null()
}

fn error_of(status: &Value) -> &str {
    status["error"].as_str().unwrap_or_default()
}

#[test]
fn a_saved_file_is_redrawn() {
    let folder = folder("saved");
    let mine = plugin(&folder, "mine");
    let mut version = 0;
    let dev = Dev::start(&mine);
    dev.expect(START, &mut version, BLUE);
    replace(mine.join("template.html"), "#00f", "#0f0");
    dev.expect(SOON, &mut version, GREEN);
    replace(mine.join("samples/example.json"), "blue", "red");
    dev.expect(SOON, &mut version, RED);
    drop(dev);

    let list = write_list(&folder, &[("a", "mine", "yellow")]);
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, YELLOW);
    write_list(&folder, &[("a", "mine", "red")]);
    dev.expect(SOON, &mut version, RED);
    let other = plugin(&folder, "other");
    write_list(&folder, &[("b", "other", "blue"), ("a", "mine", "red")]);
    dev.expect(SOON, &mut version, BLUE);
    replace(other.join("template.html"), "#00f", "#ff0");
    dev.expect(SOON, &mut version, YELLOW);
}

#[test]
fn a_file_saved_while_the_panel_draws_waits_for_it() {
    let folder = folder("slow");
    plugin(&folder, "mine");
    let list = write_list(&folder, &[("a", "mine", "yellow"), ("b", "mine", "green")]);
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, YELLOW);
    dev.switch(json!({ "slow": true, "sample": "example" }));
    dev.send(json!({ "command": { "show": "b" } }));
    dev.until(SOON, |status| status["drawing"] == 10); // seconds

    let other = plugin(&folder, "other");
    write_list(&folder, &[("a", "other", "red"), ("b", "other", "red")]);
    thread::sleep(SOON);
    replace(other.join("template.html"), "settings.color", "state.color");
    thread::sleep(SOON);
    let sample = other.join("samples/example.json");
    replace(
        sample,
        r#""data": {}"#,
        r#""data": {}, "state": { "color": "blue" }"#,
    );
    let screens = json!([["a", "Card 1"], ["b", "Card 2"]]);
    dev.until(SOON, |status| status["screens"] == screens);
    assert_eq!(dev.status()["drawing"], 10);
    dev.expect(Duration::from_secs(10), &mut version, GREEN);
    dev.expect(Duration::from_secs(22), &mut version, BLUE);
}

#[test]
fn a_broken_save_keeps_the_picture() {
    let mine = plugin(&folder("broken"), "mine");
    let mut version = 0;
    let dev = Dev::start(&mine);
    dev.expect(START, &mut version, BLUE);
    let is_logged = |status: &Value| {
        let log = status["log"].as_array().unwrap();
        log.iter()
            .any(|line| line.as_str().unwrap().contains(error_of(status)))
    };

    let manifest = mine.join("plugin.toml");
    let good = fs::read_to_string(&manifest).unwrap();
    append(&manifest, "\nscirpt = 1\n");
    let status = dev.until(SOON, |status| status["error"] != json!(null));
    let line = good.lines().count() + 2;
    let expected = format!("plugin.toml, line {line}: ");
    assert!(error_of(&status).contains(&expected), "{status:#}");
    assert!(is_logged(&status));
    assert_eq!((version_of(&status), dev.field()), (version, BLUE));
    // The old plugin still works, but the mistake is still there.
    dev.switch(json!({ "width": 480, "height": 800 }));
    dev.expect(SOON, &mut version, BLUE);
    assert!(error_of(&dev.status()).contains(&expected));
    fs::write(&manifest, good).unwrap();
    dev.until(SOON, |status| status["error"] == json!(null));

    let template = mine.join("template.html");
    let good = fs::read_to_string(&template).unwrap();
    fs::write(&template, format!("\n{{{{ 1|shine }}}}{good}")).unwrap();
    let status = dev.until(SOON, |status| status["error"] != json!(null));
    assert!(
        error_of(&status).contains("template.html, line 2: "),
        "{status:#}"
    );
    assert!(is_logged(&status));
    assert_eq!((version_of(&status), dev.field()), (version, BLUE));
    fs::write(&template, good.replace("#00f", "#0f0")).unwrap();
    dev.expect(SOON, &mut version, GREEN);
    assert_eq!(dev.status()["error"], json!(null));
}

/// Where nothing shuts scripts in, whoever tries one by somebody else must know it.
#[test]
fn a_script_that_nothing_shuts_in_is_told() {
    let folder = folder("open");
    let folder_of = |name: &str| plugin(&folder, name);
    let (plain, scripted) = (folder_of("plain"), folder_of("scripted"));
    let manifest = scripted.join("plugin.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(manifest, format!("script = \"main.js\"\n{text}")).unwrap();
    fs::write(
        scripted.join("main.js"),
        "export const run = () => ({ view: 1 });",
    )
    .unwrap();
    for (what, is_told) in [
        (Path::new("tasks"), false),
        (&plain, false),
        (&scripted, !CONFINES),
    ] {
        let mut dev = Dev::start(what);
        dev.status(); // by then it would have been told
        dev.child.kill().unwrap();
        let mut errors = String::new();
        let mut stderr = dev.child.stderr.take().unwrap();
        stderr.read_to_string(&mut errors).unwrap();
        let told = errors.matches("does not shut plugins in").count();
        assert_eq!(told, usize::from(is_told), "{what:?}: {errors}");
    }
}

#[test]
fn a_new_plugin_can_begin_with_a_mistake() {
    let folder = folder("mistake");
    plugin(&folder, "mine");
    let list = write_list(&folder, &[("a", "mine", "yellow")]);
    let dev = Dev::start(&list);
    dev.expect(START, &mut 0, YELLOW);

    let other = plugin(&folder, "other");
    replace(other.join("plugin.toml"), "api = 1", "api = 5");
    write_list(&folder, &[("b", "other", "blue"), ("a", "mine", "yellow")]);
    dev.until(SOON, |status| error_of(status).contains("other"));
    replace(other.join("plugin.toml"), "api = 5", "api = 1");
    let status = dev.until(SOON, |status| status["screen"] == "b");
    assert_eq!(status["error"], json!(null));
    dev.until(SOON, |_| dev.field() == BLUE);
}

#[test]
fn missing_data_are_named() {
    let mine = plugin(&folder("data"), "mine");
    let source = "\n[[sources]]\nname = \"rates\"\nurl = \"http://127.0.0.1:9/\"\n\
        format = \"json\"\nevery = \"6h\"\n";
    append(&mine.join("plugin.toml"), source);
    let dev = Dev::start(&mine);
    let start = "mine: source `rates`: ";
    let sample = format!("{start}not in the chosen sample");
    dev.until(START, |status| error_of(status) == sample);
    let mut version = version_of(&dev.until(START, |status| shows(status, "no_data")));

    // A saved file does not hide the reason.
    append(&mine.join("template.html"), "{% if %}");
    thread::sleep(SOON);
    let status = dev.status();
    assert_eq!(
        (error_of(&status), version_of(&status)),
        (&*sample, version)
    );
    let template = mine.join("template.html");
    replace(template, "{% if %}", "");

    dev.switch(json!({ "sample": null }));
    dev.until(SOON, |status| {
        error_of(status).starts_with(&format!("{start}127.0.0.1"))
    });

    dev.switch(json!({ "sample": "example" }));
    dev.until(SOON, |status| error_of(status) == sample);
    let data = r#""data": { "rates": 5 }"#;
    replace(mine.join("samples/example.json"), r#""data": {}"#, data);
    dev.expect(SOON, &mut version, BLUE);
    assert_eq!(dev.status()["error"], json!(null));
}

#[test]
fn every_mistake_stays_until_it_is_repaired() {
    let folder = folder("mistakes");
    let (mine, other) = (plugin(&folder, "mine"), plugin(&folder, "other"));
    append(&other.join("template.html"), "{% if %}");
    let list = write_list(&folder, &[("a", "mine", "yellow"), ("b", "other", "red")]);
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, YELLOW);

    let manifest = mine.join("plugin.toml");
    append(&manifest, "\nscirpt = 1\n");
    dev.until(SOON, |status| error_of(status).contains("scirpt"));
    dev.send(json!({ "command": { "show": "b" } }));
    let status = dev.until(SOON, |status| error_of(status).contains("template.html"));
    assert!(error_of(&status).contains("scirpt"), "{status:#}");

    replace(manifest, "\nscirpt = 1\n", "");
    replace(other.join("template.html"), "{% if %}", "");
    dev.until(SOON, |status| status["error"] == json!(null));
}

#[test]
fn settings_that_do_not_fit_are_named() {
    let folder = folder("settings");
    plugin(&folder, "mine");
    let list = write_list(&folder, &[("a", "mine", "yellow")]);
    replace(list.clone(), "color =", "colour =");
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, RED); // the default
    let expected = "list.toml, screen `a`: there is no setting `colour`";
    let status = dev.status();
    assert!(error_of(&status).ends_with(expected), "{status:#}");

    replace(list.clone(), "colour = \"yellow\"", "color = 5");
    let expected =
        "list.toml, screen `a`: the setting `color` is not one of `red`, `blue`, `yellow`, `green`";
    dev.until(SOON, |status| error_of(status).ends_with(expected));
    replace(list, "color = 5", "color = \"green\"");
    dev.until(SOON, |status| status["error"] == json!(null));
    dev.until(SOON, |_| dev.field() == GREEN);
}

#[test]
fn an_empty_page_ends_the_error() {
    let mine = plugin(&folder("ends"), "mine");
    let fails = "{%- if text %}{{ 1 // 0 }}{% endif -%}";
    append(&mine.join("template.html"), fails);
    let void = mine.join("samples/void.json");
    fs::copy(mine.join("samples/example.json"), &void).unwrap();
    replace(void, "Hello", " ");
    let dev = Dev::start(&mine);
    dev.until(START, |status| error_of(status).contains("template.html"));
    dev.switch(json!({ "sample": "void" }));
    dev.until(SOON, |status| status["error"] == json!(null));
}

#[test]
fn a_missing_file_does_not_bring_back_a_built_in_plugin() {
    let folder = folder("missing");
    let mine = folder.join("weather");
    fs::rename(plugin(&folder, "mine"), &mine).unwrap();
    let list = write_list(&folder, &[("a", "weather", "yellow")]);
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, YELLOW);
    let (manifest, away) = (mine.join("plugin.toml"), folder.join("away"));
    fs::rename(&manifest, &away).unwrap();
    let status = dev.until(SOON, |status| status["error"] != json!(null));
    assert!(error_of(&status).contains("plugin.toml: "), "{status:#}");
    fs::rename(&away, &manifest).unwrap();
    let status = dev.until(SOON, |status| status["error"] == json!(null));
    assert_eq!((version_of(&status), dev.field()), (version, YELLOW));
}

#[test]
fn switches_change_the_panel() {
    let folder = folder("switches");
    let mine = plugin(&folder, "mine");
    let sample = r#"{ "now": "2026-12-29T05:15:00Z", "time_zone": "Europe/Berlin", "data": {},
        "state": { "n": 5 } }"#;
    fs::write(mine.join("samples/other.json"), sample).unwrap();
    let list = write_list(&folder, &[("a", "mine", "yellow"), ("b", "mine", "green")]);
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, YELLOW);
    let status = dev.status();
    let buttons = json!([["A", "Next"], ["B", ""], ["C", ""], ["D", "Card 2"]]);
    assert_eq!(status["buttons"], buttons);
    assert_eq!(status["samples"], json!(["example", "other"]));
    // The names that the panel's buttons use.
    let screens = json!([["a", "Card 1"], ["b", "Card 2"]]);
    assert_eq!(status["screens"], screens);
    assert_eq!(
        (&status["screen"], &status["state"]),
        (&json!("a"), &json!({}))
    );

    dev.switch(json!({ "width": 480, "height": 800 }));
    dev.expect(SOON, &mut version, YELLOW);
    let picture = dev.picture();
    assert_eq!((picture.width(), picture.height()), (480, 800));

    dev.switch(json!({ "palette": "Mono", "lang": "ru", "buttons": 5, "sample": "other" }));
    dev.until(SOON, |status| version_of(status) > version);
    let picture = dev.picture();
    let (pixels, _) = picture.as_raw().as_chunks::<4>();
    let is_mono = |&[r, g, b, _]: &[u8; 4]| [r, g, b] == [0; 3] || [r, g, b] == [255; 3];
    assert!(pixels.iter().all(is_mono));
    let status = dev.status();
    let buttons = json!([
        ["A", "Дальше"],
        ["B", ""],
        ["C", ""],
        ["D", ""],
        ["E", "Card 2"]
    ]);
    assert_eq!(status["buttons"], buttons);
    assert_eq!(status["state"], json!({ "n": 5 }));

    dev.send(json!({ "button": { "place": 4, "down": true } }));
    dev.send(json!({ "button": { "place": 4, "down": false } }));
    let status = dev.until(SOON, |status| status["screen"] == "b");
    assert_eq!(status["error"], json!(null));
}

#[test]
fn the_language_of_a_saved_list_counts() {
    let folder = folder("lang");
    plugin(&folder, "mine");
    let list = write_list(&folder, &[("a", "mine", "yellow"), ("b", "mine", "green")]);
    let dev = Dev::start(&list);
    dev.expect(START, &mut 0, YELLOW);
    let has_lang = |status: &Value, lang: &str, next: &str| {
        status["switches"]["lang"] == lang && status["buttons"][0][1] == next
    };
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, format!("lang = \"ru\"\n{text}")).unwrap();
    dev.until(SOON, |status| has_lang(status, "ru", "Дальше"));
    // The switch counts again until the list names another language.
    dev.switch(json!({ "lang": "en" }));
    dev.until(SOON, |status| has_lang(status, "en", "Next"));
    replace(list, "yellow", "red");
    dev.until(SOON, |_| dev.field() == RED);
    assert!(has_lang(&dev.status(), "en", "Next"));
}

#[test]
fn the_theme_of_a_saved_list_counts() {
    let folder = folder("theme");
    plugin(&folder, "mine");
    let list = write_list(&folder, &[("a", "mine", "yellow"), ("b", "mine", "green")]);
    let dev = Dev::start(&list);
    dev.expect(START, &mut 0, YELLOW);
    assert_eq!(dev.status()["switches"]["theme"], "calendar");
    let text = fs::read_to_string(&list).unwrap();
    fs::write(
        &list,
        text.replace("settings", "theme = \"board\"\nsettings"),
    )
    .unwrap();
    let status = dev.until(SOON, |_| dev.field() == BLACK);
    assert_eq!(status["switches"]["theme"], "board");
    // The switch counts again until the list names another theme.
    dev.switch(json!({ "theme": "colour" }));
    dev.until(SOON, |_| dev.field() == YELLOW);
    replace(list, "yellow", "red");
    dev.until(SOON, |_| dev.field() == RED);
}

#[test]
fn the_page_knows_the_looks_of_each_screen() {
    let folder = folder("looks");
    let mine = plugin(&folder, "mine");
    let manifest = mine.join("plugin.toml");
    let looks = r#"looks = ["calendar", "colour", "board"]"#;
    replace(manifest.clone(), looks, r#"looks = ["board", "colour"]"#);
    let list = write_list(
        &folder,
        &[("a", "mine", "yellow"), ("weather", "weather", "")],
    );
    let dev = Dev::start(&list);
    let status = dev.until(START, |status| status["screen"] == "a");
    let of_weather = ["calendar", "colour", "board"];
    let looks = json!({ "a": ["board", "colour"], "weather": of_weather });
    assert_eq!(status["looks"], looks);
    assert_eq!(status["switches"]["theme"], "board"); // its first, for want of calendar
    replace(manifest, r#"["board", "colour"]"#, "[]");
    let status = dev.until(SOON, |status| status["looks"]["a"] == json!(["calendar"]));
    assert_eq!(status["switches"]["theme"], "calendar");
}

#[test]
fn a_sample_brings_its_time() {
    let mine = plugin(&folder("time"), "mine");
    let template = r#"<body style="height: 100vh; background: {{ "red" if now|time == "06:15" else "blue" }}">"#;
    fs::write(mine.join("template.html"), template).unwrap();
    let mut version = 0;
    let dev = Dev::start(&mine);
    dev.expect(START, &mut version, RED); // 05:15 in UTC, in Berlin
    dev.switch(json!({ "time": "2026-12-29T18:00" }));
    dev.expect(SOON, &mut version, BLUE);
}

#[test]
fn a_sample_brings_its_calendars() {
    let dev = Dev::start(Path::new("calendar"));
    let status = dev.until(START, |status| version_of(status) > 0);
    assert_eq!(status["error"], json!(null));
    let calendars = &status["data"]["calendars"];
    assert_eq!(calendars["names"], json!(["Family", "Work"]));
    assert_eq!(calendars["events"][0]["title"], "School holidays");
}

#[test]
fn a_sample_brings_its_photo() {
    let is_paper = |dev: &Dev| {
        let picture = dev.picture();
        let (pixels, _) = picture.as_raw().as_chunks::<4>();
        pixels.iter().all(|pixel| *pixel == [255; 4])
    };
    let dev = Dev::start(Path::new("photos"));
    let status = dev.until(START, |status| version_of(status) > 0);
    let photo = &status["data"]["photos"];
    assert_eq!(
        (&photo["name"], &photo["count"]),
        (&json!("upright.png"), &json!(1))
    );
    assert!(!is_paper(&dev));
    dev.send(json!({ "command": { "action": "next" } }));
    let status = dev.until(SOON, |status| status["blinks"] == 1);
    assert_eq!(status["blink"], "refused");

    dev.switch(json!({ "sample": "wide" }));
    dev.until(SOON, |status| {
        status["data"]["photos"]["name"] == "wide.png"
    });
    dev.switch(json!({ "sample": null }));
    let status = dev.until(SOON, |status| shows(status, "start"));
    assert_eq!(status["error"], json!(null));
}

#[test]
fn inputs_can_be_tried() {
    let folder = folder("inputs");
    let (note, tasks) = (plugin(&folder, "mine"), plugin(&folder, "other"));
    for (plugin, kind) in [(&note, "text"), (&tasks, "list")] {
        let input = format!("\n[[input]]\nkey = \"typed\"\ntype = \"{kind}\"\nlabel = \"Type\"\n");
        append(&plugin.join("plugin.toml"), &input);
        let template =
            r#"<body style="height: 100vh; background: {{ "red" if state.typed else "blue" }}">"#;
        fs::write(plugin.join("template.html"), template).unwrap();
    }
    let list = write_list(
        &folder,
        &[("a", "mine", "yellow"), ("b", "other", "yellow")],
    );
    let files = || {
        let mut folders = vec![folder.clone()];
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => files.push(path),
                }
            }
        }
        files.sort();
        files
    };
    let before = files();
    let mut version = 0;
    let dev = Dev::start(&list);
    dev.expect(START, &mut version, BLUE);
    let field = |kind| json!({ "kind": kind, "key": "typed", "label": "Type" });
    let inputs = json!({ "a": field("text"), "b": field("list") });
    assert_eq!(dev.status()["inputs"], inputs);

    let send = |screen: &str, entry: Value| dev.send(json!({ "screen": screen, "entry": entry }));
    let text = |text: &str| json!({ "text": { "text": text, "seen": null } });
    send("a", text("Hello"));
    dev.expect(SOON, &mut version, RED);
    let status = dev.status();
    assert_eq!(status["state"]["typed"]["text"], "Hello");
    assert_eq!(status["states"]["a"], status["state"]);
    send("a", text(&"a".repeat(161))); // from a page that has not seen the first
    dev.until(SOON, |status| status["log"].to_string().contains("Changed"));

    send(
        "b",
        json!({ "list": { "lines": [], "new": ["Milk", "Bread"] } }),
    );
    let status = dev.until(SOON, |status| status["states"]["b"] != json!(null));
    assert_eq!(status["states"]["b"]["typed"][1]["text"], "Bread");
    dev.send(json!({ "command": { "show": "b" } }));
    dev.until(SOON, |status| {
        status["screen"] == "b" && status["state"] == status["states"]["b"]
    });
    assert_eq!(files(), before);
}

#[test]
fn the_page_and_the_terminal_show_no_link() {
    let folder = folder("links");
    let list = folder.join("list.toml");
    let text = r#"
[[calendars]]
name = "Home"
link = "http://127.0.0.1:9/secret"
[[calendars]]
name = "Work"
link = "https://secret@example.com/secret"
[[screens]]
id = "calendar"
plugin = "calendar"
"#;
    fs::write(&list, text).unwrap();
    let mut dev = Dev::start(&list);
    let status = dev.until(START, |status| shows(status, "no_data"));
    let error = error_of(&status);
    assert!(
        error.contains("`Home`: 127.0.0.1") && error.contains("`Work`: "),
        "{error}"
    );
    dev.child.kill().unwrap();
    let mut told = status.to_string();
    let mut stderr = dev.child.stderr.take().unwrap();
    stderr.read_to_string(&mut told).unwrap();
    assert!(!told.contains("secret"), "{told}");
}

#[test]
fn the_light_of_a_quick_refresh_is_counted() {
    let mine = plugin(&folder("light"), "mine");
    let mut version = 0;
    let dev = Dev::start(&mine);
    dev.expect(START, &mut version, BLUE);
    for count in 1..=2 {
        dev.send(json!({ "command": "refresh" }));
        dev.until(SOON, |status| {
            status["lights"] == count && status["light"] == false
        });
    }
    assert_eq!(version_of(&dev.status()), version); // nothing else shows that it was accepted
}

#[test]
fn each_refused_press_is_seen() {
    let mine = plugin(&folder("refused"), "mine");
    let dev = Dev::start(&mine);
    dev.expect(START, &mut 0, BLUE);
    for _ in 0..2 {
        for down in [true, false] {
            dev.send(json!({ "button": { "place": 0, "down": down } }));
        }
    }
    let status = dev.until(SOON, |status| status["blinks"] == 2);
    assert_eq!(status["blink"], "refused");
    assert_eq!(status["light"], false);
}

#[test]
fn an_empty_page_is_no_mistake() {
    let folder = folder("empty");
    let mine = plugin(&folder, "mine");
    let sample = mine.join("samples/example.json");
    replace(sample.clone(), "Hello", " ");
    let (mine, out) = (mine.to_str().unwrap(), folder.join("out"));

    let render = inkberry(&["render", mine, "--out", out.to_str().unwrap()]);
    assert_eq!(render.status.code(), Some(0));
    assert_eq!(fs::read_dir(out).unwrap().count(), 0);
    let stdout = String::from_utf8(render.stdout).unwrap();
    let expected = "18 with nothing to show, like mine-example-calendar-800x480-color-en.png\n";
    assert_eq!(stdout, expected);
    let check = inkberry(&["check", mine]);
    assert_eq!(check.status.code(), Some(0));

    let dev = Dev::start(Path::new(mine));
    let status = dev.until(START, |status| shows(status, "start"));
    assert!(status["log"].to_string().contains("nothing to show"));
    assert_eq!(status["error"], json!(null));
    replace(sample, r#"" ""#, r#""Hello""#);
    dev.expect(SOON, &mut version_of(&status), BLUE);
}

#[test]
fn wrong_use_is_explained() {
    let folder = folder("wrong");
    let mine = plugin(&folder, "mine");
    let mine = mine.to_str().unwrap();
    let list = folder.join("list.toml");
    let list = list.to_str().unwrap();
    let reason = |args: &[&str]| {
        let output = inkberry(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        String::from_utf8(output.stderr).unwrap()
    };

    let error = reason(&["dev", "wether"]);
    assert!(
        error.contains("wether") && error.contains("weather"),
        "{error}"
    );
    let error = reason(&["dev", list]);
    assert!(error.contains("list.toml"), "{error}");
    fs::write(list, "\nlang = 5").unwrap();
    let error = reason(&["dev", list]);
    assert!(error.contains("list.toml, line 2: "), "{error}");
    write_list(&folder, &[("a", "wether", "red")]);
    assert!(reason(&["dev", list]).contains("wether"));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let error = reason(&["dev", mine, "--port", &port]);
    assert!(error.contains(&port) && error.contains("--port"), "{error}");

    for port in ["", "x", "70000"] {
        let output = inkberry(&["dev", mine, "--port", port]);
        assert_eq!(output.status.code(), Some(2), "{port}");
    }
}
