use inkberry_core::Map;
use inkberry_core::i18n::Locale;
use inkberry_core::image::Palette;
use inkberry_core::job::{JobRequest, Output, PluginEvent, PluginText, Surface};

/// Asks for a small English page without a script.
pub fn request(template: &str) -> JobRequest {
    JobRequest {
        plugin: PluginText {
            id: "test".to_owned(),
            is_ours: true,
            file: "template.html".to_owned(),
            template: template.to_owned(),
            script: None,
            script_file: None,
            texts: Vec::new(),
        },
        title: "Test".to_owned(),
        event: PluginEvent::Draw,
        now: "2026-12-29T05:15:00Z".parse().unwrap(),
        locale: Locale {
            lang: "en".to_owned(),
            region: None,
            time_zone: "Europe/Berlin".to_owned(),
            imperial: false,
            twelve_hours: false,
            place: None,
        },
        surface: Surface {
            width: 200,
            height: 100,
            palette: Palette::Spectra6,
        },
        edge: Default::default(),
        theme: "colour".to_owned(),
        view: None,
        page: 0,
        line: Vec::new(),
        settings: Map::new(),
        state: Map::new(),
        data: Map::new(),
        data_from: None,
        parts: Vec::new(),
        output: Output::Rgba,
        check: true,
    }
}
