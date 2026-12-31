//! The plugins in `examples/`, which others install by a link to this repository.

use std::fs;
use std::path::{Path, PathBuf};

use inkberry::check::{check, for_others};
use inkberry::job::template::fill;
use inkberry::plugins::{draw_sample, read, sample_requests};
use inkberry_core::image::Palette;
use inkberry_core::job::Output;
use inkberry_core::rights::Rights;
use serde_json::Value;

fn examples() -> Vec<PathBuf> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let entries = fs::read_dir(folder).unwrap();
    let folders = entries.map(|entry| entry.unwrap().path());
    let folders: Vec<_> = folders.filter(|path| path.is_dir()).collect();
    assert_eq!(folders.len(), 2);
    folders
}

#[test]
fn the_examples_pass_check() {
    for folder in examples() {
        let plugin = read(&folder).unwrap();
        assert_eq!(folder.file_name().unwrap(), &*plugin.manifest.id);
        let verdict = check(Path::new(env!("CARGO_BIN_EXE_inkberry")), &plugin, true);
        assert_eq!((verdict.problems, verdict.hints), (vec![], vec![]));
        assert_eq!(for_others(&plugin, &folder), []);
    }
}

/// Chinese signs are taller than digits.
#[test]
fn large_letters_stay_below_the_header() {
    let mut wrong = Vec::new();
    for folder in examples() {
        let plugin = read(&folder).unwrap();
        for (name, mut request) in sample_requests(&plugin, &plugin.looks()).unwrap() {
            let surface = request.surface;
            if surface.width == 1600 || surface.palette == Palette::Mono {
                continue;
            }
            request.output = Output::Rgba;
            let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
            let (_, rgba) = draw_sample(program, &plugin, &request).unwrap();
            // The header ends at 50, with a line in one of the looks.
            let row = surface.width as usize * 4;
            let mut rows = rgba.chunks(row).skip(48).take(8);
            if !rows.all(|row| row.chunks(4).all(|pixel| pixel == &row[..4])) {
                wrong.push(name);
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn the_year_stands_where_the_language_has_it() {
    let countdown = examples()
        .into_iter()
        .find(|folder| folder.ends_with("countdown"));
    let plugin = read(&countdown.unwrap()).unwrap();
    for (name, request) in sample_requests(&plugin, &plugin.looks()).unwrap() {
        if name.starts_with("countdown-day-") && name.contains("-zh-Hans") {
            let page = fill(&request, &Value::Null).unwrap().html;
            assert!(page.contains("2027年6月19日"), "{name}");
        }
    }
}

#[test]
fn home_names_the_next_launch() {
    let mut examples = examples().into_iter();
    let launches = examples.find(|folder| folder.ends_with("launches"));
    let plugin = read(&launches.unwrap()).unwrap();
    let verdict = check(Path::new(env!("CARGO_BIN_EXE_inkberry")), &plugin, true);
    let [first, ..] = &verdict.home[..] else {
        panic!("{verdict:?}");
    };
    assert_eq!((&*first.sample, &*first.lang), ("day", "en"));
    assert_eq!(first.lines, ["4 Jan", "Falcon 9 Block 5 | USSF-494"]);
}

#[test]
fn they_say_what_they_ask() {
    for folder in examples() {
        let readme = fs::read_to_string(folder.join("README.md")).unwrap();
        let rights = Rights::of(&read(&folder).unwrap().manifest);
        assert_eq!(rights.home, [], "an example knows nobody's devices");
        for site in &rights.sites {
            assert!(readme.contains(&format!("`{}`", site.whom)), "{site:?}");
        }
        assert_eq!(readme.contains("It asks nobody."), rights.sites.is_empty());
    }
}

#[test]
fn they_are_small() {
    fn size(path: &Path) -> u64 {
        match path.is_dir() {
            true => fs::read_dir(path)
                .unwrap()
                .map(|entry| size(&entry.unwrap().path()))
                .sum(),
            false => path.metadata().unwrap().len(),
        }
    }
    for folder in examples() {
        assert!(size(&folder) <= 100 << 10, "{}", folder.display());
    }
}
