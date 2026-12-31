//! The pages of one built-in plugin, everywhere it can hang.

use inkberry::job::draw::draw;
use inkberry::job::page_surface;
use inkberry::job::template::fill;
use inkberry::languages::{LOCALES, layers};
use inkberry::plugins::{SIZES, open, own, sample_request, sample_state};
use inkberry::themes;
use inkberry_core::data::Sample;
use inkberry_core::image::Palette;
use inkberry_core::job::{JobRequest, Part};
use serde_json::Value;

/// What each sample of the plugin holds.
pub fn samples(plugin: &str) -> Vec<Sample> {
    let samples = open(plugin).unwrap().samples.into_iter();
    samples
        .map(|(_, json)| serde_json::from_str(&json).unwrap())
        .collect()
}

/// In every theme and language, at every size and in both palettes.
pub fn everywhere(plugin: &str, sample: &Sample) -> Vec<JobRequest> {
    let plugin = open(plugin).unwrap();
    let mut requests = Vec::new();
    for theme in themes::names() {
        for (lang, _) in LOCALES {
            for size in SIZES {
                for palette in [Palette::Spectra6, Palette::Mono] {
                    requests.push(sample_request(&plugin, sample, theme, lang, size, palette));
                }
            }
        }
    }
    requests
}

pub fn html(request: &JobRequest) -> String {
    let filled = fill(request, &Value::Null).unwrap();
    assert_eq!(filled.problems, [""; 0]);
    filled.html
}

/// Draws the page and expects that nothing goes wrong.
pub fn assert_it_fits(request: &JobRequest, what: &str) {
    let (surface, lang) = (page_surface(request), &request.locale.lang);
    let picture = draw(&html(request), &surface, lang, true).unwrap();
    let place = format!("{} {surface:?} {lang}", request.theme);
    assert_eq!(picture.problems, [""; 0], "{what}: {place}");
}

/// The pixels of this page, without a check.
pub fn picture(request: &JobRequest, html: &str) -> Vec<u8> {
    let (surface, lang) = (page_surface(request), &request.locale.lang);
    draw(html, &surface, lang, false).unwrap().rgba
}

/// Both lines that Home shows.
pub fn summary(plugin: &str, sample: &Sample, lang: &str) -> [String; 2] {
    let plugin = open(plugin).unwrap();
    let home = &own()[0];
    let mut request = sample_request(home, sample, "colour", lang, SIZES[0], Palette::Mono);
    request.parts = vec![Part {
        title: plugin.name(lang),
        button: None,
        presses: 0,
        summary: plugin.summary.clone(),
        texts: layers(&plugin.texts, lang),
        settings: plugin.manifest.settings_with(&sample.settings),
        state: sample_state(sample, lang),
        data: sample.data.clone(),
        time_zone: None,
        imperial: None,
        place: None,
    }];
    request.plugin.template = "{{ tiles[0].fact }}\n{{ tiles[0].rest }}".to_owned();
    request.plugin.file = "tiles.txt".to_owned();
    let text = html(&request);
    let (fact, rest) = text.split_once('\n').unwrap();
    [fact, rest].map(str::to_owned)
}
