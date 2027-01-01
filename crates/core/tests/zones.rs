use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;
use std::{env, fs};

use inkberry_core::app::Setup;
use inkberry_core::data::Place;
use inkberry_core::i18n::zone;
use inkberry_core::image::{Edge, Palette};
use inkberry_core::panel::Panel;
use inkberry_core::settings::Settings;
use jiff::tz::{TimeZone, TimeZoneDatabase};

/// Starts itself again in a process whose system knows no zone at all: a developer's computer
/// knows more names than a board.
#[test]
fn old_zone_names_are_known() {
    let folder = concat!(env!("CARGO_TARGET_TMPDIR"), "/few-zones");
    if env::var("TZDIR").as_deref() != Ok(folder) {
        fs::create_dir_all(folder).unwrap();
        fs::write(format!("{folder}/None"), "").unwrap(); // an empty folder would be ignored
        let output = Command::new(env::current_exe().unwrap())
            .args(["old_zone_names_are_known", "--exact", "--nocapture"])
            .env("TZDIR", folder)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("1 passed"),
            "{output:?}"
        );
        return;
    }
    for name in ["Europe/Kiev", "US/Pacific", "Asia/Calcutta"] {
        assert!(TimeZone::get(name).is_err());
        let bundled = TimeZoneDatabase::bundled().get(name).unwrap();
        assert_eq!(zone(name), Ok(bundled.clone()));
        assert_eq!(setup(name).zone(), bundled);
    }
}

#[test]
fn an_unknown_zone_is_an_error() {
    let error = zone("Nowhere").unwrap_err();
    assert!(error.contains("Nowhere"), "{error}");
    assert_eq!(setup("Nowhere").zone(), TimeZone::UTC);
}

fn setup(time_zone: &str) -> Setup {
    let place = Place {
        name: "Somewhere".to_owned(),
        latitude: 0.0,
        longitude: 0.0,
        time_zone: time_zone.to_owned(),
    };
    Setup {
        settings: Settings {
            place: Some(place),
            ..Settings::default()
        },
        plugins: BTreeMap::new(),
        panel: Panel {
            width: 800,
            height: 480,
            edge: Edge::default(),
            dot_um: 199,
            most_margin: 15,
            palette: Palette::Mono,
            buttons: Vec::new(),
            normal: Duration::ZERO,
            fast: None,
            min_interval: Duration::ZERO,
            light: false,
        },
    }
}
