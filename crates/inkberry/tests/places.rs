use inkberry::fetch::Site;
use inkberry::fetch::places::{read, request};
use inkberry_core::data::Place;
use inkberry_core::manifest::Format;
use serde_json::{Value, json};

/// Berlin, recorded on 30 December 2026.
const REPLY: &[u8] = include_bytes!("data/places.json");

#[test]
fn a_search_is_escaped() {
    let request = request(" Köln&count=100 ", "ru");
    let address = "https://geocoding-api.open-meteo.com/v1/search\
        ?name=K%C3%B6ln%26count%3D100&count=8&language=ru&format=json";
    assert_eq!(request.url, address);
    assert_eq!(request.sites, [Site::of(address).unwrap()]);
    assert_eq!(request.format, Format::Json);
}

#[test]
fn places_are_read() {
    let places = read(REPLY).unwrap();
    assert_eq!(places.len(), 8);
    let berlin = Place {
        name: "Berlin".to_owned(),
        latitude: 52.52437,
        longitude: 13.41053,
        time_zone: "Europe/Berlin".to_owned(),
    };
    assert_eq!(places[0].place, berlin);
    assert_eq!(places[0].region.as_deref(), Some("DE"));
    assert_eq!(places[0].detail, "State of Berlin, Germany");
    assert_eq!(places[1].detail, "New Hampshire, United States");
    assert_eq!(places[1].region.as_deref(), Some("US"));
    assert_eq!(places[1].place.time_zone, "America/New_York");
}

#[test]
fn places_that_lack_something() {
    let read = |results: Value| read(json!({ "results": results }).to_string().as_bytes());
    let place = |changes: Value| {
        let mut place = json!({
            "name": "Somewhere", "latitude": 1, "longitude": 2.5, "timezone": "Europe/Paris",
            "country_code": "FR", "country": "France", "admin1": "Brittany"
        });
        let place = place.as_object_mut().unwrap();
        place.extend(changes.as_object().unwrap().clone());
        place.retain(|_, value| !value.is_null());
        json!(place)
    };
    // Without a zone the board could not tell the time there.
    let found = read(json!([
        place(json!({ "timezone": null })),
        place(json!({ "timezone": "Europe/Nowhere" })),
        place(json!({ "country_code": null, "country": null })),
        place(json!({ "country_code": "", "admin1": "" })),
        place(json!({ "admin1": "Somewhere" })),
        place(json!({ "admin1": null, "country": null })),
    ]));
    let found = found.unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|found| (found.region.as_deref(), found.detail.as_str()))
        .collect();
    let expected = [
        (None, "Brittany"),
        (None, "France"),
        (Some("FR"), "France"),
        (Some("FR"), ""),
    ];
    assert_eq!(found, expected);
}

#[test]
fn nothing_found_is_no_mistake() {
    assert_eq!(read(br#"{"generationtime_ms":0.03}"#), Ok(Vec::new()));
    for wrong in [&b"<html>"[..], br#"{"results":[{"name":"x"}]}"#] {
        let error = read(wrong).unwrap_err();
        assert!(error.starts_with("not a list of places: "), "{error}");
    }
}
