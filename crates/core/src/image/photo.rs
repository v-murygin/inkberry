//! Photos are reduced to the colours that a panel really shows, and in light instead of sRGB
//! values: from a distance the eye adds up the light of neighbouring pixels.

use serde::{Deserialize, Serialize};

use super::{Frame, Palette, nearest, target};

/// How photos look on a panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// What each colour of the palette looks like, in sRGB.
    pub colors: Vec<[u8; 3]>,
    /// Counts on a panel with colours only.
    pub profile: Profile,
}

impl Look {
    /// `measured` are the colours of the panel. If it has not one for each of this palette, the pure
    /// ones count.
    pub fn new(palette: Palette, measured: &[[u8; 3]], profile: Profile) -> Look {
        let pure = palette.colors();
        let colors = match measured.len() == pure.len() {
            true => measured,
            false => pure,
        };
        Look {
            colors: colors.to_vec(),
            profile,
        }
    }
}

/// What a person chooses for photos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    /// Light, with strong colours and little grain.
    #[default]
    Smooth,
    /// The same colours, with white dots in deep black.
    Grainy,
    /// The lightest, with paler colours. Bright areas become white.
    Pale,
    /// The closest to the photo, and the darkest.
    Natural,
}

/// How a profile reduces a photo.
struct Way {
    /// The light of the photo to the power of this. Below 1 it becomes lighter, the dark parts most.
    curve: f64,
    /// In percent: 0 is grey, 100 leaves the photo as it is.
    saturation: i32,
    /// How much chroma counts beside luma, in tenths of what it does for pages. With much of it,
    /// greys are made of black and white. With less they are mixed of all inks, which gives less
    /// grain, but a tint on a panel that differs from the measured ones.
    chroma: i32,
    /// Every second row runs from the right to the left, or the mixed dots would stand in lines.
    both_ways: bool,
    /// Whether it counts in sRGB values and with `HALF_PURE`, which makes photos lighter.
    is_simple: bool,
}

impl Profile {
    pub const NAMES: [&str; 4] = ["smooth", "grainy", "pale", "natural"];

    #[rustfmt::skip]
    fn way(self) -> Way {
        let (curve, saturation, chroma, both_ways, is_simple) = match self {
            Profile::Smooth =>  (0.8, 140, 15, true,  false),
            Profile::Grainy =>  (0.8, 140, 30, false, false),
            Profile::Pale =>    (1.0, 100, 10, false, true),
            Profile::Natural => (1.0, 100, 30, false, false),
        };
        Way { curve, saturation, chroma, both_ways, is_simple }
    }
}

/// The inks as the driver of Pimoroni takes them if nobody says otherwise: halfway between its
/// SATURATED_PALETTE and the pure colours, in the order of the largest palette (inky 2.8.0, MIT:
/// inky/inky_e673.py, and inky/inky_uc8159.py for orange).
const HALF_PURE: [[u8; 3]; 7] = [
    [0, 0, 0],
    [208, 209, 210],
    [231, 222, 35],
    [205, 36, 37],
    [30, 29, 174],
    [29, 173, 35],
    [216, 123, 36],
];

fn half_pure(color: [u8; 3]) -> [u8; 3] {
    let mut all = Palette::Acep7.colors().iter();
    HALF_PURE[all
        .position(|&pure| pure == color)
        .expect("a colour of a palette")]
}

/// The light of white. Black is 0.
const WHITE: i32 = 4096;
/// How far errors may carry a pixel beyond black and white. Without it they never add up to a
/// yellow that is brighter than white; with more, bright areas cast shadows.
const BEYOND: i32 = WHITE / 2;

/// Floyd–Steinberg dithering, also of flat colours and edges: what `dither` does for text would
/// draw outlines around the black and white spots of a photo.
/// Alpha is ignored: the picture must be opaque.
///
/// # Panics
///
/// If `width` is 0, `rgba` does not consist of whole rows, or `look` has not a colour for each of
/// the palette.
pub fn dither_photo(rgba: &[u8], width: u32, palette: Palette, look: &Look) -> Frame {
    let row = width as usize;
    assert!(
        row > 0 && rgba.len().is_multiple_of(4 * row),
        "a picture needs whole rows"
    );
    let (source, _) = rgba.as_chunks::<4>();
    let pixels = match palette {
        Palette::Mono => {
            let way = Way {
                saturation: 0,
                ..Profile::Natural.way()
            };
            reduce::<2>(source, row, palette, &look.colors, &way)
        }
        Palette::Bwr | Palette::Bwy => {
            reduce::<3>(source, row, palette, &look.colors, &look.profile.way())
        }
        Palette::Bwry => reduce::<4>(source, row, palette, &look.colors, &look.profile.way()),
        Palette::Spectra6 => reduce::<6>(source, row, palette, &look.colors, &look.profile.way()),
        Palette::Acep7 => reduce::<7>(source, row, palette, &look.colors, &look.profile.way()),
    };
    Frame {
        width,
        height: (source.len() / row) as u32,
        palette,
        pixels,
    }
}

