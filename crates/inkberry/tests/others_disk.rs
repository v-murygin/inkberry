//! Plugins by other people on the memory card. What the keeper does with them is tested beside it.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use inkberry::new::create;
use inkberry::others::disk::{
    Aside, clear, fault, finish, hash, room, sources, swap_in, take_out, tidy_up,
};
use inkberry::others::{Fault, From, Source, archive};
use inkberry::plugins;

/// The folder `plugins` of one test, which does not exist yet.
fn folder(test: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("others-disk-{test}"));
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    folder.join("plugins")
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let names = entries.map(|its| its.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

fn write(folder: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn source() -> Source {
    Source {
        format: 1,
        sha256: "ab12".to_owned(),
        date: None,
        listed: false,
        from: From::File {
            name: "solar-roof.zip".to_owned(),
        },
    }
}

const RATES: [(&str, &str); 7] = [
    (
        "plugin.toml",
        "id = \"rates\"\napi = 1\nname = \"Rates\"\nupdate = \"1h\"\nscript = \"main.js\"\n",
    ),
    ("template.html", "<p>{{ title }}</p>\n"),
    ("main.js", "export default () => ({});\n"),
    ("locales/en.json", "{}\n"),
    ("samples/day.json", "{ \"photo\": \"wide.png\" }\n"),
    ("samples/wide.png", "not a picture\n"),
    ("LICENSE", "MIT\n"),
];

#[test]
fn an_aside_goes_when_it_is_dropped() {
    let plugins = folder("aside");
    let aside = Aside::new(&plugins).unwrap();
    let other = Aside::new(&plugins).unwrap();
    assert_ne!(aside.folder(), other.folder());
    let name = aside.folder().file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with(".new-"), "{name}");
    fs::write(aside.archive(), "packed").unwrap();
    drop(aside);
    let left: Vec<_> = fs::read_dir(&plugins).unwrap().collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].as_ref().unwrap().path(), other.folder());
}

/// The list and `.source.json` have it, so every version of Inkberry must get the same.
#[test]
fn the_hash_of_this_plugin_never_changes() {
    let folder = folder("hash").join("rates");
    write(&folder, &RATES);
    let expected = "b1d5bcaa3116fad32ab25fa18e5b8aa2f7598fc51660e6dd73b45e66ad1cb3c7";
    assert_eq!(hash(&folder).unwrap(), expected);
    // What is no part of the plugin does not count.
    fs::write(folder.join("later.css"), "a kind of file that came later").unwrap();
    fs::write(folder.join("README.md"), "Read me").unwrap();
    finish(&folder, &source()).unwrap();
    assert_eq!(hash(&folder).unwrap(), expected);
}

#[test]
fn the_hash_is_of_files_and_not_of_the_archive() {
    let plugins = folder("hash-archive");
    let own = plugins.join("rates");
    write(&own, &RATES);
    let expected = hash(&own).unwrap();

    let mut zip = rawzip::ZipArchiveWriter::new(Vec::new());
    for (path, text) in RATES {
        let (mut entry, config) = zip.new_file(path).start().unwrap();
        let mut writer = config.wrap(&mut entry);
        io::copy(&mut text.as_bytes(), &mut writer).unwrap();
        let (_, descriptor) = writer.finish().unwrap();
        entry.finish(descriptor).unwrap();
    }
    let zip = zip.finish().unwrap();
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    for (path, text) in RATES.iter().rev() {
        let mut head = tar::Header::new_gnu();
        head.set_size(text.len() as u64);
        let path = format!("rates-main/{path}");
        tar.append_data(&mut head, path, text.as_bytes()).unwrap();
    }
    let tar = tar.into_inner().unwrap().finish().unwrap();
    for packed in [zip, tar] {
        let aside = Aside::new(&plugins).unwrap();
        fs::write(aside.archive(), packed).unwrap();
        let found = archive::read(&aside.archive(), "", aside.folder()).unwrap();
        let folder = found[0].folder.as_ref().unwrap();
        assert_eq!(hash(folder).unwrap(), expected);
    }

    fs::write(own.join("LICENSE"), "MIT\n\n").unwrap();
    let longer = hash(&own).unwrap();
    fs::write(own.join("LICENSE"), "MIT\n").unwrap();
    assert_eq!(hash(&own).unwrap(), expected);
    fs::rename(own.join("locales/en.json"), own.join("locales/de.json")).unwrap();
    let renamed = hash(&own).unwrap();
    assert!(longer != expected && renamed != expected && longer != renamed);
}

