//! Photos: one photo on the whole panel, and samples that bring theirs.

#[path = "common/pages.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod pages;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use inkberry::plugins::{SIZES, draw_sample, open, sample_request};
use inkberry::themes;
use inkberry_core::data::{Fit, Sample};
use inkberry_core::image::{Palette, Profile};
use inkberry_core::input::FITS;
use inkberry_core::job::Output;
use pages::{samples, summary};
use serde_json::json;
use takumi::prelude::{Bitmap, ImageSource, OutputFormat};

/// Its place in both palettes.
const PAPER: u8 = 1;
const BLACK: [u8; 3] = [0; 3];
/// It lies between the colours of the panel, so it is mixed.
const SAND: [u8; 3] = [190, 130, 70];

fn png((width, height): (u32, u32), [r, g, b]: [u8; 3]) -> Vec<u8> {
    let rgba = [r, g, b, 255].repeat((width * height) as usize);
    let bitmap = Bitmap::from_raw(width, height, rgba).unwrap();
    let mut file = Vec::new();
    takumi::write_image(&bitmap, &mut file, OutputFormat::Png).unwrap();
    file
}

struct Panel {
    width: usize,
    pixels: Vec<u8>,
}

impl Panel {
    /// The inks of these columns and rows.
    fn inks(&self, columns: &[usize], rows: &[usize]) -> Vec<u8> {
        let places = rows
            .iter()
            .flat_map(|y| columns.iter().map(move |x| (x, y)));
        let mut inks: Vec<_> = places
            .map(|(x, y)| self.pixels[y * self.width + x])
            .collect();
        inks.sort_unstable();
        inks.dedup();
        inks
    }

    fn columns(&self) -> Vec<usize> {
        (0..self.width).collect()
    }

    fn rows(&self) -> Vec<usize> {
        (0..self.pixels.len() / self.width).collect()
    }
}

fn draw(sample: &Sample, photo: Option<Vec<u8>>, size: (u32, u32), palette: Palette) -> Panel {
    let mut plugin = open("photos").unwrap();
    if let Some(photo) = photo {
        plugin.pictures = vec![(sample.photo.clone().unwrap(), photo.into())];
    }
    let request = sample_request(&plugin, sample, "calendar", "en", size, palette);
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    let (reply, pixels) = draw_sample(program, &plugin, &request).unwrap();
    assert_eq!(reply.problems, [""; 0]);
    assert_eq!((reply.width, reply.height), size);
    let width = size.0 as usize;
    Panel { width, pixels }
}

/// A photo of one colour, shown as usual or as somebody has chosen.
fn show(photo: (u32, u32), color: [u8; 3], panel: (u32, u32), fit: Option<Fit>) -> Panel {
    let mut sample = samples("photos").swap_remove(0);
    if let Some(fit) = fit {
        let fits = json!({ sample.photo.clone().unwrap(): fit });
        sample.state.insert(FITS.to_owned(), fits);
    }
    draw(&sample, Some(png(photo, color)), panel, Palette::Spectra6)
}

const LANDSCAPE: (u32, u32) = SIZES[0];
const PORTRAIT: (u32, u32) = SIZES[1];

#[test]
fn a_photo_fills_the_panel() {
    for (photo, panel, fit) in [
        ((400, 300), LANDSCAPE, None),
        ((600, 400), LANDSCAPE, None),
        ((640, 360), LANDSCAPE, None),
        ((300, 400), PORTRAIT, None),
        ((300, 300), LANDSCAPE, Some(Fit::Fill)),
    ] {
        let panel = show(photo, BLACK, panel, fit);
        let inks = panel.inks(&panel.columns(), &panel.rows());
        assert_eq!(inks, [0], "{photo:?}");
    }
}

