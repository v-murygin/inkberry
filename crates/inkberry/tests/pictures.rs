//! Compares pictures of every built-in plugin, of Home, the notices and all parts with the references in `tests/pictures/`, before
//! their colours are reduced: dithering would turn a slight difference into many.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use inkberry::display::png;
use inkberry::plugins::{
    SIZES, built_in, draw_sample, open, own, read as read_plugin, sample_requests,
};
use inkberry::web::live::soften;
use inkberry_core::image::{Look, Palette, Profile, dither, dither_photo};
use inkberry_core::job::{JobRequest, Output};
use inkberry_core::panel::known;
use takumi::prelude::{Bitmap, ImageSource, OutputFormat};

const REFERENCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/pictures");
/// Shows every part of the themes.
const PARTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts");
/// Holds the new pictures that differ from their references.
const DIFFERENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures");
/// What the README shows.
const FRONT_PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/images");
/// The files there, each with the reference that it is made from. The first one hangs on a wall.
const SHOWN: [(&str, &str); 8] = [
    (
        "today.png",
        "today-morning-calendar-800x480-color-en-today.png",
    ),
    (
        "evening.png",
        "today-evening-colour-800x480-color-en-today.png",
    ),
    (
        "weather.png",
        "weather-berlin-board-800x480-color-en-hours.png",
    ),
    (
        "calendar.png",
        "calendar-agenda-calendar-800x480-color-en.png",
    ),
    ("month.png", "calendar-month-colour-800x480-color-en.png"),
    ("tasks.png", "tasks-home-colour-800x480-color-en.png"),
    ("note.png", "note-short-board-800x480-color-en.png"),
    ("photo.png", "photos-wide-calendar-800x480-color-en.png"),
];
/// A shade of a channel may differ by this much, and so many pixels by more.
const SHADE: u8 = 16;
const PIXELS: usize = 20;

/// The number of pixels that differ by more than a shade, or none if the sizes differ.
fn different(a: &Bitmap, b: &Bitmap) -> Option<usize> {
    if (a.width(), a.height()) != (b.width(), b.height()) {
        return None;
    }
    let (a, _) = a.as_raw().as_chunks::<4>();
    let (b, _) = b.as_raw().as_chunks::<4>();
    let differ = |(a, b): &(&[u8; 4], &[u8; 4])| (0..4).any(|i| a[i].abs_diff(b[i]) > SHADE);
    Some(a.iter().zip(b).filter(differ).count())
}

/// The pictures to compare, each with the name of its file. The largest size is only rendered. Each language has one
/// palette: a mistake that needs a certain pair of them is rare, and `check` draws all. English and Russian have
/// every sample, the other languages two pictures with most of their words. `letters` shows the letters of all.
/// Photos have no words, and before their colours are reduced both palettes have the same.
fn requests() -> Vec<(String, JobRequest)> {
    let mut plugins = [built_in(), own()].concat();
    plugins.push(read_plugin(Path::new(PARTS)).unwrap());
    let requests = plugins
        .iter()
        .flat_map(|p| sample_requests(p, &p.looks()).unwrap());
    let is_compared = |name: &str, request: &JobRequest| {
        let (surface, lang) = (request.surface, request.locale.lang.as_str());
        let palette = match lang {
            "en" => Palette::Spectra6,
            _ => Palette::Mono,
        };
        let is_enough = || {
            name.starts_with("home-day-board-800x480-")
                || name.starts_with("today-morning-calendar-480x800-")
                    && name.ends_with("-today.png")
        };
        (surface.width, surface.height) != SIZES[2]
            && surface.palette == palette
            && !(name.starts_with("photos-") && palette == Palette::Mono)
            && (matches!(lang, "en" | "ru") || is_enough())
    };
    let mut requests: Vec<_> = requests.filter(|(name, r)| is_compared(name, r)).collect();
    requests.extend(letters());
    for (_, request) in &mut requests {
        request.output = Output::Rgba;
    }
    requests
}

