//! Taking in uploaded pictures, and drawing them.

mod common;

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use common::request;
use inkberry::job::{Photo, run_job, run_job_with};
use inkberry::photos::{
    LONGEST_SIDE, MOST_BYTES, MOST_PHOTOS, MOST_PIXELS, Photos, Refusal, added,
};
use inkberry::plugins::open;
use inkberry_core::data::{Fit, PhotoFacts};
use inkberry_core::image::{Look, Palette, Profile, dither_photo};
use inkberry_core::job::{JobError, Output};
use inkberry_core::panel::known;
use jiff::{Timestamp, ToSpan};
use serde_json::json;
use takumi::prelude::{Bitmap, ImageSource, OutputFormat, Quality};

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 160, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255; 3];

fn program() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_inkberry"))
}

/// The photos of a screen in an empty folder for one test.
fn photos(test: &str) -> (Photos, PathBuf) {
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("photos-{test}"));
    let _ = fs::remove_dir_all(&data); // an error means that there was none
    fs::create_dir_all(&data).unwrap();
    let folder = data.join("photos/family");
    (Photos::new(&data, "family").unwrap(), folder)
}

fn file((width, height): (u32, u32), rgba: Vec<u8>, format: OutputFormat) -> Vec<u8> {
    let mut file = Vec::new();
    let bitmap = Bitmap::from_raw(width, height, rgba).unwrap();
    takumi::write_image(&bitmap, &mut file, format).unwrap();
    file
}

fn jpeg(size: (u32, u32), rgba: Vec<u8>) -> Vec<u8> {
    let quality = Quality::new(90);
    file(size, rgba, OutputFormat::Jpeg { quality })
}

/// Red, green, blue and white from the left above to the right below.
fn quarters((width, height): (u32, u32)) -> Vec<u8> {
    let color = |x, y| match (2 * x < width, 2 * y < height) {
        (true, true) => RED,
        (false, true) => GREEN,
        (true, false) => BLUE,
        (false, false) => WHITE,
    };
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    pixels
        .flat_map(|(x, y)| {
            let [r, g, b] = color(x, y);
            [r, g, b, 255]
        })
        .collect()
}

/// Every pixel is different, so that nothing compresses well.
fn noise((width, height): (u32, u32)) -> Vec<u8> {
    let mut seed = 1_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let pixels = 0..width * height;
    pixels.flat_map(|_| [next(), next(), next(), 255]).collect()
}

/// Adds what a camera writes: how it was held, and where.
fn from_camera(jpeg: &[u8], orientation: u8) -> Vec<u8> {
    let mut exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    exif.extend([orientation, 0, 0, 0, 0, 0, 0]);
    exif.extend(b"52.52 N 13.40 E");
    let length = (exif.len() as u16 + 2).to_be_bytes();
    [&jpeg[..2], &[0xff, 0xe1], &length, &exif, &jpeg[2..]].concat()
}

/// The place of the size in a JPEG, which is after the marker, a length and the depth.
fn size_in(jpeg: &[u8]) -> usize {
    let marker = |pair: &[u8]| pair == [0xff, 0xc0] || pair == [0xff, 0xc2];
    jpeg.windows(2).position(marker).unwrap() + 5
}

struct Picture {
    size: (u32, u32),
    corners: [[u8; 3]; 4],
}

/// Reads a stored photo.
fn read(photos: &Photos, name: &str) -> Picture {
    let mut bytes = Vec::new();
    photos.open(name).unwrap().read_to_end(&mut bytes).unwrap();
    let ImageSource::Bitmap(picture) = ImageSource::from_bytes(&bytes).unwrap() else {
        panic!("not a still picture");
    };
    let (width, height) = (picture.width(), picture.height());
    let at = |x, y| {
        let [r, g, b, alpha] = picture.pixel(x, y);
        assert_eq!(alpha, 255);
        [r, g, b]
    };
    let (right, below) = (width - 5, height - 5);
    Picture {
        size: (width, height),
        corners: [at(4, 4), at(right, 4), at(4, below), at(right, below)],
    }
}

fn is_near(corners: [[u8; 3]; 4], expected: [[u8; 3]; 4]) -> bool {
    let pairs = corners.as_flattened().iter().zip(expected.as_flattened());
    pairs.into_iter().all(|(a, b)| a.abs_diff(*b) < 12)
}

