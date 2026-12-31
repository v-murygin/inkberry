//! Photos in the measured colours of a panel.

use inkberry_core::image::Profile::{self, Grainy, Natural, Pale, Smooth};
use inkberry_core::image::{Look, Palette, dither_photo};
use inkberry_core::panel::Description;

const INKY: &str = include_str!("../../../panels/inky-impression-7.3-e673.toml");
const WHITE: u8 = 1;
const BLUE: u8 = 4;
const GREEN: u8 = 5;

fn inky(profile: Profile) -> Look {
    let colors = Description::parse(INKY).unwrap().colors().to_vec();
    Look { colors, profile }
}

/// A picture of one colour, 40 pixels wide.
fn flat([r, g, b]: [u8; 3]) -> Vec<u8> {
    [r, g, b, 255].repeat(40 * 40)
}

/// What a flat colour is made of.
fn inks(color: [u8; 3], profile: Profile) -> Vec<u8> {
    dither_photo(&flat(color), 40, Palette::Spectra6, &inky(profile)).pixels
}

fn count(pixels: &[u8], ink: u8) -> usize {
    pixels.iter().filter(|&&index| index == ink).count()
}

fn light(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    match value <= 0.04045 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}

/// The light that a flat colour gives back, as a share of that of the panel's white.
fn seen(color: [u8; 3], profile: Profile) -> [f64; 3] {
    let (pixels, look) = (inks(color, profile), inky(profile));
    let shades = |channel: usize| look.colors.iter().map(move |color| light(color[channel]));
    std::array::from_fn(|channel| {
        let shades: Vec<f64> = shades(channel).collect();
        let sum: f64 = pixels.iter().map(|&i| shades[usize::from(i)]).sum();
        (sum / pixels.len() as f64 - shades[0]) / (shades[1] - shades[0])
    })
}

#[test]
fn black_and_white_stay_whole() {
    for profile in [Smooth, Grainy, Pale, Natural] {
        for (color, index) in [([0; 3], 0), ([255; 3], 1)] {
            let frame = dither_photo(&flat(color), 40, Palette::Spectra6, &inky(profile));
            assert_eq!((frame.width, frame.height), (40, 40));
            assert_eq!(frame.pixels, [index; 1600], "{profile:?}");
        }
    }
}

#[test]
fn natural_meets_the_colours_that_the_panel_can_mix() {
    let (skin, sand, sage, dusk) = (
        [205, 160, 135],
        [210, 185, 150],
        [115, 128, 115],
        [90, 90, 110],
    );
    for color in [skin, sand, sage, dusk, [128; 3], [200; 3]] {
        let seen = seen(color, Natural);
        for (wanted, seen) in color.map(light).into_iter().zip(seen) {
            assert!(
                (wanted - seen).abs() < 0.03,
                "{color:?}: {seen}, not {wanted}"
            );
        }
    }
}

/// Neither sky nor water may be made of the green ink, which is lighter than the blue one.
#[test]
fn blue_does_not_become_green() {
    for profile in [Smooth, Grainy, Natural] {
        for color in [[120, 170, 230], [0, 110, 230]] {
            let pixels = inks(color, profile);
            let (blue, green) = (count(&pixels, BLUE), count(&pixels, GREEN));
            assert!(
                blue > 1000 && green < 40,
                "{profile:?} {color:?}: {blue} blue, {green} green"
            );
        }
    }
}

#[test]
fn the_bright_ones_are_lighter_and_stronger_than_natural() {
    let skin = [170, 125, 105];
    let sum = |[r, g, b]: [f64; 3]| r + g + b;
    let strength = |[r, _, b]: [f64; 3]| r - b;
    let natural = seen(skin, Natural);
    for profile in [Smooth, Grainy] {
        let seen = seen(skin, profile);
        assert!(sum(seen) > sum(natural) * 1.1, "{profile:?}: {seen:?}");
        assert!(strength(seen) > strength(natural) * 1.2, "{profile:?}");
    }
}

/// They have the same colours. Dark greys are made of all inks, or of black with white dots.
#[test]
fn smooth_and_grainy_differ_in_grain() {
    let skin = [170, 125, 105];
    for (a, b) in seen(skin, Smooth).into_iter().zip(seen(skin, Grainy)) {
        assert!((a - b).abs() < 0.03, "{a} {b}");
    }
    let [smooth, grainy] = [Smooth, Grainy].map(|profile| {
        let pixels = inks([60; 3], profile);
        let colored = pixels.iter().filter(|&&index| index > WHITE).count();
        (colored, count(&pixels, WHITE))
    });
    assert!(smooth.0 > 400 && smooth.1 < grainy.1 / 2, "{smooth:?}");
    assert!(grainy.0 < 80 && grainy.1 > 80, "{grainy:?}");
}