#[test]
fn another_shape_is_shown_whole() {
    let whole = Some(Fit::Whole);
    for (photo, panel, fit, (width, height)) in [
        ((300, 400), LANDSCAPE, None, (360, 480)),
        ((900, 300), LANDSCAPE, None, (800, 267)),
        ((300, 300), LANDSCAPE, None, (480, 480)),
        ((400, 300), PORTRAIT, None, (480, 360)),
        ((600, 400), LANDSCAPE, whole, (720, 480)),
    ] {
        let outside = |length: usize, photo: usize| {
            let margin = (length - photo) / 2;
            let is_far = |place: &usize| *place + 3 < margin || *place > length - margin + 3;
            (0..length).filter(is_far).collect::<Vec<_>>()
        };
        for color in [BLACK, SAND] {
            let panel = show(photo, color, panel, fit);
            let (columns, rows) = (panel.columns(), panel.rows());
            let beside = outside(columns.len(), width);
            let above = outside(rows.len(), height);
            assert!(!beside.is_empty() || !above.is_empty());
            for inks in [panel.inks(&beside, &rows), panel.inks(&columns, &above)] {
                assert!(inks.iter().all(|ink| *ink == PAPER), "{photo:?} {inks:?}");
            }
            if color == BLACK {
                let middle = |length: usize, photo: usize| {
                    let margin = (length - photo) / 2;
                    (margin + 2..length - margin - 2).collect::<Vec<_>>()
                };
                let (inner, across) = (middle(columns.len(), width), middle(rows.len(), height));
                assert_eq!(panel.inks(&inner, &across), [0], "{photo:?}");
            }
        }
    }
}

/// Black in the middle of white, from a quarter to three quarters of its width and height.
fn framed((width, height): (u32, u32)) -> Vec<u8> {
    let is_black = |x: u32, y: u32| {
        (width / 4..width * 3 / 4).contains(&x) && (height / 4..height * 3 / 4).contains(&y)
    };
    let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let rgba = places.flat_map(|(x, y)| {
        if is_black(x, y) {
            [0, 0, 0, 255]
        } else {
            [255; 4]
        }
    });
    let bitmap = Bitmap::from_raw(width, height, rgba.collect()).unwrap();
    let mut file = Vec::new();
    takumi::write_image(&bitmap, &mut file, OutputFormat::Png).unwrap();
    file
}

/// Places that people could choose, as the phone sends them.
const PLACES: [(f64, f64, f64); 9] = [
    (0.5, 0.5, 1.0),
    (0.4567, 0.5432, 1.0),
    (0.5111, 0.4888, 1.3333),
    (0.45, 0.36, 1.3),
    (0.4, 0.6, 1.17),
    (0.0, 1.0, 1.0),
    (0.2, 0.9, 0.95),
    (0.5, 0.5, 0.0001),
    (1.0, 0.3, 77.0),
];

/// Where the black around the `middle` of a line of dots begins and ends. A dot that is grey belongs
/// to both sides.
fn ends(dots: &[f64], middle: f64) -> [f64; 2] {
    let middle = middle as usize;
    let black = |dots: &[f64]| dots.iter().map(|light| 1.0 - light / 255.0).sum::<f64>();
    let (before, after) = dots.split_at(middle);
    [middle as f64 - black(before), middle as f64 + black(after)]
}