fn take(photos: &Photos, upload: &[u8]) -> Result<String, Refusal> {
    take_with(photos, program(), upload)
}

fn take_with(photos: &Photos, program: &Path, upload: impl Read) -> Result<String, Refusal> {
    photos.take(program, photos.hold(upload)?, None)
}

fn files(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn photos_are_kept_in_their_order() {
    let (photos, folder) = photos("order");
    assert_eq!(photos.names().unwrap(), [""; 0]);
    let size = (60, 40);
    let png = file(size, quarters(size), OutputFormat::Png);
    let names = [&png, &jpeg(size, quarters(size))].map(|upload| take(&photos, upload).unwrap());
    assert_eq!(photos.names().unwrap(), names);
    for name in &names {
        let picture = read(&photos, name);
        assert_eq!(picture.size, size);
        assert!(is_near(picture.corners, [RED, GREEN, BLUE, WHITE]));
        let mode = folder.join(name).metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert_eq!(files(&folder), names);

    // Up to ten and beyond.
    fs::rename(folder.join(&names[1]), folder.join("999999.png")).unwrap();
    let last = take(&photos, &png).unwrap();
    assert_eq!(photos.names().unwrap(), [&names[0], "999999.png", &last]);

    // Someone may put files there, and none may be overwritten.
    fs::rename(folder.join(&last), folder.join("4294967295.png")).unwrap();
    assert!(take(&photos, &png).is_err());
    assert_eq!(files(&folder), [&names[0], "4294967295.png", "999999.png"]);
}

#[test]
fn a_name_is_never_used_twice() {
    let (photos, folder) = photos("twice");
    let upload = jpeg((60, 40), quarters((60, 40)));
    let now: Timestamp = "2026-12-29T07:15:00Z".parse().unwrap();
    let add = |now| photos.take(program(), photos.hold(&upload[..]).unwrap(), now);
    let mut names = Vec::new();
    for now in [
        Some(now),
        Some(now),
        Some(now.checked_sub(8760.hours()).unwrap()),
        None,
    ] {
        names.push(add(now).unwrap());
        assert_eq!(photos.names().unwrap(), names);
    }
    assert_eq!(names[0], "1798528500.png");
    let mut all = names.clone();
    // The newest go, one of them by another hand.
    photos.remove(&names[3]).unwrap();
    all.push(add(None).unwrap());
    fs::write(folder.join("1900000000.png"), "").unwrap();
    photos.remove("1900000000.png").unwrap();
    all.push(add(Some(now)).unwrap());
    // Someone removes the plugin and adds it again.
    photos.remove_all().unwrap();
    all.push(add(None).unwrap());
    assert!(all.is_sorted_by(|one, other| one < other), "{all:?}");
}

#[test]
fn it_says_when_it_was_added() {
    let (photos, _) = photos("added");
    let upload = jpeg((60, 40), quarters((60, 40)));
    let undated = take(&photos, &upload).unwrap();
    assert_eq!(added(&undated), None);
    let now = Timestamp::now();
    let name = photos.take(program(), photos.hold(&upload[..]).unwrap(), Some(now));
    let time = added(&name.unwrap()).unwrap();
    assert_eq!(time.as_second(), now.as_second());
    assert_eq!(added("1798528500"), None);
}

#[test]
fn a_photo_has_a_size() {
    let (photos, folder) = photos("size");
    let size = (2000, 1000);
    let upload = from_camera(&jpeg(size, quarters(size)), 6);
    let name = take(&photos, &upload).unwrap();
    assert_eq!(photos.size(&name).unwrap(), (1000, 2000));
    fs::write(folder.join("000002.png"), "no picture").unwrap();
    fs::write(folder.join("000003.png"), &upload[..100]).unwrap();
    for name in ["000002.png", "000003.png", "000004.png", "../family"] {
        assert!(photos.size(name).is_err(), "{name}");
    }
}

#[test]
fn photos_are_removed() {
    let (photos, folder) = photos("removed");
    photos.remove_all().unwrap(); // there is no folder yet
    let upload = jpeg((60, 40), quarters((60, 40)));
    let names = [(); 2].map(|()| take(&photos, &upload).unwrap());
    let mut open = photos.open(&names[0]).unwrap();
    for _ in 0..2 {
        photos.remove(&names[0]).unwrap();
        assert_eq!(files(&folder), names[1..]);
    }
    let mut file = Vec::new();
    open.read_to_end(&mut file).unwrap();
    assert!(ImageSource::from_bytes(&file).is_ok(), "it is still drawn");

    fs::write(folder.join("../x.png"), "").unwrap();
    assert!(photos.remove("../x.png").is_err());
    assert!(folder.join("../x.png").exists());
    for _ in 0..2 {
        photos.remove_all().unwrap();
        assert!(!folder.exists());
        assert_eq!(photos.names().unwrap(), [""; 0]);
    }
}

#[test]
fn a_photo_goes_with_the_others_while_it_is_taken() {
    let (photos, folder) = photos("meanwhile");
    let size = (2000, 1000);
    let held = photos.hold(&jpeg(size, quarters(size))[..]).unwrap();
    thread::scope(|scope| {
        let taken = scope.spawn(|| photos.take(program(), held, None));
        while !folder.join("new").exists() {
            assert!(!taken.is_finished());
        }
        photos.remove_all().unwrap();
        assert!(!folder.exists());
        taken.join().unwrap().unwrap();
    });
    assert!(!folder.exists());
}

#[test]
fn fifty_are_enough() {
    struct Unread;
    impl Read for Unread {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("it is refused before");
        }
    }
    let (photos, folder) = photos("fifty");
    let upload = jpeg((60, 40), quarters((60, 40)));
    take(&photos, &upload).unwrap();
    for number in 2..MOST_PHOTOS {
        fs::write(folder.join(format!("{number:06}.png")), "").unwrap();
    }
    let held = [(); 2].map(|()| photos.hold(&upload[..]).unwrap());
    let [first, second] = held.map(|held| photos.take(program(), held, None));
    assert_eq!(first, Ok("000050.png".to_owned()));
    assert_eq!(second, Err(Refusal::TooMany));
    assert_eq!(photos.hold(Unread).err(), Some(Refusal::TooMany));
    assert_eq!(files(&folder).len(), MOST_PHOTOS);
}

#[test]
fn a_full_card_has_a_name() {
    struct Full;
    impl Read for Full {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }
    }
    let (photos, folder) = photos("full");
    assert_eq!(photos.hold(Full).err(), Some(Refusal::CardFull));
    // What the short process ends with, see `intake.rs`.
    let program = folder.join("../full");
    fs::write(&program, "#!/bin/sh\nexit 14\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let upload = jpeg((60, 40), quarters((60, 40)));
    let taken = take_with(&photos, &program, &upload[..]);
    assert_eq!(taken, Err(Refusal::CardFull));
    assert_eq!(files(&folder), [""; 0]);
}

/// On a device that is always full.
#[cfg(target_os = "linux")]
#[test]
fn the_short_process_says_that_the_card_is_full() {
    let (_, folder) = photos("device");
    fs::create_dir_all(&folder).unwrap();
    let upload = folder.join("upload");
    fs::write(&upload, jpeg((60, 40), quarters((60, 40)))).unwrap();
    let mut command = std::process::Command::new(program());
    command
        .arg("take-photo")
        .stdin(File::open(&upload).unwrap());
    command.stdout(File::options().write(true).open("/dev/full").unwrap());
    assert_eq!(command.status().unwrap().code(), Some(14));
}

#[test]
fn a_photo_is_turned_and_forgets_its_place() {
    let (photos, folder) = photos("turned");
    // Where the four quarters go, by the definition of EXIF.
    for (orientation, size, corners) in [
        (1, (60, 40), [RED, GREEN, BLUE, WHITE]),
        (3, (60, 40), [WHITE, BLUE, GREEN, RED]),
        (6, (40, 60), [BLUE, RED, WHITE, GREEN]),
        (8, (40, 60), [GREEN, WHITE, RED, BLUE]),
    ] {
        let upload = from_camera(&jpeg((60, 40), quarters((60, 40))), orientation);
        let name = take(&photos, &upload).unwrap();
        let picture = read(&photos, &name);
        assert_eq!(picture.size, size, "{orientation}");
        assert!(is_near(picture.corners, corners), "{orientation}");
        let stored = fs::read(folder.join(name)).unwrap();
        for trace in [&b"Exif"[..], b"eXIf", b"52.52"] {
            assert!(!stored.windows(trace.len()).any(|part| part == trace));
        }
    }
}

#[test]
fn a_clear_picture_lies_on_white() {
    let (photos, _) = photos("clear");
    for (pixel, expected) in [([255, 0, 0, 0], WHITE), ([255, 0, 0, 102], [255, 153, 153])] {
        let upload = file((20, 20), pixel.repeat(400), OutputFormat::Png);
        let name = take(&photos, &upload).unwrap();
        assert!(is_near(read(&photos, &name).corners, [expected; 4]));
    }
}

#[test]
fn what_is_no_good_picture_is_refused_and_leaves_nothing() {
    let (photos, folder) = photos("refused");
    let size = (60, 40);
    let good = jpeg(size, noise(size));
    let png = file(size, noise(size), OutputFormat::Png);
    let changed = |file: &[u8], at: usize, bytes: &[u8]| {
        let mut file = file.to_vec();
        file[at..at + bytes.len()].copy_from_slice(bytes);
        file
    };
    // Height and width.
    let sized = |sides: [u16; 2]| {
        let [height, width] = sides.map(u16::to_be_bytes);
        changed(&good, size_in(&good), &[height, width].concat())
    };
    let above = (MOST_PIXELS / 2000 + 1) as u16;
    // PNG checks its header, but the size is refused before.
    let huge = changed(&png, 16, &[0x7f, 0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff]);
    for (what, upload, expected) in [
        ("nothing", vec![], Refusal::NotAPicture),
        (
            "SVG",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
            Refusal::NotAPicture,
        ),
        (
            "HEIC",
            b"\0\0\0\x18ftypheic\0\0\0\0".to_vec(),
            Refusal::NotAPicture,
        ),
        (
            "GIF",
            b"GIF89a\x01\0\x01\0\0\0\0".to_vec(),
            Refusal::NotAPicture,
        ),
        (
            "half a JPEG",
            good[..good.len() / 2].to_vec(),
            Refusal::Damaged,
        ),
        ("the start of a JPEG", good[..10].to_vec(), Refusal::Damaged),
        (
            "half a PNG",
            png[..png.len() / 2].to_vec(),
            Refusal::Damaged,
        ),
        (
            "a changed PNG",
            changed(&png, 100, b"changed"),
            Refusal::Damaged,
        ),
        (
            "a PNG that ends early",
            png[..20].to_vec(),
            Refusal::Damaged,
        ),
        ("a flat JPEG", sized([0, 60]), Refusal::Damaged),
        ("a large JPEG", sized([above, 2000]), Refusal::TooManyPixels),
        ("a long JPEG", sized([10, 8193]), Refusal::TooManyPixels),
        ("a huge JPEG", sized([u16::MAX; 2]), Refusal::TooManyPixels),
        ("a huge PNG", huge, Refusal::TooManyPixels),
    ] {
        assert_eq!(take(&photos, &upload), Err(expected), "{what}");
        assert_eq!(files(&folder), [""; 0], "{what}");
    }
}

#[test]
fn the_longest_file_is_the_limit() {
    let (photos, folder) = photos("long");
    assert_eq!(
        take_with(&photos, program(), io::repeat(0xff)),
        Err(Refusal::TooManyBytes)
    );
    assert_eq!(files(&folder), [""; 0]);
    // What follows the picture does not count as damage.
    let mut upload = jpeg((60, 40), quarters((60, 40)));
    upload.resize(MOST_BYTES as usize, 0);
    assert!(take(&photos, &upload).is_ok());
}

/// Turned, it takes the most memory.
#[test]
fn the_largest_picture_fits_into_the_memory_of_a_job() {
    let (photos, _) = photos("largest");
    let size = (2000, MOST_PIXELS as u32 / 2000);
    let upload = from_camera(&jpeg(size, noise(size)), 6);
    let name = take(&photos, &upload).unwrap();
    let mut request = request(r#"<img src="photo" style="width:100vw;height:100vh">"#);
    (request.surface.width, request.surface.height) = (1600, 1200);
    request.output = Output::Frame;
    let photo = Photo {
        file: Box::new(photos.open(&name).unwrap()),
        look: look(),
    };
    assert!(run_job_with(program(), &request, photo).is_ok());
}

/// Larger than the panel, a photo in the page would need the most: it is made smaller for its size,
/// not for the part that is seen.
#[test]
fn a_photo_placed_by_hand_fits_into_the_memory_of_a_job() {
    let (photos, _) = photos("placed");
    let plugin = open("photos").unwrap();
    for size in [
        (2000, MOST_PIXELS as u32 / 2000),
        (1000, MOST_PIXELS as u32 / 1000),
        (LONGEST_SIDE, MOST_PIXELS as u32 / LONGEST_SIDE),
        (MOST_PIXELS as u32 / LONGEST_SIDE, LONGEST_SIDE),
    ] {
        let name = take(&photos, &jpeg(size, noise(size))).unwrap();
        for panel in [(800, 480), (480, 800), (1600, 1200)] {
            for zoom in [0.01, 1.0, 1.02, 1.25, 1.5, 9.0] {
                let mut request = request(&plugin.template);
                (request.surface.width, request.surface.height) = panel;
                request.output = Output::Frame;
                let fit = Fit::Hand {
                    x: 0.3,
                    y: 0.6,
                    size: zoom,
                };
                let state = json!({ "fits": { &*name: fit } });
                let state = state.as_object().unwrap();
                let facts = PhotoFacts::new(&name, (1, 1), size, panel, state);
                request.data.insert("photos".to_owned(), json!(facts));
                let photo = Photo {
                    file: Box::new(photos.open(&name).unwrap()),
                    look: look(),
                };
                let drawn = run_job_with(program(), &request, photo);
                assert!(drawn.is_ok(), "{size:?} {panel:?} {zoom}: {drawn:?}");
            }
        }
    }
}

/// A progressive JPEG with full colour is the kind that needs the most.
#[test]
fn the_longest_file_with_the_largest_picture_fits_into_the_memory_of_a_job() {
    let (photos, _) = photos("greedy");
    let (width, height) = (2000, MOST_PIXELS as usize / 2000);
    let [h1, h0] = (height as u16).to_be_bytes();
    let [w1, w0] = (width as u16).to_be_bytes();
    let mut code = [0; 18];
    code[1] = 1; // one code of one bit, for "as grey as the block before"
    let bits = 3 * (width / 8) * (height / 8);
    let jpeg = [
        &b"\xff\xd8\xff\xdb\0\x43\0"[..],
        &[1; 64],
        b"\xff\xc2\0\x11\x08",
        &[h1, h0, w1, w0],
        b"\x03\x01\x11\0\x02\x11\0\x03\x11\0\xff\xc4\0\x14",
        &code,
        b"\xff\xda\0\x0c\x03\x01\0\x02\0\x03\0\0\0\0",
        &vec![0; bits.div_ceil(8)],
        b"\xff\xd9",
    ]
    .concat();
    let mut upload = from_camera(&jpeg, 6);
    upload.resize(MOST_BYTES as usize, 0);
    assert_eq!(take(&photos, &upload), Ok("000001.png".to_owned()));
}

#[test]
fn a_broken_upload_or_program_leaves_nothing() {
    struct Cut;
    impl Read for Cut {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("the phone went away"))
        }
    }
    let (photos, folder) = photos("broken");
    let error = take_with(&photos, program(), Cut).unwrap_err();
    assert!(error.to_string().contains("the phone went away"), "{error}");
    let upload = jpeg((60, 40), quarters((60, 40)));
    let crashed = take_with(&photos, Path::new("/usr/bin/false"), &upload[..]);
    assert_eq!(crashed, Err(Refusal::Failed(JobError::Crashed)));
    assert_eq!(files(&folder), [""; 0]);
}

