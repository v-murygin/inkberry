use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use inkberry::languages::LOCALES;
use inkberry::plugins::{
    Plugin, SIZES, built_in, draw_sample, open, open_beside, read_sample, sample_request,
    sample_requests, title,
};
use inkberry::themes;
use inkberry_core::data::Sample;
use inkberry_core::image::Palette;
use inkberry_core::manifest::Manifest;
use takumi::prelude::ImageSource;

const WEATHER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../plugins/weather");
const CARD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/starter/card");

/// An empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn render(plugin: &Path, out: &Path) -> Output {
    render_with(plugin, out, &[])
}

fn render_with(plugin: &Path, out: &Path, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .arg("render")
        .arg(plugin)
        .args(options)
        .arg("--out")
        .arg(out)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// What the names of Weather's pictures end with, one for each view.
fn endings() -> Vec<String> {
    let views = &open("weather").unwrap().manifest.views;
    if views.is_empty() {
        return vec![String::new()];
    }
    views.iter().map(|view| format!("-{view}")).collect()
}

/// Checks that `out` holds the pictures of Weather's sample in these themes and nothing else.
fn assert_every_picture(id: &str, themes: &[&str], out: &Path) {
    let endings = endings();
    let mut expected = BTreeSet::new();
    for (width, height) in SIZES {
        for (color, palette) in [("color", Palette::Spectra6), ("mono", Palette::Mono)] {
            let languages = LOCALES.iter().map(|(lang, _)| lang);
            let names =
                languages.flat_map(|lang| endings.iter().map(move |e| format!("{lang}{e}")));
            for (theme, end) in names.flat_map(|end| themes.iter().map(move |t| (t, end.clone()))) {
                let name = format!("{id}-berlin-{theme}-{width}x{height}-{color}-{end}.png");
                let png = fs::read(out.join(&name)).expect(&name);
                let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&png) else {
                    panic!("{name} is no picture");
                };
                assert_eq!((picture.width(), picture.height()), (width, height));
                let (pixels, _) = picture.data().as_chunks::<4>();
                let of_the_panel = |&[r, g, b, alpha]: &[u8; 4]| {
                    alpha == 255 && palette.colors().contains(&[r, g, b])
                };
                assert!(pixels.iter().all(of_the_panel), "{name}");
                expected.insert(name);
            }
        }
    }
    let written = fs::read_dir(out)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(written, expected);
}

/// What a usual mat leaves of 800×480, and the largest one of the smallest panel that can have it.
#[test]
fn the_plugins_fit_behind_a_mat() {
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    for plugin in built_in() {
        for (name, json) in &plugin.samples {
            let sample = read_sample(name, json).unwrap();
            for size in [(680, 420), (420, 680), (398, 254), (254, 398)] {
                for (theme, lang) in plugin.looks().into_iter().zip(["en", "ru", "de"]) {
                    let request =
                        sample_request(&plugin, &sample, theme, lang, size, Palette::Mono);
                    let (reply, _) = draw_sample(program, &plugin, &request).unwrap();
                    assert_eq!(reply.problems, [""; 0], "{name} {theme} {lang} {size:?}");
                }
            }
        }
    }
}

#[test]
fn render_writes_every_picture() {
    let out = folder("render").join("new");
    let output = render(Path::new("weather"), &out);
    assert_eq!(stderr(&output), "");
    assert_eq!(output.status.code(), Some(0));
    assert_every_picture("weather", &themes::names(), &out);
    let requests = sample_requests(&open("weather").unwrap(), &themes::names()).unwrap();
    assert_eq!(fs::read_dir(&out).unwrap().count(), requests.len());
    let summary = format!("{} pictures in {}\n", requests.len(), out.display());
    assert_eq!(String::from_utf8_lossy(&output.stdout), summary);
}

