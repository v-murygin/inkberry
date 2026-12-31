//! Draws a page.

use std::collections::HashMap;
use std::iter;
use std::sync::Arc;

use inkberry_core::job::Surface;
use takumi::prelude::{
    FontResource, FontSource, Fonts, FromHtmlOptions, ImageSource, Lang, MeasuredNode, RenderNeeds,
    RenderOptions, StyleSheet, Viewport,
};

use crate::themes::THEMES;

const INTER: &[u8] = include_bytes!("../../../../fonts/Inter.ttf");
/// Only Chinese signs and full-width punctuation: `tools/fonts` cuts it.
const CHINESE: &[u8] = include_bytes!("../../../../fonts/NotoSansSC.ttf");
const BASE_CSS: &str = "html, body { margin: 0 } body { font-family: Inter }";

pub struct Picture {
    /// Opaque RGBA.
    pub rgba: Vec<u8>,
    /// For each pixel whether a picture from the network shows there; empty if none does.
    pub covered: Vec<bool>,
    pub problems: Vec<String>,
}

/// Draws the page over white. With `check` it also looks for what would go wrong in silence.
pub fn draw(html: &str, surface: &Surface, lang: &str, check: bool) -> Result<Picture, String> {
    draw_with(html, surface, lang, check, None)
}

/// Like `draw`, with the file of the picture that `<img src="photo">` shows.
pub fn draw_with(
    html: &str,
    surface: &Surface,
    lang: &str,
    check: bool,
    photo: Option<Vec<u8>>,
) -> Result<Picture, String> {
    let files = Files {
        photo,
        pictures: Vec::new(),
    };
    draw_files(html, surface, lang, check, files)
}

/// The files of all pictures that the page can show.
#[derive(Default)]
pub struct Files {
    /// For `<img src="photo">`.
    pub photo: Option<Vec<u8>>,
    /// Those from the network, by what stands for them.
    pub pictures: Vec<(String, Vec<u8>)>,
}

/// Like `draw`, with these pictures.
pub fn draw_files(
    html: &str,
    surface: &Surface,
    lang: &str,
    check: bool,
    files: Files,
) -> Result<Picture, String> {
    let mut images = HashMap::new();
    if let Some(photo) = files.photo {
        let photo = ImageSource::from_bytes(&photo).map_err(|_| "the photo cannot be read")?;
        images.insert(Arc::from("photo"), photo);
    }
    // The same page with nothing in the place of these pictures shows what they cover.
    let mut empty = HashMap::new();
    for (name, file) in files.pictures {
        if !html.contains(&name) {
            continue; // each takes much memory
        }
        let unread = |_| "a picture from the network cannot be read";
        let picture = ImageSource::from_bytes(&file).map_err(unread)?;
        if let ImageSource::Bitmap(bitmap) = &picture {
            let (width, height) = (bitmap.width(), bitmap.height());
            let nothing = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"/>"#
            );
            let nothing = ImageSource::from_bytes(nothing.as_bytes()).map_err(unread)?;
            empty.insert(Arc::from(name.as_str()), nothing);
        }
        images.insert(Arc::from(name.as_str()), picture);
    }
    let lang = Lang::parse(lang).map_err(|error| error.to_string())?;
    let fonts = fonts(html)?;
    let parse = |html: &str, images: &HashMap<Arc<str>, ImageSource>| {
        let options = FromHtmlOptions::builder().document(true).build();
        let page = takumi::parse_html(html, options).map_err(|error| error.to_string())?;
        let css = [BASE_CSS]
            .into_iter()
            .chain(page.css.iter().map(String::as_str));
        Ok::<_, String>(
            RenderOptions::builder()
                .viewport(Viewport::new((surface.width, surface.height)))
                .fonts(&fonts)
                .images(images.clone())
                .stylesheet(Arc::new(StyleSheet::parse_list_loosy(css)))
                .lang(Some(lang))
                .node(page.node)
                .build(),
        )
    };

    let html = &without_fillers(html);
    let mut page = parse(html, &images)?;
    let mut needs = takumi::needs(page.clone());
    needs
        .images
        .retain(|name| !images.contains_key(name.as_str())); // it lists all that a page uses
    if !needs.missing_characters.is_empty() {
        let html = without(html, &needs.missing_characters);
        page = parse(&html, &images)?;
        // What is left was written as an escape, like `&#128512;` or `\1F600`.
        let escaped = takumi::needs(page.clone()).missing_characters;
        if !escaped.is_empty() {
            return Err(format!(
                "an escape names what the font lacks: {}",
                list(&escaped)
            ));
        }
    }
    let mut problems = Vec::new();
    if check {
        problems.extend(unmet(&needs));
        let root = takumi::measure(page.clone()).map_err(|error| error.to_string())?;
        problems.extend(overflow(&root, surface, !images.is_empty()));
    }
    let render = |page| takumi::render(page).map_err(|error| error.to_string());
    let rgba = over_white(render(page)?.into_raw());
    let mut covered = Vec::new();
    if !empty.is_empty() {
        images.retain(|name, _| !empty.contains_key(name)); // two pages at once need less without them
        images.extend(empty);
        let html = without(html, &needs.missing_characters);
        let bare = over_white(render(parse(&html, &images)?)?.into_raw());
        let (with, _) = rgba.as_chunks::<4>();
        let (bare, _) = bare.as_chunks::<4>();
        covered = with.iter().zip(bare).map(|(a, b)| a != b).collect();
    }
    Ok(Picture {
        rgba,
        covered,
        problems,
    })
}