fn reduce<const N: usize>(
    source: &[[u8; 4]],
    row: usize,
    palette: Palette,
    colors: &[[u8; 3]],
    way: &Way,
) -> Vec<u8> {
    let whole = |value: f64| (value * f64::from(WHITE)).round() as i32;
    let (colors, light, beyond): ([[i32; 3]; N], [i32; 256], i32) = if way.is_simple {
        let value = |value: u8| whole(f64::from(value) / 255.0);
        let colors = std::array::from_fn(|ink| half_pure(palette.colors()[ink]).map(value));
        (colors, std::array::from_fn(|v| value(v as u8)), 0)
    } else {
        let colors: [[u8; 3]; N] = colors.try_into().expect("a colour for each");
        let colors = colors.map(|color| relative(color, colors[0], colors[1]));
        let light = |value| whole(to_light(value as u8).powf(way.curve));
        (colors, std::array::from_fn(light), BEYOND)
    };
    let targets = colors.map(|color| target(luma_and_chroma(color, way.chroma)));
    // Sixteenths of an error, with a spare cell at both ends of a row.
    let mut errors = vec![[0; 3]; row + 2];
    let mut errors_below = errors.clone();
    let mut pixels = vec![0; source.len()];

    for (y, line) in source.chunks_exact(row).enumerate() {
        let is_back = way.both_ways && y % 2 == 1;
        for step in 0..row {
            // `next` and `last` are the cells beside that of the pixel, which is `x + 1`.
            let (x, next, last) = match is_back {
                false => (step, step + 2, step),
                true => (row - 1 - step, row - 1 - step, row + 1 - step),
            };
            let [r, g, b, _] = line[x];
            let color = [r, g, b].map(|value| light[usize::from(value)]);
            let color = saturated(color, way.saturation);
            let error = errors[x + 1];
            let wanted: [i32; 3] = std::array::from_fn(|channel| {
                (color[channel] + error[channel] / 16).clamp(-beyond, WHITE + beyond)
            });
            let index = nearest(luma_and_chroma(wanted, way.chroma), &targets);
            pixels[y * row + x] = index;
            let chosen = colors[usize::from(index)];
            for channel in 0..3 {
                let error = wanted[channel] - chosen[channel];
                errors[next][channel] += error * 7;
                errors_below[last][channel] += error * 3;
                errors_below[x + 1][channel] += error * 5;
                errors_below[next][channel] += error;
            }
        }
        std::mem::swap(&mut errors, &mut errors_below);
        errors_below.fill([0; 3]);
    }
    pixels
}

/// The light of an sRGB value, 1 for the brightest.
fn to_light(value: u8) -> f64 {
    let value = f64::from(value) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// The light of a panel's colour between that of its black and its white, to which the eye adapts.
fn relative(color: [u8; 3], black: [u8; 3], white: [u8; 3]) -> [i32; 3] {
    const FINE: f64 = (1 << 16) as f64;
    std::array::from_fn(|channel| {
        let [color, black, white] =
            [color, black, white].map(|color| (to_light(color[channel]) * FINE).round() as i32);
        (color - black) * WHITE / (white - black)
    })
}

fn saturated(color: [i32; 3], percent: i32) -> [i32; 3] {
    let [r, g, b] = color;
    let grey = (54 * r + 183 * g + 19 * b) >> 8; // the luminance of BT.709
    color.map(|light| (grey + (light - grey) * percent / 100).clamp(0, WHITE))
}

/// `tenths`: see `Way::chroma`.
fn luma_and_chroma([r, g, b]: [i32; 3], tenths: i32) -> [i32; 3] {
    let y = (77 * r + 150 * g + 29 * b) >> 8;
    let chroma = |light, stretch| ((light - y) * tenths * stretch / 10) >> 8;
    [y, chroma(b, 166), chroma(r, 210)]
}