#[test]
fn the_photo_lies_where_the_page_shows_it() {
    let photo = (1240, 1608);
    let mut plugin = open("photos").unwrap();
    let mut sample = samples("photos").swap_remove(0);
    let name = sample.photo.clone().unwrap();
    plugin.pictures = vec![(name.clone(), framed(photo).into())];
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    for panel in [LANDSCAPE, PORTRAIT] {
        for (x, y, size) in PLACES {
            let fit = Fit::Hand { x, y, size };
            let fits = json!({ name.clone(): fit });
            sample.state.insert(FITS.to_owned(), fits);
            let palette = Palette::Spectra6;
            let mut request = sample_request(&plugin, &sample, "calendar", "en", panel, palette);
            request.output = Output::Rgba;
            let (reply, rgba) = draw_sample(program, &plugin, &request).unwrap();
            assert_eq!(reply.problems, [""; 0]);

            // The mean of a line in the part that is black from end to end.
            let frame = fit.frame(photo, panel);
            let edges = |start: f64, length: f64, panel: u32| {
                [0.25, 0.75].map(|part| (start + part * length).clamp(0.0, f64::from(panel)))
            };
            let across = edges(frame.left, frame.width, panel.0);
            let down = edges(frame.top, frame.height, panel.1);
            let inner = |[start, end]: [f64; 2]| start.ceil() as usize + 3..end as usize - 3;
            let light = |x: usize, y: usize| f64::from(rgba[4 * (y * panel.0 as usize + x)]);
            let mean = |lights: Vec<f64>| lights.iter().sum::<f64>() / lights.len() as f64;
            let columns = (0..panel.0 as usize)
                .map(|x| mean(inner(down).map(|y| light(x, y)).collect()))
                .collect::<Vec<_>>();
            let rows = (0..panel.1 as usize)
                .map(|y| mean(inner(across).map(|x| light(x, y)).collect()))
                .collect::<Vec<_>>();
            let middle = |[start, end]: [f64; 2]| (start + end) / 2.0;
            let found = [ends(&columns, middle(across)), ends(&rows, middle(down))];
            for (found, expected) in found.concat().iter().zip([across, down].concat()) {
                let away = (found - expected).abs();
                assert!(
                    away <= 0.5,
                    "{panel:?}, {fit:?}: {found:.2} for {expected:.2}"
                );
            }
        }
    }
}

#[cfg(feature = "scripts")]
#[test]
fn the_page_and_the_program_count_the_same() {
    use rquickjs::{CatchResultExt, Context, Runtime};

    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/pages/js/place.js");
    let script = fs::read_to_string(script).unwrap();
    let (sums, _) = script.split_once("\n(() => {").unwrap(); // the rest needs a page
    let photos = [
        (1242, 1608),
        (1600, 1200),
        (1250, 1000),
        (1249, 1000),
        (2000, 600),
        (800, 481),
        (300, 200),
        (1, 8192),
    ];
    let mut asked = Vec::new();
    let mut expected = Vec::new();
    for photo in photos {
        for panel in [LANDSCAPE, PORTRAIT] {
            let ways = [
                ("auto", Fit::usual(photo, panel)),
                ("whole", Fit::Whole),
                ("fill", Fit::Fill),
            ];
            for (way, fit) in ways {
                asked.push(json!({ "photo": photo, "panel": panel, "way": way }));
                expected.push(fit.frame(photo, panel));
            }
            for (x, y, size) in PLACES {
                let place = json!({ "x": x, "y": y, "size": size });
                asked.push(json!({ "photo": photo, "panel": panel, "place": place }));
                expected.push(Fit::Hand { x, y, size }.frame(photo, panel));
            }
        }
    }
    let source = format!(
        "{sums}\nJSON.stringify({}.map(({{ photo: [w, h], panel, way, place }}) => {{\
            const its = placing(w, h, ...panel);\
            const [left, top, k] = its.lies(way ? its.ways[way] : its.near(place));\
            return [left, top, w * k, h * k];\
        }}))",
        json!(asked)
    );
    let context = Context::full(&Runtime::new().unwrap()).unwrap();
    let found: String = context.with(|ctx| {
        let found = ctx.eval(source).catch(&ctx);
        found.unwrap_or_else(|error| panic!("{error}"))
    });
    let found: Vec<[f64; 4]> = serde_json::from_str(&found).unwrap();
    assert_eq!(found.len(), expected.len());
    for ((asked, found), frame) in asked.iter().zip(found).zip(expected) {
        let frame = [frame.left, frame.top, frame.width, frame.height];
        let is_same = found.iter().zip(frame).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(is_same, "{asked}: {found:?}, not {frame:?}");
    }
}