/// The special letters and signs of every language with its longest day, in each theme.
fn letters() -> Vec<(String, JobRequest)> {
    let lines = [
        ("en", "Wednesday 30 December, “it’s”"),
        ("de", "Mittwoch, 30. Dezember, „Äpfel, Öl, Übergrößen“"),
        ("es", "Miércoles, 30 de diciembre, ¿qué? ¡Señor! «pingüino»"),
        (
            "fr",
            "Mercredi 30 décembre, « où ? » Çà, œuf, île, forêt, Noël",
        ),
        ("it", "Mercoledì 30 dicembre, «perché, più, è, città, però»"),
        ("nl", "Woensdag 30 december, ‘één’, ideeën, coördinatie"),
        ("pl", "Poniedziałek, 30 grudnia, „żółć, gęślą, jaźń, ŁÓDŹ”"),
        (
            "pt-BR",
            "Segunda-feira, 30 de março, “não, avó, três, à, ações”",
        ),
        ("ru", "Понедельник, 30 декабря, «ёж, съезд, Щёлково»"),
        ("tr", "30 Ağustos Çarşamba, “ılık, İstanbul, ŞIK, göğüs”"),
        ("zh-Hans", "2026年12月30日星期三，“天气：小雨”。《你好！》"),
    ];
    let line = |(lang, text)| format!("<p lang=\"{lang}\">{text}</p>");
    let template = format!(
        "<!doctype html><html><head><style>{{% include \"parts.css\" %}}\
         p {{ margin: .4rem 2rem 0; font-size: 2.6rem; }}</style></head><body>{}</body></html>",
        lines.map(line).concat()
    );
    let parts = read_plugin(Path::new(PARTS)).unwrap();
    let all = sample_requests(&parts, &parts.looks()).unwrap();
    let mut made = BTreeSet::new();
    let of_theme = |(_, mut request): (String, JobRequest)| {
        let size = (request.surface.width, request.surface.height);
        if size != SIZES[0] || !made.insert(request.theme.clone()) {
            return None;
        }
        request.surface.palette = Palette::Mono;
        request.plugin.template.clone_from(&template);
        Some((format!("letters-{}.png", request.theme), request))
    };
    all.into_iter().filter_map(of_theme).collect()
}

/// None if there is nothing to show.
fn draw(request: &JobRequest) -> Result<Option<Bitmap>, String> {
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    let photos = open("photos").unwrap(); // the only plugin whose samples bring a picture
    let drawn = draw_sample(program, &photos, request);
    let (reply, rgba) = drawn.map_err(|error| error.to_string())?;
    if rgba.is_empty() {
        return Ok(None);
    }
    Ok(Bitmap::from_raw(reply.width, reply.height, rgba))
}

fn read(path: &Path) -> Result<Bitmap, String> {
    let png = fs::read(path).map_err(|error| format!("no reference: {error}"))?;
    match ImageSource::from_bytes(&png) {
        Ok(ImageSource::Bitmap(picture)) => {
            let rgba = picture.data().to_vec();
            Ok(Bitmap::from_raw(picture.width(), picture.height(), rgba).unwrap())
        }
        _ => Err("the reference is no picture".to_owned()),
    }
}

fn write(folder: &str, file: &str, picture: &Bitmap) {
    let mut png = Vec::new();
    takumi::write_image(picture, &mut png, OutputFormat::Png).unwrap();
    fs::create_dir_all(folder).unwrap();
    fs::write(Path::new(folder).join(file), png).unwrap();
}

fn compare(file: &str, picture: &Bitmap) -> Result<(), String> {
    let difference = match read(&Path::new(REFERENCES).join(file)) {
        Ok(reference) => match different(picture, &reference) {
            Some(count) if count <= PIXELS => return Ok(()),
            Some(count) => format!("{count} pixels differ"),
            None => "the size differs".to_owned(),
        },
        Err(error) => error,
    };
    write(DIFFERENT, file, picture);
    Err(difference)
}

/// The references that no plugin makes any more, or that now have nothing to show.
fn others(made: &BTreeSet<&str>) -> Vec<String> {
    let files = fs::read_dir(REFERENCES).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.filter(|name| !made.contains(name.as_str())).collect()
}

/// A picture as the panel shows it, in softened colours.
fn on_panel(file: &str) -> Bitmap {
    let picture = read(&Path::new(REFERENCES).join(file)).unwrap();
    let (palette, width) = (Palette::Spectra6, picture.width());
    let frame = if file.starts_with("photos-") {
        let look = Look::new(palette, known()[0].colors(), Profile::default());
        dither_photo(picture.as_raw(), width, palette, &look)
    } else {
        dither(picture.as_raw(), width, palette)
    };
    let mut png = png(&frame);
    soften(&mut png, palette);
    let Ok(ImageSource::Bitmap(soft)) = ImageSource::from_bytes(&png) else {
        panic!("no picture")
    };
    Bitmap::from_raw(width, picture.height(), soft.data().to_vec()).unwrap()
}

