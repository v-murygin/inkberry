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
use inkberry_core::image::{Look, Palette, Profile, dither_photo};
use inkberry_core::job::{JobRequest, Output};
use inkberry_core::panel::known;
use takumi::prelude::{Bitmap, ImageSource, OutputFormat};

const REFERENCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/pictures");
/// Shows every part of the themes.
const PARTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts");
/// Holds the new pictures that differ from their references.
const DIFFERENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/pictures");
/// What the README shows.
const FRONT_PAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plugins.png");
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

/// A photo as the panel shows it.
fn reduced(photo: &Bitmap) -> Bitmap {
    let (palette, width) = (Palette::Spectra6, photo.width());
    let look = Look::new(palette, known()[0].colors(), Profile::default());
    let mut png = png(&dither_photo(photo.as_raw(), width, palette, &look));
    soften(&mut png, palette);
    let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(&png) else {
        panic!("no picture")
    };
    Bitmap::from_raw(width, photo.height(), picture.data().to_vec()).unwrap()
}

/// The samples of the built-in plugins, except the empty list, each in its first view: lying, and
/// below it upright, at half size. The looks take turns.
fn front_page() -> Bitmap {
    const COLUMNS: usize = 5;
    const GAP: usize = 24;
    const BOTH: usize = 240 + GAP + 400;
    const WALL: [u8; 4] = [0xbc, 0xcb, 0xcf, 255];

    let requests = requests();
    let mut columns = Vec::new();
    for plugin in built_in() {
        let samples = plugin.samples.iter();
        for (sample, _) in samples.filter(|(sample, _)| sample != "empty") {
            let looks = plugin.looks();
            let look = looks[columns.len() % looks.len()];
            let start = format!("{}-{sample}-{look}", plugin.manifest.id);
            columns.push(["800x480", "480x800"].map(|size| {
                let start = format!("{start}-{size}-color-en");
                let (file, _) = requests
                    .iter()
                    .find(|(f, _)| f.starts_with(&start))
                    .unwrap();
                let picture = read(&Path::new(REFERENCES).join(file)).unwrap();
                match plugin.manifest.id.as_str() {
                    "photos" => reduced(&picture),
                    _ => picture,
                }
            }));
        }
    }

    let width = GAP + COLUMNS * (400 + GAP);
    let height = GAP + columns.len().div_ceil(COLUMNS) * (BOTH + GAP);
    let mut sheet = vec![WALL; width * height];
    for (i, [lying, upright]) in columns.iter().enumerate() {
        let left = GAP + i % COLUMNS * (400 + GAP);
        let top = GAP + i / COLUMNS * (BOTH + GAP);
        for (picture, left, top) in [(lying, left, top), (upright, left + 80, top + 240 + GAP)] {
            let from = picture.width() as usize;
            let (pixels, _) = picture.as_raw().as_chunks::<4>();
            for y in 0..picture.height() as usize / 2 {
                for x in 0..from / 2 {
                    let first = 2 * y * from + 2 * x;
                    let four = [first, first + 1, first + from, first + from + 1];
                    let sum = |shade| {
                        four.iter()
                            .map(|&i| u16::from(pixels[i][shade]))
                            .sum::<u16>()
                    };
                    sheet[(top + y) * width + left + x] =
                        std::array::from_fn(|shade| (sum(shade) / 4) as u8);
                }
            }
        }
    }
    Bitmap::from_raw(width as u32, height as u32, sheet.concat()).unwrap()
}

/// In the mode `update` the other test makes it, after the references.
#[test]
fn the_picture_of_the_readme_is_current() {
    if std::env::var("INKBERRY_PICTURES").is_ok_and(|value| value == "update") {
        return;
    }
    let same =
        read(Path::new(FRONT_PAGE)).is_ok_and(|old| different(&old, &front_page()) == Some(0));
    assert!(same, "docs/plugins.png is old: run tools/pictures update");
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
        write(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs"),
            "plugins.png",
            &front_page(),
        );
    }
}
