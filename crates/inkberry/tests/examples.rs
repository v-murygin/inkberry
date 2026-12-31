//! The plugins in `examples/`, which others install by a link to this repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use inkberry::check::{check, for_others};
use inkberry::job::template::fill;
use inkberry::plugins::{Plugin, draw_sample, read, sample_requests};
use inkberry_core::image::Palette;
use inkberry_core::job::Output;
use inkberry_core::rights::Rights;
use serde_json::Value;

fn examples() -> Vec<PathBuf> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let entries = fs::read_dir(folder).unwrap();
    let folders = entries.map(|entry| entry.unwrap().path());
    let folders: Vec<_> = folders.filter(|path| path.is_dir()).collect();
    assert_eq!(folders.len(), 6);
    folders
}

/// Each on a thread of its own, because drawing takes long.
fn side_by_side(test: impl Fn(&Path, &Plugin) + Sync) {
    thread::scope(|scope| {
        for folder in examples() {
            let test = &test;
            scope.spawn(move || test(&folder, &read(&folder).unwrap()));
        }
    });
}

#[test]
fn the_examples_pass_check() {
    side_by_side(|folder, plugin| {
        assert_eq!(folder.file_name().unwrap(), &*plugin.manifest.id);
        let verdict = check(Path::new(env!("CARGO_BIN_EXE_inkberry")), plugin, true);
        assert_eq!((verdict.problems, verdict.hints), (vec![], vec![]));
        assert_eq!(for_others(plugin, folder), []);
        if plugin.manifest.id == "launches" {
            let next = &verdict.home[0];
            assert_eq!((&*next.sample, &*next.lang), ("day", "en"));
            assert_eq!(next.lines, ["4 Jan", "Falcon 9 Block 5 | USSF-494"]);
        }
    });
}

/// Chinese signs are taller than digits.
#[test]
fn large_letters_stay_below_the_header() {
    side_by_side(|_, plugin| {
        let mut wrong = Vec::new();
        for (name, mut request) in sample_requests(plugin, &plugin.looks()).unwrap() {
            let surface = request.surface;
            if surface.width == 1600 || surface.palette == Palette::Mono {
                continue;
            }
            // A page without a header, such as one that is a picture, has nothing to stay below.
            let page = fill(&request, &Value::Null).unwrap().html;
            if !page.contains("<header") {
                continue;
            }
            request.output = Output::Rgba;
            let program = Path::new(env!("CARGO_BIN_EXE_inkberry"));
            let (_, rgba) = draw_sample(program, plugin, &request).unwrap();
            // The header ends at 50, with a line in one of the looks.
            let row = surface.width as usize * 4;
            let mut rows = rgba.chunks(row).skip(48).take(8);
            if !rows.all(|row| row.chunks(4).all(|pixel| pixel == &row[..4])) {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    });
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
fn they_say_what_they_ask() {
    for folder in examples() {
        let readme = fs::read_to_string(folder.join("README.md")).unwrap();
        let rights = Rights::of(&read(&folder).unwrap().manifest);
        for asks in &rights.home {
            // An address that a person types, and nothing that an example has written out.
            let typed = asks.host_from.as_ref().map(|key| format!("{{{{{key}}}}}"));
            assert!(
                asks.by_script && typed.as_ref() == Some(&asks.whom),
                "an example knows nobody's devices: {asks:?}"
            );
            assert!(readme.contains("the address that you type"), "{asks:?}");
        }
        for site in &rights.sites {
            assert!(readme.contains(&format!("`{}`", site.whom)), "{site:?}");
        }
        let nobody = rights.sites.is_empty() && rights.home.is_empty();
        assert_eq!(readme.contains("It asks nobody."), nobody);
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
