//! Finds roughly where the board is by its address in the internet. GeoJS tells that; another service
//! would change only `request` and `read`.
//!
//! Only a person's press asks for it, and the place is a question to them, never a setting.

use inkberry_core::manifest::Format;
use serde::Deserialize;

use super::places::{self, Found};
use super::{Fetch, FetchRequest, Site};

/// In bytes.
const LARGEST: usize = 16 * 1024;
/// How many places the person is asked about.
const MOST: usize = 3;
/// Further away it is another town of the same name.
const NEAR_KM: f64 = 100.0;

struct Here {
    town: String,
    /// Like "DE".
    country: String,
    latitude: f64,
    longitude: f64,
}

/// Places at the address of the board, the nearest first. Their names are in the language `lang`.
/// None are found if the search does not know the town.
pub fn find(lang: &str, fetch: &dyn Fetch) -> Result<Vec<Found>, String> {
    let ask = |request: &FetchRequest| fetch.fetch(request).map_err(|error| error.text);
    let here = read(&ask(&request())?)?;
    let found = places::read(&ask(&places::request(&here.town, lang))?)?;
    let near = found.into_iter().filter_map(|its| {
        let is_same = |code: &String| code.eq_ignore_ascii_case(&here.country);
        let far = here.km_to(its.place.latitude, its.place.longitude);
        (its.region.as_ref().is_some_and(is_same) && far <= NEAR_KM).then_some((far, its))
    });
    let mut near: Vec<_> = near.collect();
    near.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    Ok(near.into_iter().map(|(_, its)| its).take(MOST).collect())
}

fn request() -> FetchRequest {
    let url = "https://get.geojs.io/v1/ip/geo.json";
    FetchRequest {
        url: url.to_owned(),
        sites: vec![Site::of(url).expect("it is a valid address")],
        at_home: Vec::new(),
        format: Format::Json,
        largest: LARGEST,
    }
}

fn read(reply: &[u8]) -> Result<Here, String> {
    /// GeoJS writes numbers as texts.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Number {
        Plain(f64),
        Text(String),
    }
    /// Whatever it does not know is absent.
    #[derive(Deserialize)]
    struct Reply {
        city: String,
        country_code: String,
        latitude: Number,
        longitude: Number,
    }
    let reply: Reply =
        serde_json::from_slice(reply).map_err(|error| format!("not a known place: {error}"))?;
    let degrees = |number, largest: f64| {
        let number = match number {
            Number::Plain(number) => Some(number),
            Number::Text(text) => text.parse().ok(),
        };
        let number = number.filter(|number: &f64| number.abs() <= largest); // NaN is not
        number.ok_or("not a known place: strange coordinates")
    };
    let town = reply.city.trim();
    if town.is_empty() || town.chars().count() > 100 || town.contains(char::is_control) {
        return Err("not a known place: strange town".to_owned());
    }
    let country = reply.country_code;
    if country.len() != 2 || !country.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Err("not a known place: strange country".to_owned());
    }
    Ok(Here {
        town: town.to_owned(),
        country,
        latitude: degrees(reply.latitude, 90.0)?,
        longitude: degrees(reply.longitude, 180.0)?,
    })
}

impl Here {
    /// Along the surface of the earth.
    fn km_to(&self, latitude: f64, longitude: f64) -> f64 {
        let (from, to) = (self.latitude.to_radians(), latitude.to_radians());
        let north = (to - from) / 2.0;
        let east = (longitude - self.longitude).to_radians() / 2.0;
        let half = north.sin().powi(2) + from.cos() * to.cos() * east.sin().powi(2);
        2.0 * 6371.0 * half.sqrt().min(1.0).asin()
    }
}
