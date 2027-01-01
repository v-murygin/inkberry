use inkberry::fetch::Site;
use inkberry::fetch::open_meteo::{read, request};
use inkberry_core::data::{Place, Weather};
use inkberry_core::manifest::Format;
use jiff::civil::date;
use jiff::{SignedDuration, ToSpan};
use serde_json::{Value, json};

const REPLY: &[u8] = include_bytes!("data/open-meteo.json");

fn berlin() -> Place {
    Place {
        name: "Berlin".to_owned(),
        latitude: 52.52,
        longitude: 13.41,
        time_zone: "Europe/Berlin".to_owned(),
    }
}

fn weather(reply: &Value) -> Weather {
    read(reply.to_string().as_bytes(), &berlin()).unwrap()
}

/// Two hours and two days; the clocks in Berlin go back on 25 October.
fn autumn() -> Value {
    json!({
        "utc_offset_seconds": 7200,
        "current": {
            "time": 1792965600, "temperature_2m": 9.5, "apparent_temperature": 7.0,
            "relative_humidity_2m": 80, "wind_speed_10m": 12.0, "wind_direction_10m": 270,
            "wind_gusts_10m": 31.0, "precipitation": 0.0, "weather_code": 3, "is_day": 0,
            "pressure_msl": 1009.2, "dew_point_2m": 6.2, "visibility": 24140.0
        },
        "hourly": {
            "time": [1792965600, 1792969200],
            "temperature_2m": [9.5, 9.1],
            "precipitation_probability": [10, 20],
            "precipitation": [0.0, 0.1],
            "weather_code": [3, 61],
            "is_day": [0, 0],
            "wind_speed_10m": [12.0, 14.0],
            "pressure_msl": [1009.2, null]
        },
        "daily": {
            "time": [1792879200, 1792965600], // 2026-10-24T22:00Z and 2026-10-25T22:00Z
            "weather_code": [61, 3],
            "temperature_2m_max": [12.0, 13.0],
            "temperature_2m_min": [7.0, 6.0],
            "precipitation_probability_max": [80, 5],
            "precipitation_sum": [3.4, 0.0],
            "uv_index_max": [1.4, 2.1],
            "sunrise": [1792907400, 1792993920],
            "sunset": [1792943460, 1793029740]
        }
    })
}

#[test]
fn the_request_is_exact() {
    let request = request(&berlin());
    let address = "https://api.open-meteo.com/v1/forecast?latitude=52.52&longitude=13.41\
        &timezone=Europe%2FBerlin&timeformat=unixtime\
        &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,\
        wind_direction_10m,wind_gusts_10m,precipitation,weather_code,is_day,pressure_msl,\
        dew_point_2m,visibility\
        &hourly=temperature_2m,precipitation_probability,precipitation,weather_code,is_day,\
        wind_speed_10m,pressure_msl\
        &forecast_hours=48\
        &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,\
        precipitation_sum,uv_index_max,sunrise,sunset&forecast_days=7";
    assert_eq!(request.url, address);
    assert_eq!(request.sites, [Site::of(address).unwrap()]);
    assert_eq!(request.format, Format::Json);
}

#[test]
fn a_real_reply_becomes_shared_weather() {
    let weather = read(REPLY, &berlin()).unwrap();
    assert_eq!(
        (weather.place.as_str(), weather.credit.as_str()),
        ("Berlin", "Open-Meteo.com")
    );

    let now = &weather.now;
    assert_eq!(now.time, "2026-12-29T19:00:00Z".parse().unwrap());
    assert_eq!((now.code, now.is_day, now.temperature), (3, false, 7.3));
    assert_eq!((now.feels_like, now.humidity), (Some(2.7), Some(70.0)));
    assert_eq!((now.wind_kmh, now.wind_from), (Some(19.5), Some(247.0)));
    assert_eq!((now.rain_chance, now.rain_mm), (Some(5.0), Some(0.0)));

    assert_eq!(weather.hours.len(), 48);
    assert_eq!(weather.hours[0].time, now.time);
    assert_eq!(weather.hours[0].rain_chance, now.rain_chance);
    for pair in weather.hours.windows(2) {
        let step = pair[1].time.duration_since(pair[0].time);
        assert_eq!(step, SignedDuration::from_hours(1));
    }
    assert!(weather.hours[13].is_day && !weather.hours[12].is_day);

    let days: Vec<_> = weather.days.iter().map(|day| day.date).collect();
    let expected: Vec<_> = date(2026, 12, 29).series(1.day()).take(7).collect();
    assert_eq!(days, expected);
    let tomorrow = &weather.days[1];
    assert_eq!((tomorrow.code, tomorrow.high, tomorrow.low), (80, 9.0, 6.1));
    assert_eq!(
        (tomorrow.rain_chance, tomorrow.rain_mm),
        (Some(98.0), Some(5.35))
    );
    assert_eq!(
        (tomorrow.sunrise, tomorrow.sunset),
        (
            Some("2026-12-30T07:17:08Z".parse().unwrap()),
            Some("2026-12-30T15:00:27Z".parse().unwrap())
        )
    );

    let json = serde_json::to_string(&weather).unwrap();
    assert_eq!(serde_json::from_str::<Weather>(&json).unwrap(), weather);
}

#[test]
fn days_keep_their_dates_across_a_clock_change() {
    let days = weather(&autumn()).days;
    let dates: Vec<_> = days.iter().map(|day| day.date).collect();
    assert_eq!(dates, [date(2026, 10, 25), date(2026, 10, 26)]);
}

#[test]
fn the_details_have_the_units_of_shared_weather() {
    let Weather {
        now, hours, days, ..
    } = weather(&autumn());
    assert_eq!(
        (now.gusts_kmh, now.pressure_hpa),
        (Some(31.0), Some(1009.2))
    );
    assert_eq!((now.dew_point, now.visibility_km), (Some(6.2), Some(24.14)));
    let hours: Vec<_> = hours.iter().map(|h| (h.wind_kmh, h.pressure_hpa)).collect();
    assert_eq!(hours, [(Some(12.0), Some(1009.2)), (Some(14.0), None)]);
    assert_eq!(days[1].uv, Some(2.1));
}

#[test]
fn gaps_are_left_out() {
    let mut reply = autumn();
    reply["hourly"]["temperature_2m"][0] = Value::Null;
    reply["daily"]["temperature_2m_max"][0] = Value::Null;
    reply["daily"]["sunrise"][1] = Value::Null;
    let gaps = weather(&reply);
    assert_eq!((gaps.hours.len(), gaps.days.len()), (1, 1));
    assert_eq!(gaps.now.rain_chance, Some(10.0));
    assert_eq!(gaps.days[0].sunrise, None);
    assert!(gaps.days[0].sunset.is_some());
}

/// The real replies for the polar night and the polar day: the day's start stands for both times,
/// or its start and its end.
#[test]
fn a_day_without_sunrise_or_sunset_has_neither() {
    let mut reply = autumn();
    let start = reply["daily"]["time"].clone();
    reply["daily"]["sunrise"] = start.clone();
    reply["daily"]["sunset"] = json!([start[0], 1793052000]);
    for day in weather(&reply).days {
        assert_eq!((day.sunrise, day.sunset), (None, None));
    }
}

#[test]
fn nonsense_is_an_error() {
    let mut short = autumn();
    short["hourly"]["is_day"] = json!([0]);
    let mut far = autumn();
    far["current"]["time"] = json!(i64::MAX);
    for reply in [json!({}), short, far] {
        assert!(read(reply.to_string().as_bytes(), &berlin()).is_err());
    }
    assert!(read(b"<html>", &berlin()).is_err());
}
