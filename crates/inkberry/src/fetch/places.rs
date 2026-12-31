//! Finds places by their names with the search of Open-Meteo.

use inkberry_core::data::Place;
use inkberry_core::i18n;
use inkberry_core::manifest::Format;
use serde::Deserialize;

use crate::languages::base;

use super::{FetchRequest, LARGEST, Site, escape_all};

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub place: Place,
    /// Like "DE".
    pub region: Option<String>,
    /// Tells it from others of the same name: "New Hampshire, United States".
    pub detail: String,
}

/// Asks for at most 8 places.
pub fn request(text: &str, lang: &str) -> FetchRequest {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=8&language={}&format=json",
        escape_all(text.trim()),
        escape_all(base(lang)) // it knows no countries here
    );
    FetchRequest {
        sites: vec![Site::of(&url).expect("only its query varies, and that is escaped")],
        url,
        at_home: Vec::new(),
        format: Format::Json,
        largest: LARGEST,
    }
}

#[derive(Deserialize)]
struct Reply {
    /// Absent if nothing is found.
    #[serde(default)]
    results: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    latitude: f64,
    longitude: f64,
    timezone: Option<String>,
    country_code: Option<String>,
    country: Option<String>,
    /// The largest part of the country, like a state.
    admin1: Option<String>,
}

/// Leaves out places without a time zone that this program knows.
pub fn read(reply: &[u8]) -> Result<Vec<Found>, String> {
    let reply: Reply =
        serde_json::from_slice(reply).map_err(|error| format!("not a list of places: {error}"))?;
    Ok(reply.results.into_iter().filter_map(found).collect())
}

fn found(entry: Entry) -> Option<Found> {
    let time_zone = entry.timezone.filter(|zone| i18n::zone(zone).is_ok())?;
    let names = [entry.admin1, entry.country].into_iter().flatten();
    let names = names.filter(|name| !name.is_empty() && *name != entry.name);
    Some(Found {
        detail: names.collect::<Vec<_>>().join(", "),
        region: entry.country_code.filter(|code| !code.is_empty()),
        place: Place {
            name: entry.name,
            latitude: entry.latitude,
            longitude: entry.longitude,
            time_zone,
        },
    })
}
