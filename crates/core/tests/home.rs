//! Which hosts can only be at home, and which host an address of a source has.

use inkberry_core::home::{Host, host_of, is_home};

#[test]
fn only_home_is_home() {
    for host in [
        "192.168.1.20",
        "10.0.0.1",
        "172.16.0.1",
        "172.31.255.254",
        "169.254.7.7",
        "100.64.0.1",
        "127.0.0.1",
        "[::1]",
        "[fd12::7]",
        "[fe80::1]",
        "[::ffff:192.168.1.20]",
        "printer",
        "3d-printer",
        "localhost",
        "lan",
        "box.lan",
        "Box.LOCAL",
        "nas.home",
        "nas.home.arpa",
        "a.b.internal",
    ] {
        assert!(is_home(host), "{host}");
    }
    for host in [
        "",
        "example.com",
        "8.8.8.8",
        "172.32.0.1",
        "100.128.0.1",
        "192.169.1.1",
        "[2606:4700::1111]",
        "[::ffff:8.8.8.8]",
        "[::1",
        ".lan",
        "evil-lan.com",
        "box.lan.example.com",
        "home.example",
        // Other ways to write 8.8.8.8.
        "134744072",
        "0x08080808",
    ] {
        assert!(!is_home(host), "{host}");
    }
}

#[test]
fn a_host_is_plain_or_a_whole_setting() {
    for (url, host) in [
        (
            "https://api.example.com/latest?q={{city}}",
            "api.example.com",
        ),
        ("https://api.example.com:8443", "api.example.com"),
        ("http://192.168.1.20/a", "192.168.1.20"),
        ("http://[fd12::7]:80/a", "[fd12::7]"),
    ] {
        assert_eq!(host_of(url), Ok(Host::Fixed(host)), "{url}");
    }
    for url in [
        "http://{{host}}/x",
        "http://{{ host }}:8080/x",
        "https://{{host}}",
    ] {
        assert_eq!(host_of(url), Ok(Host::Typed("host")), "{url}");
    }
    for url in [
        "https:///x",
        "https://:80/x",
        "https://a.example:/x",
        "https://a.example:x/x",
        "https://user@a.example/x",
        "https://a.example\\@b.example/x",
        "https://a%2eexample/x",
        "https://a.example?x/",
        "https://a.example#x/",
        "https://bücher.example/x",
        "https://a b/x",
        "https://{{a}}.example.com/x",
        "https://a{{b}}/x",
        "https://{{a}}{{b}}/x",
        "https://{{a}}:{{b}}/x",
        "https://{{a/x",
        "a.example/x",
    ] {
        assert!(host_of(url).is_err(), "{url}");
    }
}