#[test]
fn a_slow_upload_does_not_hold_up_others() {
    let (photos, _) = photos("slow");
    let photos = Arc::new(photos);
    let upload = jpeg((60, 40), quarters((60, 40)));
    let (phone, slow) = io::pipe().unwrap();
    let waiting = {
        let photos = Arc::clone(&photos);
        thread::spawn(move || take_with(&photos, program(), phone))
    };
    (&slow).write_all(&upload[..100]).unwrap();
    thread::sleep(Duration::from_millis(200)); // until it waits for more
    let (sender, receiver) = mpsc::channel();
    let other = upload.clone();
    thread::spawn(move || sender.send(take(&photos, &other)));
    let other = receiver.recv_timeout(Duration::from_secs(5));
    (&slow).write_all(&upload[100..]).unwrap();
    drop(slow);
    assert_eq!(other, Ok(Ok("000001.png".to_owned())));
    assert_eq!(waiting.join().unwrap(), Ok("000002.png".to_owned()));
}

#[test]
fn names_do_not_lead_out_of_the_folder() {
    let data = Path::new(env!("CARGO_TARGET_TMPDIR"));
    for id in ["", ".", "..", "../weather", "a/b", "/etc"] {
        assert!(Photos::new(data, id).is_err(), "{id}");
    }
    let (photos, folder) = photos("names");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("../../secret.png"), "secret").unwrap();
    for name in ["../../secret.png", "000001.png", ""] {
        assert!(photos.open(name).is_err(), "{name}");
    }
}