#[cfg(feature = "scripts")]
#[test]
fn a_step_never_skips_a_full_panel() {
    use rquickjs::{Context, Runtime};

    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/pages/js/place.js");
    let script = fs::read_to_string(script).unwrap();
    let (sums, _) = script.split_once("\n(() => {").unwrap();
    let context = Context::full(&Runtime::new().unwrap()).unwrap();
    for (size, by, expected) in [
        (0.95, 1.1, 1.0),
        (1.05, 0.9091, 1.0),
        (1.0, 1.1, 1.1),
        (1.0, 0.9091, 0.9091),
        (0.8, 1.1, 0.88),
        (1.5, 0.9091, 1.36365),
    ] {
        let source = format!("{sums}\nplacing(1600, 900, 800, 480).step({size}, {by})");
        let found: f64 = context.with(|ctx| ctx.eval(source).unwrap());
        assert!((found - expected).abs() < 1e-9, "{size} * {by}: {found}");
    }
}

#[test]
fn no_line_of_labels() {
    let plugin = open("photos").unwrap();
    let sample = &samples("photos")[0];
    let request = sample_request(&plugin, sample, "board", "ru", LANDSCAPE, Palette::Mono);
    assert_eq!(request.line, []);
    let panel = show((400, 300), BLACK, LANDSCAPE, None);
    let lowest = *panel.rows().last().unwrap();
    assert_eq!(panel.inks(&panel.columns(), &[lowest]), [0]);
}

#[test]
fn the_paper_is_never_mixed() {
    let mut upright = samples("photos").swap_remove(1);
    for profile in Profile::NAMES {
        upright
            .settings
            .insert("profile".to_owned(), json!(profile));
        for palette in [Palette::Spectra6, Palette::Mono] {
            let panel = draw(&upright, None, LANDSCAPE, palette);
            let last = panel.width - 1;
            let inks = panel.inks(&[0, 1, last - 1, last], &panel.rows());
            assert_eq!(inks, [PAPER], "{profile} {palette:?}");
            let middle = panel.inks(&panel.columns(), &panel.rows());
            assert!(middle.len() >= 2, "there is a photo");
        }
    }
}

#[test]
fn each_profile_is_another_picture() {
    let mut wide = samples("photos").swap_remove(0);
    let usual = draw(&wide, None, LANDSCAPE, Palette::Spectra6).pixels;
    let pictures = Profile::NAMES.map(|profile| {
        wide.settings.insert("profile".to_owned(), json!(profile));
        draw(&wide, None, LANDSCAPE, Palette::Spectra6).pixels
    });
    let different: HashSet<_> = pictures.iter().collect();
    assert_eq!(different.len(), 4);
    assert!(usual == pictures[0], "smooth is the default");
}

#[test]
fn every_theme_shows_the_photo_alone() {
    let plugin = open("photos").unwrap();
    let sample = &samples("photos")[0];
    let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
    let pictures = themes::names().into_iter().map(|theme| {
        let palette = Palette::Spectra6;
        let request = sample_request(&plugin, sample, theme, "en", LANDSCAPE, palette);
        draw_sample(program, &plugin, &request).unwrap().1
    });
    let pictures: Vec<_> = pictures.collect();
    assert!(pictures.windows(2).all(|two| two[0] == two[1]));
}

#[test]
fn home_counts_them() {
    let mut sample = samples("photos").swap_remove(0);
    assert_eq!(summary("photos", &sample, "en"), ["", ""], "there are none");
    let facts = |count| {
        json!({
            "name": "a", "number": 1, "count": count, "width": 4, "height": 3, "fit": "fill"
        })
    };
    for (count, en) in [(1, "photo"), (24, "photos")] {
        sample.data.insert("photos".to_owned(), facts(count));
        let number = count.to_string();
        assert_eq!(summary("photos", &sample, "en"), [&*number, en]);
        assert_eq!(summary("photos", &sample, "ru"), [&*number, "фото"]);
    }
}

