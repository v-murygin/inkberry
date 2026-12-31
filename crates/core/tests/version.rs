//! Versions: how they are written and which one is newer.

use inkberry_core::version::Version;

#[test]
fn a_version_is_written_as_it_is_read() {
    let version: Version = "1.20.3".parse().unwrap();
    assert_eq!(version.to_string(), "1.20.3");
    let json = serde_json::to_string(&version).unwrap();
    assert_eq!(json, "\"1.20.3\"");
    assert_eq!(serde_json::from_str::<Version>(&json).unwrap(), version);
    assert!(version > "1.3.20".parse().unwrap());
}

#[test]
fn it_has_three_numbers() {
    for text in [
        "",
        "1.2",
        "1.2.3.4",
        "v1.2.3",
        "1.2.3-beta",
        "01.2.3",
        "1..3",
        "+1.2.3",
        " 1.2.3",
        "1.2.4294967296",
    ] {
        assert!(text.parse::<Version>().is_err(), "{text}");
    }
    assert!("0.0.4294967295".parse::<Version>().is_ok());
}