#[test]
fn the_browser_knows_the_limits() {
    let script = include_str!("../pages/photo.js").replace('_', "");
    assert!(script.contains(&format!("MOSTPIXELS = {MOST_PIXELS};")));
    assert!(script.contains(&format!("LONGESTSIDE = {LONGEST_SIDE};")));
}

fn look() -> Look {
    Look {
        colors: known()[0].colors().to_vec(),
        profile: Profile::Natural,
    }
}

#[test]
fn a_page_shows_a_photo_in_measured_colours() {
    let (photos, _) = photos("drawn");
    // Left and right of the middle square, the picture is green.
    let color = |x| {
        if (30..90).contains(&x) {
            [200, 160, 140, 255]
        } else {
            [0, 160, 0, 255]
        }
    };
    let rgba = (0..60).flat_map(|_| (0..120).flat_map(color)).collect();
    let name = take(&photos, &file((120, 60), rgba, OutputFormat::Png)).unwrap();
    let draw = |fit: &str, output| {
        let mut request = request(&format!(
            r#"<img src="photo" style="display:block;width:100vw;height:100vh;object-fit:{fit}">"#
        ));
        (request.surface.width, request.surface.height) = (100, 100);
        request.output = output;
        let photo = Photo {
            file: Box::new(photos.open(&name).unwrap()),
            look: look(),
        };
        let (reply, picture) = run_job_with(program(), &request, photo).unwrap();
        assert_eq!(reply.problems, [""; 0]);
        picture
    };
    let pixel = |rgba: &[u8], x: usize, y: usize| [0, 1, 2].map(|i| rgba[4 * (y * 100 + x) + i]);

    let cropped = draw("cover", Output::Rgba);
    assert_eq!(pixel(&cropped, 5, 5), [200, 160, 140]);
    let whole = draw("contain", Output::Rgba);
    assert_eq!(pixel(&whole, 50, 5), WHITE);
    assert_eq!(pixel(&whole, 50, 50), [200, 160, 140]);
    assert_eq!(pixel(&whole, 5, 50), GREEN);

    for (fit, page) in [("cover", cropped), ("contain", whole)] {
        let expected = dither_photo(&page, 100, Palette::Spectra6, &look());
        assert!(draw(fit, Output::Frame) == expected.pixels, "{fit}");
    }
}

