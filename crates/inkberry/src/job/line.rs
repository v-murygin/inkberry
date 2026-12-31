//! The line at the bottom that says what the buttons do, and from when old data are.

use inkberry_core::i18n::Formats;
use inkberry_core::job::{JobRequest, Surface};
use minijinja::value::Serde;
use minijinja::{Environment, context};

use crate::job::draw::{self, Picture};
use crate::job::panel;
use crate::languages::own_layers;
use crate::themes::add_parts;

pub fn draw(request: &JobRequest) -> Result<Picture, String> {
    let (html, lang) = (fill(request)?, &request.locale.lang);
    draw::draw(&html, &surface(request), lang, request.check)
}

pub fn surface(request: &JobRequest) -> Surface {
    let Surface { width, height, .. } = request.surface;
    Surface {
        height: width.min(height) / 16,
        ..request.surface
    }
}

pub fn fill(request: &JobRequest) -> Result<String, String> {
    let formats = Formats::new(&own_layers(&request.locale.lang), &request.locale)?;
    let mark = request.data_from.map(|at| formats.data_from(at));
    let template = include_str!("../../templates/line.html");
    let mut env = Environment::new(); // the ending of the name switches HTML escaping on
    add_parts(&mut env, &request.theme);
    let values = context! { line => Serde(&request.line), mark, panel => Serde(panel(request)) };
    let html = env.render_named_str("line.html", template, values);
    Ok(html.expect("the template is tested"))
}
