mod common;

use common::request;
use inkberry::job::draw::draw;
use inkberry::job::page_surface;
use inkberry::job::template::fill;
use inkberry::plugins::SIZES;
use inkberry::themes::{find, names};
use inkberry_core::image::Palette;
use inkberry_core::job::JobRequest;
use serde_json::Value;

const DOCS: &str = include_str!("../../../docs/plugins/themes.md");

/// Fills and draws the page and gives everything that went wrong.
fn problems(request: &JobRequest) -> Vec<String> {
    let filled = fill(request, &Value::Null).unwrap();
    let picture = draw(&filled.html, &page_surface(request), "en", true).unwrap();
    [filled.problems, picture.problems].concat()
}

#[test]
fn the_example_of_the_documentation_works() {
    let (_, example) = DOCS.split_once("```html\n").unwrap();
    let (example, _) = example.split_once("```").unwrap();
    let mut request = request(example);
    request.line = vec![("A".to_owned(), "Next".to_owned())];
    for theme in names() {
        for (width, height) in SIZES {
            for palette in [Palette::Spectra6, Palette::Mono] {
                request.theme = theme.to_owned();
                (request.surface.width, request.surface.height) = (width, height);
                request.surface.palette = palette;
                assert_eq!(problems(&request), [""; 0], "{theme} {width} {palette:?}");
            }
        }
    }
}

#[test]
fn the_calendar_stands_in_for_no_choice() {
    assert_eq!(find(None).name, "calendar");
    assert_eq!(find(Some("bored")).name, "calendar");
    assert_eq!(find(Some("colour")).name, "colour");
}

#[test]
fn a_page_without_parts_is_the_same_in_every_theme() {
    let mut request = request("<p>{{ 7|degrees }} Погода</p>");
    let pages = names().into_iter().map(|theme| {
        request.theme = theme.to_owned();
        let html = fill(&request, &Value::Null).unwrap().html;
        draw(&html, &request.surface, "en", true).unwrap().rgba
    });
    let pages: Vec<_> = pages.collect();
    assert!(pages.windows(2).all(|two| two[0] == two[1]));
}
