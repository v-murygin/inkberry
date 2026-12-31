//! `inkberry load`: asks the sites of a plugin once and shows what comes, for its author.

use std::fs;
use std::io::Read;
use std::path::Path;

use inkberry_core::Map;
use inkberry_core::app::{Feed, Setup};
use inkberry_core::data::Place;
use inkberry_core::manifest::{Manifest, SettingKind};
use inkberry_core::panel::known;
use inkberry_core::settings::{Screen, Secret, Settings, Turn};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

use crate::dev::{STARTER, secret_name, secrets, workshop};
use crate::fetch::{Live, Reach, TIME_LIMIT};
use crate::pictures::Kept;
use crate::plugins::{self, Plugin, is_plain, read_sample, visible};
use crate::run::{Workshop, ask, load};
use crate::themes;

/// Of the pictures in a sample: enough for the panels that people have, and small enough for a plugin.
const PIXELS_IN_SAMPLE: u64 = 800 * 480;

/// `set` has pairs like `city=Berlin`. With `sample` it writes what came into the sample of that name.
pub fn run(name: &str, set: &[&str], sample: Option<&str>) -> Result<(), String> {
    if let Some(sample) = sample.filter(|sample| !is_plain(sample)) {
        return Err(format!("`{sample}` cannot be the name of a file"));
    }
    let folder = Path::new(name);
    if sample.is_some() && !folder.join("plugin.toml").is_file() {
        return Err(format!("`{name}` is not the folder of a plugin"));
    }
    let plugin = plugins::open(name)?;
    let now = Timestamp::now();
    let screen = screen(&plugin, set, sample)?;
    let setup = setup(&plugin, screen);
    let workshop = Workshop {
        pixels: match sample {
            Some(_) => PIXELS_IN_SAMPLE,
            None => workshop().pixels,
        },
        ..workshop()
    };

    let fetch = Live::new(Reach::Home, TIME_LIMIT);
    let (screen, manifest) = (&setup.settings.screens[0], &plugin.manifest);
    let (mut data, mut pictures) = (Map::new(), Vec::new());
    for source in &manifest.sources {
        let came = match source.load() {
            Some(_) => {
                let print = &mut |line: &str| eprintln!("{}", visible(line));
                let its = (&*screen.id, &*source.name);
                let loaded = load(&fetch, &workshop, &setup, its, now, print);
                loaded.map(|mut loaded| {
                    pictures.append(&mut loaded.pictures);
                    loaded.value
                })
            }
            None => {
                let feed = Feed::Source {
                    screen: screen.id.clone(),
                    name: source.name.clone(),
                };
                ask(&fetch, &feed, &setup, Some(now))
            }
        };
        let value = came.map_err(|cause| format!("{}: {}", source.name, visible(&cause.text)))?;
        data.insert(source.name.clone(), value);
    }
    match sample {
        None => println!("{}", pretty(&Value::Object(data))),
        Some(sample) => write(
            &folder.join("samples"),
            sample,
            &setup,
            data,
            &pictures,
            now,
        )?,
    }
    Ok(())
}

/// With the settings of this sample, or of the first one if there is none of that name.
fn screen(plugin: &Plugin, set: &[&str], sample: Option<&str>) -> Result<Screen, String> {
    let manifest = &plugin.manifest;
    let mut samples = plugin.samples.iter();
    let same = samples.find(|(name, _)| Some(&**name) == sample);
    let mut settings = match same.or(plugin.samples.first()) {
        Some((name, json)) => read_sample(name, json)?.settings,
        None => Map::new(),
    };
    for pair in set {
        let (key, typed) = pair
            .split_once('=')
            .ok_or_else(|| format!("`{pair}` has no `=`"))?;
        let mut all = manifest.settings.iter();
        let setting = all.find(|setting| setting.key == key);
        let setting = setting.ok_or_else(|| format!("there is no setting `{key}`"))?;
        let value = match setting.kind {
            // On the command line others could see it, and the shell would keep it.
            SettingKind::Secret => {
                let name = secret_name(key);
                return Err(format!("put `{key}` into the environment as {name}"));
            }
            SettingKind::Bool => typed.parse().map(Value::Bool).unwrap_or(typed.into()),
            _ => typed.into(),
        };
        settings.insert(key.to_owned(), value);
    }
    if let Some(misfit) = manifest.misfits(&settings).first() {
        return Err(misfit.clone());
    }
    let secrets = secrets(manifest);
    if let Some(key) = lacking(manifest, &secrets) {
        eprintln!(
            "`{key}` is empty. It comes from the environment: {}",
            secret_name(key)
        );
    }
    Ok(Screen {
        id: manifest.id.clone(),
        plugin: manifest.id.clone(),
        settings,
        secrets,
        ..Screen::default()
    })
}

