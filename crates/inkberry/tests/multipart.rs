//! One file out of the form that a browser sends.

use std::io::{self, Read};

use inkberry::web::multipart::Part;

const KIND: &str = "multipart/form-data; boundary=----edge7";
/// Line breaks, and the start of the mark that ends it.
const FILE: &[u8] = b"PK\x03\x04\r\n\r\n--\r\n------edge\r\r\n------edge6--\0\xff\r\n";

/// Gives at most so many bytes at once, as they come from the network.
struct Slow<'a>(&'a [u8], usize);

impl Read for Slow<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let most = into.len().min(self.1);
        self.0.read(&mut into[..most])
    }
}

fn field(head: &str, content: &[u8]) -> Vec<u8> {
    let head = format!("------edge7\r\nContent-Disposition: form-data; {head}\r\n\r\n");
    [head.as_bytes(), content, b"\r\n"].concat()
}

fn form(fields: &[Vec<u8>]) -> Vec<u8> {
    [&fields.concat(), &b"------edge7--\r\n"[..]].concat()
}

fn file(name: &str) -> Vec<u8> {
    let head = format!("name=\"archive\"; filename=\"{name}\"\r\nContent-Type: application/zip");
    form(&[field(&head, FILE)])
}

fn read(body: &[u8], piece: usize) -> io::Result<Option<(String, Vec<u8>)>> {
    let Some(mut part) = Part::first(Slow(body, piece), KIND, "archive")? else {
        return Ok(None);
    };
    let mut content = Vec::new();
    part.read_to_end(&mut content)?;
    Ok(Some((part.name, content)))
}

#[test]
fn one_file_comes_out_whole() {
    let large: Vec<u8> = FILE.iter().copied().cycle().take(100_000).collect();
    for piece in [1, 7, 16_384] {
        let (name, content) = read(&file("rates.zip"), piece).unwrap().unwrap();
        assert_eq!((&*name, &*content), ("rates.zip", FILE), "{piece}");
        let body = form(&[field("name=\"archive\"; filename=\"a\"", &large)]);
        assert!(read(&body, piece).unwrap().unwrap().1 == large, "{piece}");
        let body = form(&[field("name=\"archive\"; filename=\"a\"", b"")]);
        assert_eq!(read(&body, piece).unwrap().unwrap().1, b"");
    }
    let quoted = KIND.replace("----edge7", "\"----edge7\"; charset=utf-8");
    let body = file("a.zip");
    let part = Part::first(&*body, &quoted, "archive");
    assert_eq!(part.unwrap().unwrap().name, "a.zip");
}

#[test]
fn a_name_can_be_anything() {
    for (sent, name) in [
        ("Süße Kurse 汇率.zip", "Süße Kurse 汇率.zip"),
        ("a %22b%22.zip", "a \"b\".zip"),
        ("a \\\"b\\\".zip", "a \"b\".zip"),
        ("C:\\Users\\Ana\\rates.zip", "rates.zip"),
        ("/home/ana/rates.zip", "rates.zip"),
        ("../../etc/passwd", "passwd"),
        ("a%0D%0Ab\u{7}\u{202e}c.zip", "a b c.zip"),
        ("name=\\\"archive\\\"; x.zip", "name=\"archive\"; x.zip"),
    ] {
        assert_eq!(read(&file(sent), 7).unwrap().unwrap().0, name, "{sent}");
    }
}

#[test]
fn without_an_end_it_is_an_error() {
    let body = file("rates.zip");
    let end = body.len() - "\r\n------edge7--\r\n".len();
    for length in [0, 10, 60, end - 5, end, end + 9] {
        assert!(read(&body[..length], 7).is_err(), "{length}");
    }
    for kind in [
        "",
        "text/plain",
        "multipart/form-data",
        "multipart/form-data; boundary=",
    ] {
        assert!(Part::first(&*body, kind, "archive").is_err(), "{kind}");
    }
}

#[test]
fn other_fields_before_it_are_skipped() {
    let archive = "name=\"archive\"; filename=\"rates.zip\"";
    let fields = [
        field("name=\"filename\"", b"archive"),
        field("name=\"other\"; filename=\"other.zip\"", &[b'a'; 50_000]),
        field(archive, FILE),
        field(archive, b"a second one"),
    ];
    let found = read(&form(&fields), 16_384).unwrap().unwrap();
    assert_eq!(found, ("rates.zip".to_owned(), FILE.to_vec()));
}

#[test]
fn no_file_was_chosen() {
    let empty = field("name=\"archive\"; filename=\"\"", b"");
    for fields in [&[empty][..], &[field("name=\"other\"", b"1")], &[]] {
        assert_eq!(read(&form(fields), 7).unwrap(), None);
    }
}

#[test]
fn a_head_has_an_end() {
    let long = |letters| file(&"a".repeat(letters));
    assert!(read(&long(7_000), 16_384).unwrap().is_some());
    assert!(read(&long(9_000), 16_384).is_err());
    assert!(read(&long(9_000), 7).is_err());
}