#[test]
fn only_the_photo_may_reach_over_the_edge() {
    let (photos, _) = photos("over");
    let name = take(
        &photos,
        &file((40, 20), [0, 160, 0, 255].repeat(800), OutputFormat::Png),
    );
    let name = name.unwrap();
    let large = r#"<img src="photo" style="position:absolute;left:-50px;top:-9px;width:500px;height:250px">"#;
    let text = r#"<p style="white-space:nowrap;margin:0 0 0 95px">———</p>"#;
    let problems = |html: &str| {
        let mut request = request(html);
        (request.surface.width, request.surface.height) = (100, 100);
        let photo = Photo {
            file: Box::new(photos.open(&name).unwrap()),
            look: look(),
        };
        run_job_with(program(), &request, photo).unwrap().0.problems
    };
    assert_eq!(problems(large), [""; 0]);
    let found = problems(&format!("{large}{text}"));
    assert!(
        found.len() == 1 && found[0].ends_with("on the right"),
        "{found:?}"
    );
}

#[test]
fn a_damaged_photo_or_none_does_not_draw() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("photos-bad");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("bad.png"), "no picture").unwrap();
    let request = request(r#"<img src="photo">"#);
    let photo = Photo {
        file: Box::new(File::open(folder.join("bad.png")).unwrap()),
        look: look(),
    };
    let error = run_job_with(program(), &request, photo).unwrap_err();
    assert_eq!(error.to_string(), "the photo cannot be read");
    let (reply, _) = run_job(program(), &request).unwrap();
    assert_eq!(reply.problems, ["missing picture: photo"]);
}