#[test]
fn render_draws_one_theme() {
    let folder = folder("one-theme");
    let out = folder.join("out");
    let output = render_with(Path::new("weather"), &out, &["--theme", "board"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_every_picture("weather", &["board"], &out);

    let output = render_with(Path::new("weather"), &folder, &["--theme", "bored"]);
    let expected = "no theme is called `bored`, only calendar, colour, board\n";
    assert_eq!(stderr(&output), expected);
    assert_eq!(output.status.code(), Some(1));
}

/// Weather with two views and three actions, whatever it has by itself.
fn weather_with_views() -> Plugin {
    let manifest = r#"
id = "weather"
api = 0
name = "t:name"
update = "1h"
views = ["one", "two"]
action = [
  { id = "a", label = "t:wind", does = "switch-view", repeat = true },
  { id = "b", label = "Plain", does = "refresh", repeat = true },
  { id = "c", label = "Third", does = "refresh", repeat = true },
]
"#;
    Plugin {
        manifest: Arc::new(Manifest::parse(manifest).unwrap()),
        ..open("weather").unwrap()
    }
}

#[test]
fn every_view_has_its_pictures() {
    let requests = sample_requests(&weather_with_views(), &["board"]).unwrap();
    assert_eq!(requests.len(), 2 * SIZES.len() * 2 * LOCALES.len());
    for (name, request) in &requests {
        let view = request.view.as_deref().unwrap();
        assert!(["one", "two"].contains(&view), "{view}");
        assert!(name.ends_with(&format!("-{view}.png")), "{name}");
    }
}

#[test]
fn samples_carry_the_line() {
    let line = |plugin: &Plugin, lang| {
        let sample: Sample = serde_json::from_str(&plugin.samples[0].1).unwrap();
        sample_request(plugin, &sample, "board", lang, SIZES[0], Palette::Mono).line
    };
    let labels = |labels: [&str; 4]| -> Vec<(String, String)> {
        let names = ["A", "B", "C", "D"].map(str::to_owned);
        names.into_iter().zip(labels.map(str::to_owned)).collect()
    };
    let mut weather = weather_with_views();
    assert_eq!(line(&weather, "en"), labels(["Next", "Wind", "Plain", ""]));
    assert_eq!(
        line(&weather, "ru"),
        labels(["Дальше", "Ветер", "Plain", ""])
    );
    Arc::make_mut(&mut weather.manifest).actions.clear();
    assert_eq!(line(&weather, "en"), labels(["Next", "", "", ""]));
}

#[test]
fn titles_come_from_the_plugins_texts() {
    let weather = open("weather").unwrap();
    for (text, lang, expected) in [
        ("t:name", "en", "Weather"),
        ("t:name", "ru", "Погода"),
        ("t:views.days", "en", "Days"),
        ("Plain", "ru", "Plain"),
        ("t:lost", "en", "lost"),
    ] {
        assert_eq!(title(&weather, text, lang), expected);
    }
}

#[test]
fn a_folder_beside_comes_before_a_built_in_plugin() {
    let folder = folder("beside");
    assert_eq!(
        open_beside(&folder, "weather").unwrap().template,
        open("weather").unwrap().template
    );
    copy(Path::new(WEATHER), &folder.join("weather"));
    fs::write(folder.join("weather/template.html"), "mine").unwrap();
    assert_eq!(open_beside(&folder, "weather").unwrap().template, "mine");
    let error = open_beside(&folder, "wether").err().unwrap();
    assert!(
        error.contains("wether") && error.contains("weather"),
        "{error}"
    );
}

#[test]
fn an_unknown_plugin_lists_the_known_ones() {
    let output = render(Path::new("wether"), &folder("unknown"));
    assert!(stderr(&output).contains("weather"), "{}", stderr(&output));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_folder_works_like_a_built_in_plugin() {
    let folder = folder("folder");
    let (mine, out) = (folder.join("mine"), folder.join("out"));
    copy(Path::new(WEATHER), &mine);
    let manifest = mine.join("plugin.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let text = text.replace(r#"id = "weather""#, r#"id = "mine""#);
    fs::write(&manifest, &text).unwrap();
    // macOS puts such files beside the real ones when it copies or packs a folder.
    fs::write(mine.join("samples/._berlin.json"), b"\xff").unwrap();
    let output = render(&mine, &out);
    assert_eq!(stderr(&output), "");
    assert_every_picture("mine", &themes::names(), &out);

    fs::write(&manifest, text + "scirpt = 1\n").unwrap();
    let output = render(&mine, &out);
    let error = stderr(&output);
    assert!(error.contains("plugin.toml, line"), "{error}");
    assert!(error.contains("scirpt"), "{error}");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_faulty_picture_does_not_stop_the_others() {
    let folder = folder("faulty");
    let (mine, out) = (folder.join("mine"), folder.join("out"));
    copy(Path::new(WEATHER), &mine);
    fs::remove_dir_all(mine.join("themes")).unwrap();
    let template = "{% if panel.color %}{{ 1|shine }}{% else %}{{ t('lost') }}{% endif %}";
    fs::write(mine.join("template.html"), template).unwrap();
    let output = render(&mine, &out);
    let error = stderr(&output);
    let pictures = themes::names().len() * SIZES.len() * 2 * LOCALES.len() * endings().len();
    for line in error.lines() {
        assert!(line.starts_with("weather-berlin-"), "{line}");
        let fault = if line.contains("-color-") {
            ".png: template.html, line 1: "
        } else {
            ".png: missing text: lost"
        };
        assert!(line.contains(fault), "{line}");
    }
    assert_eq!(error.lines().count(), pictures, "{error}");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fs::read_dir(out).unwrap().count(), pictures / 2);
}

#[test]
fn a_layout_takes_the_place_of_the_template() {
    let folder = folder("layout");
    let mine = folder.join("mine");
    copy(Path::new(CARD), &mine);
    fs::create_dir(mine.join("themes")).unwrap();
    fs::write(mine.join("themes/board.html"), "{{ t('from the layout') }}").unwrap();
    fs::write(mine.join("template.html"), "{{ t('from the template') }}").unwrap();
    for (theme, expected) in [("board", "the layout"), ("calendar", "the template")] {
        let output = render_with(&mine, &folder.join("out"), &["--theme", theme]);
        let error = stderr(&output);
        let missing = format!("missing text: from {expected}");
        assert!(
            error.lines().all(|line| line.ends_with(&missing)),
            "{error}"
        );
        assert!(!error.is_empty(), "{theme}");
    }
}

#[test]
fn a_mistake_names_the_layout() {
    let folder = folder("faulty-layout");
    let mine = folder.join("mine");
    copy(Path::new(CARD), &mine);
    fs::create_dir(mine.join("themes")).unwrap();
    fs::write(mine.join("themes/board.html"), "\n{{ 1|shine }}").unwrap();
    let output = render_with(&mine, &folder.join("out"), &["--theme", "board"]);
    let error = stderr(&output);
    assert!(
        error.contains(".png: themes/board.html, line 2: "),
        "{error}"
    );
}

#[test]
fn a_folder_without_samples_is_refused() {
    let folder = folder("no-samples");
    let (mine, out) = (folder.join("mine"), folder.join("out"));
    copy(Path::new(WEATHER), &mine);
    fs::remove_dir_all(mine.join("samples")).unwrap();
    let output = render(&mine, &out);
    let error = stderr(&output);
    assert!(error.contains("mine: no samples/*.json"), "{error}");
    assert_eq!(output.status.code(), Some(1));
}

#[cfg(feature = "scripts")]
#[test]
fn a_script_gets_the_settings_and_the_state_of_the_sample() {
    let folder = folder("script");
    let (mine, out) = (folder.join("mine"), folder.join("out"));
    let manifest = r#"
id = "mine"
api = 0
name = "Mine"
script = "count.js"
update = "1h"
settings = [
  { key = "kept", type = "bool", default = true },
  { key = "changed", type = "bool", default = true },
]
"#;
    let sample = r#"{
  "now": "2026-12-29T05:15:00Z", "time_zone": "Europe/Berlin", "data": {},
  "settings": { "changed": false }, "state": { "n": 1 }
}"#;
    let script = "export const run = (event, { settings, state }) =>
        ({ view: `${settings.kept} ${settings.changed} ${state.n}` });";
    fs::create_dir_all(mine.join("samples")).unwrap();
    for (name, content) in [
        ("plugin.toml", manifest),
        ("count.js", script),
        ("template.html", "{{ t(result) }}"), // an unknown text is reported
        ("samples/one.json", sample),
    ] {
        fs::write(mine.join(name), content).unwrap();
    }
    let error = stderr(&render(&mine, &out));
    let expected = "mine-one-calendar-800x480-color-en.png: missing text: true false 1";
    assert_eq!(error.lines().next(), Some(expected), "{error}");
}