#[test]
fn greys_have_no_tint() {
    for profile in [Smooth, Grainy, Natural] {
        for shade in [60, 128, 200] {
            let [r, g, b] = seen([shade; 3], profile);
            let tint = (r - g).abs().max((b - g).abs());
            assert!(tint < 0.02, "{profile:?} {shade}: {r} {g} {b}");
        }
    }
}

/// Bright areas become white, and everything is lighter than in the other profiles.
#[test]
fn pale_is_the_lightest() {
    assert_eq!(count(&inks([225; 3], Pale), WHITE), 1600);
    assert!(count(&inks([225; 3], Smooth), WHITE) < 1500);
    let green = |profile| seen([128; 3], profile)[1];
    assert!(green(Pale) > green(Smooth) && green(Smooth) > green(Natural));
}

/// The profiles are for the inks of a panel in colour.
#[test]
fn a_black_and_white_panel_has_one_way() {
    let pixels = |color, profile| {
        let look = Look::new(Palette::Mono, &[], profile);
        dither_photo(&flat(color), 40, Palette::Mono, &look).pixels
    };
    for profile in [Smooth, Grainy, Pale] {
        let color = [188, 180, 210];
        assert!(
            pixels(color, profile) == pixels(color, Natural),
            "{profile:?}"
        );
    }
    let white = count(&pixels([188; 3], Smooth), WHITE);
    assert!((760..=840).contains(&white), "half the light: {white}");
}

#[test]
fn a_photo_is_dithered_exactly() {
    let source: Vec<u8> = (0..4)
        .flat_map(|y| (0..8).map(move |x| (x, y)))
        .flat_map(|(x, y)| [20 + x * 200 / 7, 40 + y * 160 / 3, 200 - x * 150 / 7, 255])
        .map(|value| value as u8)
        .collect();
    #[rustfmt::skip]
    let expected = [
        (Smooth, [
            4, 4, 4, 0, 3, 3, 3, 3,
            4, 4, 4, 4, 3, 3, 3, 3,
            4, 4, 4, 1, 5, 1, 3, 2,
            4, 1, 5, 5, 5, 2, 3, 2,
        ]),
        (Grainy, [
            4, 4, 4, 0, 3, 3, 3, 3,
            4, 4, 4, 4, 3, 3, 3, 3,
            4, 4, 4, 5, 1, 3, 3, 2,
            4, 5, 5, 5, 5, 1, 2, 3,
        ]),
        (Pale, [
            4, 4, 4, 4, 3, 3, 3, 3,
            4, 4, 1, 4, 1, 3, 1, 3,
            5, 4, 5, 1, 5, 3, 5, 2,
            5, 1, 5, 1, 5, 1, 2, 2,
        ]),
        (Natural, [
            4, 4, 0, 0, 0, 3, 3, 3,
            4, 4, 4, 0, 0, 3, 3, 3,
            4, 5, 0, 0, 1, 0, 3, 3,
            4, 5, 5, 5, 5, 1, 2, 1,
        ]),
    ];
    for (profile, expected) in expected {
        let frame = dither_photo(&source, 8, Palette::Spectra6, &inky(profile));
        assert_eq!(frame.pixels, expected, "{profile:?}");
    }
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

#[test]
fn a_look_needs_a_colour_for_each_ink() {
    let six = inky(Pale).colors;
    assert_eq!(Look::new(Palette::Spectra6, &six, Pale), inky(Pale));
    let mono = Look::new(Palette::Mono, &six, Smooth);
    assert_eq!(mono.colors, Palette::Mono.colors());
    let unknown = Look::new(Palette::Spectra6, &[], Smooth);
    assert_eq!(unknown.colors, Palette::Spectra6.colors());
}

/// The colours of all palettes, in the order of the largest.
#[test]
fn every_palette_has_its_inks_in_every_profile() {
    let all = Palette::Acep7.colors();
    for palette in [
        Palette::Mono,
        Palette::Bwr,
        Palette::Bwy,
        Palette::Bwry,
        Palette::Spectra6,
        Palette::Acep7,
    ] {
        for profile in [Smooth, Grainy, Pale, Natural] {
            let colors = palette.colors().to_vec();
            let look = Look { colors, profile };
            for (ink, &color) in palette.colors().iter().enumerate() {
                assert!(all.contains(&color));
                let frame = dither_photo(&flat(color), 40, palette, &look);
                let same = count(&frame.pixels, ink as u8);
                let place = format!("{palette:?} {profile:?} {color:?}");
                assert!(same * 2 > frame.pixels.len(), "{place}: {same}");
            }
        }
    }
}