fn zone() -> String {
    let zone = TimeZone::system();
    zone.iana_name().unwrap_or("UTC").to_owned()
}

fn lacking<'a>(
    manifest: &'a Manifest,
    secrets: &std::collections::BTreeMap<String, Secret>,
) -> Option<&'a str> {
    let mut all = manifest.secrets();
    let lacking = all.find(|setting| !setting.optional && !secrets.contains_key(&setting.key));
    lacking.map(|setting| setting.key.as_str())
}

/// In the zone of this computer, which is where its author is.
fn setup(plugin: &Plugin, screen: Screen) -> Setup {
    let manifest = plugin.manifest.clone();
    let starter = Settings::parse(STARTER, &themes::names()).expect("the starter's list is tested");
    let place = starter.place.map(|place| Place {
        time_zone: zone(),
        ..place
    });
    Setup {
        plugins: [(screen.plugin.clone(), manifest)].into(),
        settings: Settings {
            screens: vec![screen],
            place,
            ..Settings::default()
        },
        panel: known()[0].panel(Turn::None),
    }
}

/// Keeps what the sample has besides the data of the sources, such as its state.
fn write(
    folder: &Path,
    name: &str,
    setup: &Setup,
    data: Map,
    pictures: &[Kept],
    now: Timestamp,
) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    let path = folder.join(format!("{name}.json"));
    let mut sample = match fs::read_to_string(&path) {
        Ok(old) => {
            serde_json::from_str(&old).map_err(|error| format!("{}: {error}", path.display()))?
        }
        Err(_) => Map::new(),
    };
    let mut data = Value::Object(data);
    for (number, picture) in pictures.iter().enumerate() {
        let file = match number {
            0 => format!("{name}.png"),
            _ => format!("{name}-{}.png", number + 1),
        };
        let mut content = Vec::new();
        let path = folder.join(&file);
        let read = picture.open().read_to_end(&mut content);
        read.and_then(|_| fs::write(&path, &content))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        println!("wrote {}", path.display());
        rename(&mut data, &picture.name, &format!("picture:{file}"));
    }
    sample.insert("now".to_owned(), json!(now));
    sample.insert("time_zone".to_owned(), zone().into());
    let settings = &setup.settings.screens[0].settings;
    sample.insert("settings".to_owned(), Value::Object(settings.clone()));
    let all = sample.entry("data").or_insert_with(|| json!({}));
    if let (Value::Object(all), Value::Object(data)) = (all, data) {
        all.extend(data);
    }
    fs::write(&path, pretty(&Value::Object(sample)) + "\n")
        .map_err(|error| format!("{}: {error}", path.display()))?;
    println!(
        "wrote {}. Look through it before others get it.",
        path.display()
    );
    Ok(())
}

fn rename(value: &mut Value, old: &str, new: &str) {
    match value {
        Value::String(text) if text == old => new.clone_into(text),
        Value::Array(all) => all.iter_mut().for_each(|its| rename(its, old, new)),
        Value::Object(all) => all.values_mut().for_each(|its| rename(its, old, new)),
        _ => {}
    }
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).expect("JSON can always be written")
}