/// Inter, those that the page names, and the Chinese one where it is needed: a picture without
/// Chinese does not pay for it. What a font lacks comes from the first that has it.
fn fonts(html: &str) -> Result<Fonts, String> {
    let named = THEMES.iter().filter(|theme| html.contains(theme.font));
    let mut fonts = Fonts::default();
    let chinese = html.contains(is_chinese).then_some(CHINESE);
    let files = iter::once(INTER).chain(named.map(|theme| theme.font_file));
    for file in files.chain(chinese) {
        fonts
            .register(FontResource::new(FontSource::from_static(file)))
            .map_err(|error| error.to_string())?;
    }
    Ok(fonts)
}

/// A sign of Chinese writing, or punctuation as wide as one.
fn is_chinese(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{303f}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{323af}')
}

/// Takes out what Takumi draws as empty boxes although `needs` counts it as invisible: rare spaces,
/// the sign that stands for a picture in copied text, and fillers of Hangul and shorthand.
fn without_fillers(html: &str) -> String {
    html.replace(['\u{b}', '\u{85}', '\u{1680}'], " ").replace(
        |c| {
            matches!(
                c,
                '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}' | '\u{fffc}'
            ) || ('\u{1bca0}'..='\u{1bca3}').contains(&c)
        },
        "",
    )
}

/// Takes out characters that would be drawn as empty boxes. A run of them that holds a letter
/// was a word and becomes `…`.
fn without(text: &str, missing: &[char]) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(missing) {
        let (before, run) = rest.split_at(start);
        let end = run.find(|c| !missing.contains(&c)).unwrap_or(run.len());
        let (run, after) = run.split_at(end);
        kept.push_str(before);
        if run.contains(char::is_alphabetic) {
            kept.push('…');
        }
        rest = after;
    }
    kept + rest
}

fn list(characters: &[char]) -> String {
    let characters: Vec<_> = characters
        .iter()
        .map(|c| c.escape_debug().to_string())
        .collect();
    characters.join(" ")
}

/// Takumi names neither a picture missing inside an SVG nor an embedded one that cannot be read.
fn unmet(needs: &RenderNeeds) -> Vec<String> {
    let mut problems = Vec::new();
    if !needs.missing_characters.is_empty() {
        let characters = list(&needs.missing_characters);
        problems.push(format!("no character in the font: {characters}"));
    }
    let pictures = needs.images.iter();
    problems.extend(pictures.map(|name| format!("missing picture: {name}")));
    let fonts = needs.unresolved_families.iter();
    problems.extend(fonts.map(|name| format!("missing font: {name}")));
    let css = needs.ignored_declarations.iter();
    problems.extend(css.map(|css| format!("ignored CSS: {}", css.property)));
    problems
}

fn overflow(root: &MeasuredNode, surface: &Surface, photo: bool) -> impl Iterator<Item = String> {
    ["on the left", "on the right", "at the bottom"]
        .into_iter()
        .zip(overhang(root, surface, photo))
        .filter(|&(_, by)| by > 1.0)
        .map(|(side, by)| format!("runs off the page by {} px {side}", by.round()))
}

/// How far the node and all in it reach over the left, right and bottom edge of the page. The top
/// is left out: with a small line height the box of a text starts above its line. What
/// `overflow: hidden` cuts off counts all the same. On a page with a `photo`, which may be larger than
/// the page, a box with nothing in it does not count: Takumi does not tell which one is the photo.
fn overhang(node: &MeasuredNode, surface: &Surface, photo: bool) -> [f32; 3] {
    if photo && node.runs.is_empty() && node.children.is_empty() {
        return [0.0; 3];
    }
    let [a, b, c, d, left, top] = node.transform;
    let corner = |x: f32, y: f32| {
        let (x, y) = (a * x + c * y + left, b * x + d * y + top);
        [-x, x - surface.width as f32, y - surface.height as f32]
    };
    let over = |x: f32, y: f32, width: f32, height: f32| {
        let (right, bottom) = (x + width, y + height);
        [corner(x, y), corner(right, y), corner(x, bottom)]
            .into_iter()
            .fold(corner(right, bottom), furthest)
    };
    // Takumi does not tell a node's own left and top border and padding, by which its texts are
    // moved. They are not counted, so padding belongs on a wrapper and not beside text.
    let runs = node
        .runs
        .iter()
        .map(|run| over(run.x, run.y, run.width, run.height));
    let children = node
        .children
        .iter()
        .map(|child| overhang(child, surface, photo));
    runs.chain(children)
        .fold(over(0.0, 0.0, node.width, node.height), furthest)
}

fn furthest(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|side| a[side].max(b[side]))
}

fn over_white(mut rgba: Vec<u8>) -> Vec<u8> {
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    for [r, g, b, alpha] in pixels {
        let opacity = u32::from(*alpha);
        for channel in [r, g, b] {
            *channel = ((u32::from(*channel) * opacity + 255 * (255 - opacity)) / 255) as u8;
        }
        *alpha = 255;
    }
    rgba
}
