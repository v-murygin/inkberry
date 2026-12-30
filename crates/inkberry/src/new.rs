//! `inkberry new`: makes the folder of a new plugin.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;

use inkberry_core::manifest::check_name;

use crate::plugins::built_in;

const MANIFEST: &str = include_str!("../starter/card/plugin.toml");
const OTHER_FILES: [(&str, &str); 3] = [
    (
        "template.html",
        include_str!("../starter/card/template.html"),
    ),
    (
        "locales/en.json",
        include_str!("../starter/card/locales/en.json"),
    ),
    (
        "samples/example.json",
        include_str!("../starter/card/samples/example.json"),
    ),
];

/// Makes a copy of `card` in `folder`, whose name becomes the plugin's id.
pub fn create(folder: &Path) -> Result<(), String> {
    let id = folder.file_name().and_then(OsStr::to_str);
    let id = id.unwrap_or_default();
    check_name(id)?;
    if built_in().iter().any(|plugin| plugin.manifest.id == id) {
        return Err(format!("`{id}` is the name of a built-in plugin"));
    }
    if folder.exists() {
        return Err(format!("{}: already exists", folder.display()));
    }
    write(folder, id).map_err(|error| format!("{}: {error}", folder.display()))
}

fn write(folder: &Path, id: &str) -> io::Result<()> {
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(folder)?;
    fs::create_dir(folder.join("locales"))?;
    fs::create_dir(folder.join("samples"))?;
    let manifest = MANIFEST.replace(r#"id = "card""#, &format!("id = \"{id}\""));
    fs::write(folder.join("plugin.toml"), manifest)?;
    for (name, content) in OTHER_FILES {
        fs::write(folder.join(name), content)?;
    }
    Ok(())
}
