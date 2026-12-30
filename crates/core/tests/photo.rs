//! Photos in the measured colours of a panel.

use inkberry_core::image::{Look, Palette, dither_photo};
use inkberry_core::panel::Description;

const INKY: &str = include_str!("../../../panels/inky-impression-7.3-e673.toml");

fn inky(saturation: u16) -> Look {
    let colors = Description::parse(INKY).unwrap().colors().to_vec();
    Look { colors, saturation }
}

fn pure(palette: Palette) -> Look {
    let colors = palette.colors().to_vec();
    Look {
        colors,
        saturation: 100,
    }
}

/// A picture of one colour, 40 pixels wide.
fn flat([r, g, b]: [u8; 3]) -> Vec<u8> {
    [r, g, b, 255].repeat(40 * 40)
}

fn light(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    match value <= 0.04045 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}

/// The light that a picture gives back, as a share of that of the panel's white.
fn seen(pixels: &[u8], look: &Look) -> [f64; 3] {
    let shades = |channel: usize| look.colors.iter().map(move |color| light(color[channel]));
    std::array::from_fn(|channel| {
        let shades: Vec<f64> = shades(channel).collect();
        let sum: f64 = pixels.iter().map(|&i| shades[usize::from(i)]).sum();
        (sum / pixels.len() as f64 - shades[0]) / (shades[1] - shades[0])
    })
}

#[test]
fn black_and_white_stay_whole() {
    let look = inky(100);
    for (color, index) in [([0; 3], 0), ([255; 3], 1)] {
        let frame = dither_photo(&flat(color), 40, Palette::Spectra6, &look);
        assert_eq!((frame.width, frame.height), (40, 40));
        assert_eq!(frame.pixels, [index; 1600]);
    }
}

#[test]
fn colours_that_the_panel_can_mix_are_met() {
    let (skin, sand, sage, dusk) = (
        [224, 172, 140],
        [210, 185, 150],
        [115, 128, 115],
        [90, 90, 110],
    );
    let look = inky(100);
    for color in [skin, sand, sage, dusk, [128; 3], [200; 3]] {
        let frame = dither_photo(&flat(color), 40, Palette::Spectra6, &look);
        let seen = seen(&frame.pixels, &look);
        for (wanted, seen) in color.map(light).into_iter().zip(seen) {
            assert!(
                (wanted - seen).abs() < 0.03,
                "{color:?}: {seen}, not {wanted}"
            );
        }
    }
}

/// Or they would have a tint on a panel that differs a little from the measured one.
#[test]
fn greys_are_made_of_black_and_white() {
    for shade in [60, 128, 200] {
        let frame = dither_photo(&flat([shade; 3]), 40, Palette::Spectra6, &inky(100));
        let mixed = frame.pixels.iter().filter(|&&index| index > 1).count();
        assert!(mixed < 80, "{shade}: {mixed} of 1600 in colour");
    }
}

#[test]
fn saturation_changes_colours_and_leaves_greys() {
    let dither = |color, look: &Look| {
        let frame = dither_photo(&flat(color), 40, Palette::Spectra6, look);
        seen(&frame.pixels, look)
    };
    let spread = |[r, _, b]: [f64; 3]| r - b;
    let skin = [200, 160, 135];
    let [none, less, all, more] = [0, 50, 100, 140].map(|s| spread(dither(skin, &inky(s))));
    assert!(none.abs() < 0.03, "{none}");
    assert!(
        none < less && less < all && all < more,
        "{less} {all} {more}"
    );
    assert_eq!(dither([150; 3], &inky(0)), dither([150; 3], &inky(200)));
}

#[test]
fn a_black_and_white_panel_shows_photos_too() {
    let look = pure(Palette::Mono);
    let grey = dither_photo(&flat([188; 3]), 40, Palette::Mono, &look);
    let white = grey.pixels.iter().filter(|&&index| index == 1).count();
    assert!((760..=840).contains(&white), "half the light: {white}");
}

#[test]
fn a_photo_is_dithered_exactly() {
    let source: Vec<u8> = (0..4)
        .flat_map(|y| (0..8).map(move |x| (x, y)))
        .flat_map(|(x, y)| [20 + x * 200 / 7, 40 + y * 160 / 3, 200 - x * 150 / 7, 255])
        .map(|value| value as u8)
        .collect();
    let frame = dither_photo(&source, 8, Palette::Spectra6, &inky(100));
    #[rustfmt::skip]
    let expected = [
        4, 4, 4, 4, 4, 3, 0, 3,
        4, 4, 4, 4, 4, 0, 3, 3,
        4, 4, 4, 4, 5, 0, 3, 0,
        5, 5, 5, 5, 5, 5, 5, 2,
    ];
    assert_eq!(frame.pixels, expected);
}

#[test]
fn measured_colours_fit_the_palette() {
    let with = |colors: &str| {
        let line = INKY.lines().find(|line| line.starts_with("measured"));
        let line = line.expect("the file has measured colours");
        Description::parse(&INKY.replace(line, colors))
    };
    assert_eq!(with("").unwrap().colors(), Palette::Spectra6.colors());
    let error = with("measured = [[0, 0, 0], [9, 9, 9]]").unwrap_err();
    assert_eq!(error, "`measured`: the palette has 6 colours");
    let same = "measured = [[9, 0, 0], [9, 9, 9], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]]";
    assert_eq!(
        with(same).unwrap_err(),
        "`measured`: white is not brighter than black"
    );
}
