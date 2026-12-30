//! Where the board is, with a GeoJS and a search for places that the tests play.

use std::sync::Mutex;

use inkberry::fetch::places;
use inkberry::fetch::whereabouts::find;
use inkberry::fetch::{ErrorKind, Fetch, FetchError, FetchRequest, Site};
use inkberry_core::manifest::Format;
use serde_json::{Value, json};

const PLACES: &[u8] = include_bytes!("data/places.json");

struct Net {
    here: Result<Vec<u8>, ErrorKind>,
    places: Result<Vec<u8>, ErrorKind>,
    requests: Mutex<Vec<FetchRequest>>,
}

impl Fetch for Net {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        let mut requests = self.requests.lock().unwrap();
        requests.push(request.clone());
        let answer = match requests.len() {
            1 => &self.here,
            _ => &self.places,
        };
        answer.clone().map_err(|kind| FetchError {
            kind,
            text: String::new(),
        })
    }
}

fn net(here: impl ToString) -> Net {
    Net {
        here: Ok(here.to_string().into_bytes()),
        places: Ok(PLACES.to_vec()),
        requests: Mutex::default(),
    }
}

/// As GeoJS writes it, with changes; null takes a field away.
fn here(changes: Value) -> Value {
    let mut here = json!({
        "ip": "192.0.2.1", "country": "Germany", "country_code": "DE", "country_code3": "DEU",
        "continent_code": "EU", "city": "Berlin", "region": "State of Berlin",
        "latitude": "52.5196", "longitude": "13.4069", "accuracy": 20,
        "timezone": "Europe/Berlin", "organization_name": "Example"
    });
    let fields = here.as_object_mut().unwrap();
    fields.extend(changes.as_object().unwrap().clone());
    fields.retain(|_, value| !value.is_null());
    here
}

fn place(name: &str, latitude: f64, country: &str) -> Value {
    json!({
        "name": name, "latitude": latitude, "longitude": 13.4, "timezone": "Europe/Berlin",
        "country_code": country, "country": "Somewhere"
    })
}

#[test]
fn the_town_of_the_answer_is_looked_up() {
    let net = net(here(json!({})));
    let found = find("ru", &net).unwrap();
    // There are more of this name in the list, all of them far away.
    let names: Vec<_> = found.iter().map(|its| &*its.place.name).collect();
    assert_eq!(names, ["Berlin"]);
    assert_eq!(found[0].region.as_deref(), Some("DE"));

    let requests = net.requests.lock().unwrap();
    let address = "https://get.geojs.io/v1/ip/geo.json";
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].url, address);
    assert_eq!(requests[0].sites, [Site::of(address).unwrap()]);
    assert_eq!(requests[0].format, Format::Json);
    assert_eq!(requests[0].largest, 16 * 1024);
    assert_eq!(requests[1], places::request("Berlin", "ru"));
}

#[test]
fn three_at_most_and_the_nearest_first() {
    let mut net = net(here(json!({ "latitude": 52.5, "longitude": 13.4 })));
    let results = json!({ "results": [
        place("Fourth", 52.9, "DE"), place("Abroad", 52.5, "PL"), place("Second", 52.4, "DE"),
        place("Third", 52.7, "DE"), place("Far", 54.0, "DE"), place("First", 52.51, "DE"),
    ] });
    net.places = Ok(results.to_string().into_bytes());
    let found = find("en", &net).unwrap();
    let names: Vec<_> = found.iter().map(|its| &*its.place.name).collect();
    assert_eq!(names, ["First", "Second", "Third"]);
}

#[test]
fn a_strange_answer_is_not_looked_up() {
    let strange = [
        here(json!({ "city": null })),
        here(json!({ "city": " " })),
        here(json!({ "city": "x".repeat(200) })),
        here(json!({ "city": "Ber\nlin" })),
        here(json!({ "city": 7 })),
        here(json!({ "country_code": null })),
        here(json!({ "country_code": "Germany" })),
        here(json!({ "latitude": null })),
        here(json!({ "latitude": "nil" })),
        here(json!({ "latitude": "NaN" })),
        here(json!({ "latitude": 91 })),
        here(json!({ "longitude": "-180.5" })),
        json!([]),
        json!("<html>"),
    ];
    for strange in strange {
        let net = net(&strange);
        assert!(find("en", &net).is_err(), "{strange}");
        assert_eq!(net.requests.lock().unwrap().len(), 1, "{strange}");
    }
}

#[test]
fn no_answer_is_an_error() {
    let mut silent = net("");
    silent.here = Err(ErrorKind::NoAnswer);
    assert!(find("en", &silent).is_err());
    let mut silent = net(here(json!({})));
    silent.places = Err(ErrorKind::Status(500));
    assert!(find("en", &silent).is_err());
}

#[test]
fn a_town_that_the_search_does_not_know() {
    let mut net = net(here(json!({})));
    net.places = Ok(b"{}".to_vec());
    assert_eq!(find("en", &net), Ok(Vec::new()));
    // One of the same name elsewhere is not it.
    let elsewhere =
        json!({ "results": [place("Berlin", 54.0, "DE"), place("Berlin", 52.5, "PL")] });
    net = self::net(here(json!({})));
    net.places = Ok(elsewhere.to_string().into_bytes());
    assert_eq!(find("en", &net), Ok(Vec::new()));
}
