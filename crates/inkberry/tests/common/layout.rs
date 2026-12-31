//! Where the texts of a page are.

use std::sync::Arc;

use inkberry::themes::THEMES;
use inkberry_core::job::Surface;
use takumi::prelude::{
    FontResource, FontSource, Fonts, FromHtmlOptions, Lang, MeasuredNode, RenderOptions,
    StyleSheet, Viewport,
};

struct Text {
    text: String,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

/// Pairs of texts that lie on each other. The box of a line is higher than its letters, so only
/// the middle half of it counts.
pub fn overlaps(html: &str, surface: &Surface, lang: &str) -> Vec<String> {
    let mut texts = Vec::new();
    collect(&measure(html, surface, lang), &mut texts);
    let mut found = Vec::new();
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            let width = a.right.min(b.right) - a.left.max(b.left);
            let height = a.bottom.min(b.bottom) - a.top.max(b.top);
            if width > 1.0 && height > 1.0 {
                found.push(format!("`{}` and `{}` overlap", a.text, b.text));
            }
        }
    }
    found
}

fn collect(node: &MeasuredNode, texts: &mut Vec<Text>) {
    let [.., left, top] = node.transform;
    for run in node.runs.iter().filter(|run| !run.text.trim().is_empty()) {
        let (left, top) = (left + run.x, top + run.y);
        texts.push(Text {
            text: run.text.clone(),
            left,
            right: left + run.width,
            top: top + run.height * 0.25,
            bottom: top + run.height * 0.75,
        });
    }
    node.children.iter().for_each(|child| collect(child, texts));
}

/// Lays the page out as `draw` does.
fn measure(html: &str, surface: &Surface, lang: &str) -> MeasuredNode {
    let inter: &[u8] = include_bytes!("../../../../fonts/Inter.ttf");
    let chinese: &[u8] = include_bytes!("../../../../fonts/NotoSansSC.ttf");
    let mut fonts = Fonts::default();
    let themes = THEMES.iter().map(|theme| theme.font_file);
    for file in [inter].into_iter().chain(themes).chain([chinese]) {
        let font = FontResource::new(FontSource::from_static(file));
        fonts.register(font).unwrap();
    }
    let options = FromHtmlOptions::builder().document(true).build();
    let page = takumi::parse_html(html, options).unwrap();
    let base = "html, body { margin: 0 } body { font-family: Inter }";
    let css = [base]
        .into_iter()
        .chain(page.css.iter().map(String::as_str));
    let options = RenderOptions::builder()
        .viewport(Viewport::new((surface.width, surface.height)))
        .fonts(&fonts)
        .stylesheet(Arc::new(StyleSheet::parse_list_loosy(css)))
        .lang(Some(Lang::parse(lang).unwrap()))
        .node(page.node)
        .build();
    takumi::measure(options).unwrap()
}