#[test]
fn a_source_file_of_format_1_is_read() {
    let plugins = folder("sources");
    let text = r#"{"format": 1, "sha256": "ab12", "date": "2026-12-28", "listed": true,
        "from": {"link": {"host": "github.com", "path": "mila-example/inkberry-rates",
        "folder": "", "follow": {"branch": "main"}, "commit": "0123456789abcdef"}}}"#;
    write(&plugins, &[("rates/.source.json", text)]);
    // A file, and a board without a clock: nothing says when it was installed.
    fs::create_dir_all(plugins.join("roof")).unwrap();
    finish(&plugins.join("roof"), &source()).unwrap();
    // Copied by hand, a damaged file, one that leads elsewhere, and one that is much too large.
    write(
        &plugins,
        &[("card/plugin.toml", ""), ("damaged/.source.json", "{")],
    );
    write(&plugins, &[("large/.source.json", &" ".repeat(1 << 20))]);
    fs::create_dir_all(plugins.join("link")).unwrap();
    symlink(
        plugins.join("rates/.source.json"),
        plugins.join("link/.source.json"),
    )
    .unwrap();
    // Nobody has installed these.
    write(
        &plugins,
        &[(".new-1/0/.source.json", text), ("notes.txt", "")],
    );

    let mut sources = sources(&plugins);
    let rates = sources.remove("rates").unwrap().unwrap();
    assert_eq!(rates, serde_json::from_str(text).unwrap());
    assert_eq!(sources.remove("roof").unwrap(), Some(source()));
    let others: Vec<_> = sources.into_iter().collect();
    assert_eq!(
        others,
        ["card", "damaged", "large", "link"].map(|id| (id.to_owned(), None))
    );
    assert!(inkberry::others::disk::sources(&plugins.join("nothing")).is_empty());
}

#[test]
fn a_failed_swap_puts_the_old_one_back() {
    let plugins = folder("back");
    write(&plugins, &[("rates/plugin.toml", "old")]);
    // There is nothing that could come.
    let error = swap_in(&plugins, "rates", &plugins.join(".new-1/0")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert_eq!(names(&plugins), ["rates"]);
    let text = fs::read_to_string(plugins.join("rates/plugin.toml")).unwrap();
    assert_eq!(text, "old");
    assert!(swap_in(&plugins, "plants", &plugins.join(".new-1/0")).is_err());
    assert_eq!(names(&plugins), ["rates"]);
}

#[test]
fn a_leftover_does_not_stop_the_next_one() {
    let plugins = folder("leftover");
    for left in [".old-rates", ".gone-rates", "rates"] {
        write(&plugins, &[(&format!("{left}/plugin.toml"), left)]);
    }
    write(&plugins, &[(".new-1/0/plugin.toml", "new")]);
    swap_in(&plugins, "rates", &plugins.join(".new-1/0")).unwrap();
    let text = fs::read_to_string(plugins.join("rates/plugin.toml")).unwrap();
    assert_eq!(text, "new");
    take_out(&plugins, "rates").unwrap();
    assert_eq!(names(&plugins), [".gone-rates", ".new-1", ".old-rates"]);
    clear(&plugins, "rates").unwrap();
    assert_eq!(names(&plugins), [".new-1"]);
}

#[test]
fn the_start_ends_what_was_cut() {
    let plugins = folder("start");
    tidy_up(&plugins).unwrap();
    for (path, text) in [
        ("card/plugin.toml", "card"),
        ("rates/plugin.toml", "new"),
        (".old-rates/plugin.toml", "old"),
        (".old-plants/plugin.toml", "plants"),
        (".gone-roof/plugin.toml", ""),
        (".new-1/archive", ""),
        (".new-2/0/plugin.toml", ""),
        (".DS_Store", ""),
    ] {
        write(&plugins, &[(path, text)]);
    }
    tidy_up(&plugins).unwrap();
    assert_eq!(names(&plugins), [".DS_Store", "card", "plants", "rates"]);
    let text = fs::read_to_string(plugins.join("rates/plugin.toml")).unwrap();
    assert_eq!(text, "new");
}

#[test]
fn a_link_to_a_folder_is_removed_and_not_followed() {
    let plugins = folder("link");
    let elsewhere = plugins.parent().unwrap().join("elsewhere");
    create(&elsewhere).unwrap();
    fs::create_dir_all(&plugins).unwrap();
    symlink(&elsewhere, plugins.join("card")).unwrap();
    symlink("nowhere", plugins.join("lost")).unwrap();
    for id in ["card", "lost"] {
        take_out(&plugins, id).unwrap();
        clear(&plugins, id).unwrap();
    }
    assert_eq!(names(&plugins), [""; 0]);
    plugins::read(&elsewhere).unwrap();
}

#[test]
fn all_plugins_together_are_measured() {
    let plugins = folder("room");
    assert_eq!(room(&plugins).unwrap(), (0, 0));
    write(&plugins.join("rates"), &RATES);
    write(&plugins.join("plants"), &RATES);
    write(
        &plugins,
        &[("rates/README.md", "Read me"), (".new-1/0/plugin.toml", "")],
    );
    let one: usize = RATES.iter().map(|(_, text)| text.len()).sum();
    assert_eq!(room(&plugins).unwrap(), (2, 2 * one as u64));
    // One without a manifest is still there.
    write(&plugins, &[("broken/template.html", "")]);
    assert_eq!(room(&plugins).unwrap(), (3, 2 * one as u64));
}

#[test]
fn a_full_card_is_said() {
    for kind in [ErrorKind::StorageFull, ErrorKind::QuotaExceeded] {
        assert_eq!(fault(&kind.into()), Fault::CardFull);
    }
    let other = fault(&ErrorKind::ReadOnlyFilesystem.into());
    assert!(matches!(other, Fault::Failed(_)), "{other:?}");
}