/// A copy of Photos called `mine`.
fn mine(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("photos-plugin-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    let mine = folder.join("mine");
    let photos = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../plugins/photos"));
    for part in ["", "locales", "samples"] {
        fs::create_dir_all(mine.join(part)).unwrap();
        for file in fs::read_dir(photos.join(part)).unwrap() {
            let file = file.unwrap().path();
            if file.is_file() {
                fs::copy(&file, mine.join(part).join(file.file_name().unwrap())).unwrap();
            }
        }
    }
    let manifest = fs::read_to_string(mine.join("plugin.toml")).unwrap();
    let manifest = manifest.replace("id = \"photos\"", "id = \"mine\"");
    fs::write(mine.join("plugin.toml"), manifest).unwrap();
    mine
}

fn run(args: &[&str]) -> process::Output {
    Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_sample_brings_its_photo() {
    let good = mine("good");
    let name = good.to_str().unwrap();
    let checked = run(&["check", name]);
    let said = String::from_utf8_lossy(&checked.stdout);
    assert!(checked.status.success(), "{said}");
    let out = good.join("out");
    let rendered = run(&["render", name, "--out", out.to_str().unwrap()]);
    assert_eq!(String::from_utf8_lossy(&rendered.stderr), "");
    let picture = |sample| {
        fs::read(out.join(format!("mine-{sample}-calendar-800x480-color-en.png"))).unwrap()
    };
    assert!(picture("wide") != picture("upright"));
    // Photos have the inks of the panel, so that one can judge them.
    let Ok(ImageSource::Bitmap(wide)) = ImageSource::from_bytes(&picture("wide")) else {
        panic!("no picture")
    };
    let (pixels, _) = wide.data().as_chunks::<4>();
    let blue = |color| pixels.contains(&color);
    assert!(blue([0x28, 0x5f, 0xb9, 255]) && !blue([0, 0, 255, 255]));

    type Damage = fn(&Path);
    let cases: [(&str, Damage, &str); 7] = [
        (
            "outside",
            |samples| name_photo(samples, "../wide.png"),
            "../wide.png",
        ),
        (
            "absolute",
            |samples| name_photo(samples, "/wide.png"),
            "/wide.png",
        ),
        (
            "gone",
            |samples| name_photo(samples, "lost.png"),
            "lost.png",
        ),
        (
            "large",
            |samples| {
                let mut file = fs::read(samples.join("wide.png")).unwrap();
                file.resize(2 << 20, 0);
                fs::write(samples.join("wide.png"), file).unwrap();
            },
            "wide.png",
        ),
        (
            "text",
            |samples| fs::write(samples.join("wide.png"), "no picture").unwrap(),
            "wide.png",
        ),
        (
            "empty",
            |samples| {
                let mut file = fs::read(samples.join("wide.png")).unwrap();
                file[16..24].fill(0); // width and height
                fs::write(samples.join("wide.png"), file).unwrap();
            },
            "wide.png: not a PNG",
        ),
        (
            "folder",
            |samples| {
                fs::remove_file(samples.join("wide.png")).unwrap();
                fs::create_dir(samples.join("wide.png")).unwrap();
            },
            "wide.png",
        ),
    ];
    for (test, damage, file) in cases {
        let mine = mine(test);
        let samples = mine.join("samples");
        // It is there, so only the rule keeps it out.
        fs::copy(samples.join("wide.png"), mine.join("wide.png")).unwrap();
        damage(&samples);
        let checked = run(&["check", mine.to_str().unwrap()]);
        let said = String::from_utf8_lossy(&checked.stdout);
        assert_eq!(checked.status.code(), Some(1), "{test}");
        assert!(said.contains(file), "{test}: {said}");
    }
}

fn name_photo(samples: &Path, name: &str) {
    let sample = samples.join("wide.json");
    let text = fs::read_to_string(&sample).unwrap();
    let text = text.replace("wide.png", name);
    fs::write(&sample, text).unwrap();
}