/// In a frame on a wall, in twice the size, so that it stays sharp on a fine display.
fn on_wall(picture: &Bitmap) -> Bitmap {
    const WALL: [f32; 3] = [188.0, 203.0, 207.0];
    const FRAME: [f32; 3] = [28.0, 33.0, 36.0];
    const MAT: [f32; 3] = [246.0, 246.0, 243.0];
    /// The widths of the mat, of the frame and of the wall around it.
    const WIDTHS: [f32; 3] = [30.0, 18.0, 74.0];

    let (across, down) = (picture.width() as f32, picture.height() as f32);
    let [mat, frame, wall] = WIDTHS;
    let margin = mat + frame + wall;
    let width = (2.0 * (across + 2.0 * margin)) as u32;
    let height = (2.0 * (down + 2.0 * margin)) as u32;
    let (pixels, _) = picture.as_raw().as_chunks::<4>();
    let mix = |a: [f32; 3], b: [f32; 3], part: f32| -> [f32; 3] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
    };
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (x, y) = (x as f32 / 2.0 - margin, y as f32 / 2.0 - margin);
            // How far a point is outside of the picture, from the nearest edge.
            let outside = |x: f32, y: f32| {
                let (x, y) = ((-x).max(x + 0.5 - across), (-y).max(y + 0.5 - down));
                x.max(0.0).hypot(y.max(0.0))
            };
            let edge = (-x).max(x + 0.5 - across).max(-y).max(y + 0.5 - down);
            let color = if edge <= 0.0 {
                let [r, g, b, _] = pixels[y as usize * across as usize + x as usize];
                [r, g, b].map(f32::from)
            } else if edge <= mat {
                // The frame throws a thin shadow on it from above.
                let from_top = y + mat;
                mix(MAT, FRAME, 0.22 * (1.0 - from_top / 7.0).clamp(0.0, 1.0))
            } else if edge <= mat + frame {
                // The upper side catches the light; its ends are cut at 45 degrees.
                let lit = if -y >= edge { 0.09 } else { 0.0 };
                mix(FRAME, [255.0; 3], lit)
            } else {
                let far = outside(x - 5.0, y - 16.0) - (mat + frame - 34.0);
                let soft = (1.0 - far / 84.0).clamp(0.0, 1.0);
                mix(WALL, FRAME, 0.62 * soft * soft * (3.0 - 2.0 * soft) * soft)
            };
            rgba.extend(color.map(|shade| shade.round() as u8));
            rgba.push(255);
        }
    }
    Bitmap::from_raw(width, height, rgba).unwrap()
}

/// What `SHOWN` names.
fn front_page() -> Vec<(&'static str, Bitmap)> {
    let all = SHOWN.iter().map(|(file, reference)| {
        let picture = on_panel(reference);
        (
            *file,
            if *file == SHOWN[0].0 {
                on_wall(&picture)
            } else {
                picture
            },
        )
    });
    all.collect()
}

fn write_front_page() {
    for (file, picture) in front_page() {
        write(FRONT_PAGE, file, &picture);
    }
}

/// They come from the references alone, so `INKBERRY_PICTURES=readme` makes them on any computer.
/// In the mode `update` the other test makes them, after the references.
#[test]
fn the_pictures_of_the_readme_are_current() {
    match std::env::var("INKBERRY_PICTURES").as_deref() {
        Ok("update") => return,
        Ok("readme") => write_front_page(),
        _ => {}
    }
    for (file, picture) in front_page() {
        let old = read(&Path::new(FRONT_PAGE).join(file));
        let same = old.is_ok_and(|old| different(&old, &picture) == Some(0));
        assert!(same, "docs/images/{file} is old: run tools/pictures update");
    }
}

fn picture(width: u32, height: u32, grey: impl Fn(u32, u32) -> u8) -> Bitmap {
    let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let rgba = places.flat_map(|(x, y)| {
        let grey = grey(x, y);
        [grey, grey, grey, 255]
    });
    Bitmap::from_raw(width, height, rgba.collect()).unwrap()
}

#[test]
fn comparison_forgives_shades_but_not_shapes() {
    let white = picture(10, 20, |_, _| 255);
    assert_eq!(different(&white, &picture(10, 20, |_, _| 239)), Some(0));
    assert_eq!(different(&white, &picture(10, 20, |_, _| 238)), Some(200));
    assert_eq!(different(&white, &picture(20, 10, |_, _| 255)), None);
    let square = picture(10, 20, |x, y| if x < 5 && y < 5 { 0 } else { 255 });
    assert_eq!(different(&white, &square), Some(25));
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "the references are made on Linux: run tools/pictures check"
)]
fn pictures_match_their_references() {
    let _ = fs::remove_dir_all(DIFFERENT); // an error means that there was none
    let update = std::env::var("INKBERRY_PICTURES").is_ok_and(|value| value == "update");
    let requests = requests();
    let mut made = BTreeSet::new();
    let mut failures = Vec::new();
    for (file, request) in &requests {
        let result = draw(request).and_then(|picture| {
            let Some(picture) = picture else {
                return Ok(());
            };
            made.insert(file.as_str());
            if update {
                write(REFERENCES, file, &picture);
                return Ok(());
            }
            compare(file, &picture)
        });
        if let Err(error) = result {
            made.insert(file);
            failures.push(format!("{file}: {error}"));
        }
    }
    let others = others(&made);
    if !update {
        let gone = |file| format!("{file}: no picture for this reference");
        failures.extend(others.iter().map(gone));
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    if update {
        for file in others {
            fs::remove_file(Path::new(REFERENCES).join(file)).unwrap();
        }
        write_front_page();
    }
}
