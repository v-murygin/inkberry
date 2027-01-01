use inkberry::fetch::air::{read, request};
use inkberry_core::data::{Air, Place};
use serde_json::{Value, json};

fn place(time_zone: &str) -> Place {
    Place {
        name: "A".to_owned(),
        latitude: 52.52,
        longitude: 13.41,
        time_zone: time_zone.to_owned(),
    }
}

/// The last hour of 1 January 2027 in Berlin and the first two of the next day.
fn reply(index: &str, numbers: Value) -> Value {
    json!({
        "utc_offset_seconds": 3600,
        "hourly": {
            "time": [1798840800, 1798844400, 1798848000],
            index: numbers,
            "pm2_5": [4.4, null, 3.5],
            "pm10": [6.6, 5.3, 5.1],
            "ozone": [55.0, 54.0, 53.0],
            "nitrogen_dioxide": [8.0, 7.6, 7.1],
            "alder_pollen": [0.0, 4.0, 12.0],
            "birch_pollen": [0.0, 0.4, 0.9],
            "grass_pollen": [0.0, 51.0, 2.0],
            "mugwort_pollen": [0.0, null, null],
            "olive_pollen": [0.0, 9.0, 0.0],
            "ragweed_pollen": [0.0, 3.0, 0.0]
        }
    })
}

fn air(reply: &Value, time_zone: &str) -> Air {
    read(reply.to_string().as_bytes(), &place(time_zone)).unwrap()
}

#[test]
fn the_request_is_exact() {
    let address = "https://air-quality-api.open-meteo.com/v1/air-quality?latitude=52.52\
        &longitude=13.41&timezone=Europe%2FBerlin&timeformat=unixtime\
        &hourly=european_aqi,pm2_5,pm10,ozone,nitrogen_dioxide,alder_pollen,birch_pollen,\
        grass_pollen,mugwort_pollen,olive_pollen,ragweed_pollen&forecast_days=3";
    assert_eq!(request(&place("Europe/Berlin")).url, address);
    for (time_zone, index) in [
        ("Atlantic/Canary", "european_aqi"),
        ("Asia/Nicosia", "european_aqi"),
        ("Asia/Famagusta", "european_aqi"),
        ("Africa/Ceuta", "european_aqi"),
        ("Arctic/Longyearbyen", "european_aqi"),
        ("Asia/Tokyo", "us_aqi"),
        ("Atlantic/Bermuda", "us_aqi"),
        ("America/New_York", "us_aqi"),
        ("UTC", "us_aqi"),
    ] {
        let url = request(&place(time_zone)).url;
        assert!(url.contains(&format!("&hourly={index},")), "{time_zone}");
    }
}

#[test]
fn an_index_has_the_word_of_its_scale() {
    for (time_zone, index, expected) in [
        (
            "Europe/Berlin",
            "european_aqi",
            [
                (20.0, 1, "good"),
                (21.0, 2, "fair"),
                (101.0, 6, "extremely_poor"),
            ],
        ),
        (
            "America/New_York",
            "us_aqi",
            [
                (50.0, 1, "good"),
                (150.0, 3, "sensitive"),
                (301.0, 6, "hazardous"),
            ],
        ),
    ] {
        let numbers = json!(expected.map(|(number, ..)| number));
        let air = air(&reply(index, numbers), time_zone);
        assert_eq!(air.levels, 6);
        let hours = air
            .hours
            .iter()
            .map(|h| (h.index, h.level, h.word.as_str()));
        assert_eq!(hours.collect::<Vec<_>>(), expected);
    }
}

/// The highest of each day, without what nobody notices, and the worst first.
#[test]
fn pollen_is_that_of_the_day() {
    let days = air(&reply("european_aqi", json!([18, 18, 18])), "Europe/Berlin").days;
    assert_eq!(days[0].pollen, Some(Vec::new()));
    let tomorrow = days[1].pollen.as_ref().unwrap().iter();
    let tomorrow: Vec<_> = tomorrow
        .map(|its| (its.kind.as_str(), its.grains, its.word.as_str()))
        .collect();
    let expected = [
        ("grass", 51.0, "high"),
        ("alder", 12.0, "moderate"),
        ("ragweed", 3.0, "moderate"),
        ("olive", 9.0, "low"),
    ];
    assert_eq!(tomorrow, expected);
}

/// As the service answers for New York.
#[test]
fn outside_europe_pollen_is_not_known() {
    let mut reply = reply("us_aqi", json!([57, null, 59]));
    for (name, list) in reply["hourly"].as_object_mut().unwrap() {
        if name.ends_with("_pollen") {
            *list = json!([null, null, null]);
        }
    }
    let air = air(&reply, "America/New_York");
    assert_eq!(air.hours.len(), 2);
    assert!(air.days.iter().all(|day| day.pollen.is_none()));
}

#[test]
fn nonsense_is_an_error() {
    let mut short = reply("european_aqi", json!([1, 2, 3]));
    short["hourly"]["birch_pollen"] = json!([0]);
    for reply in [json!({}), short, reply("european_aqi", json!([1]))] {
        assert!(read(reply.to_string().as_bytes(), &place("Europe/Berlin")).is_err());
    }
}
