//! Photos are reduced to the colours that a panel really shows, and in light instead of sRGB
//! values: from a distance the eye adds up the light of neighbouring pixels.

use serde::{Deserialize, Serialize};

use super::{Frame, Palette, nearest, target};

/// How photos look on a panel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    /// What each colour of the palette looks like, in sRGB.
    pub colors: Vec<[u8; 3]>,
    /// In percent: 0 is grey, 100 leaves the photo as it is.
    pub saturation: u16,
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
        Palette::Mono => reduce::<2>(source, row, look),
        Palette::Spectra6 => reduce::<6>(source, row, look),
    };
    Frame {
        width,
        height: (source.len() / row) as u32,
        palette,
        pixels,
    }
}

fn reduce<const N: usize>(source: &[[u8; 4]], row: usize, look: &Look) -> Vec<u8> {
    let colors: [[u8; 3]; N] = look.colors[..].try_into().expect("a colour for each");
    let colors = colors.map(|color| relative(color, colors[0], colors[1]));
    let targets = colors.map(|color| target(luma_and_chroma(color)));
    let light: [i32; 256] = std::array::from_fn(|value| to_light(value as u8, f64::from(WHITE)));
    let saturation = i32::from(look.saturation);
    // Sixteenths of an error, with a spare cell at both ends of a row.
    let mut errors = vec![[0; 3]; row + 2];
    let mut errors_below = errors.clone();
    let mut pixels = Vec::with_capacity(source.len());

    for line in source.chunks_exact(row) {
        for (x, &[r, g, b, _]) in line.iter().enumerate() {
            let color = saturated([r, g, b].map(|value| light[usize::from(value)]), saturation);
            let error = errors[x + 1];
            let wanted: [i32; 3] = std::array::from_fn(|channel| {
                (color[channel] + error[channel] / 16).clamp(-BEYOND, WHITE + BEYOND)
            });
            let index = nearest(luma_and_chroma(wanted), &targets);
            pixels.push(index);
            let chosen = colors[usize::from(index)];
            for channel in 0..3 {
                let error = wanted[channel] - chosen[channel];
                errors[x + 2][channel] += error * 7;
                errors_below[x][channel] += error * 3;
                errors_below[x + 1][channel] += error * 5;
                errors_below[x + 2][channel] += error;
            }
        }
        std::mem::swap(&mut errors, &mut errors_below);
        errors_below.fill([0; 3]);
    }
    pixels
}

/// The light of an sRGB value, `white` for the brightest.
fn to_light(value: u8, white: f64) -> i32 {
    let value = f64::from(value) / 255.0;
    let light = if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    };
    (light * white).round() as i32
}

/// The light of a panel's colour between that of its black and its white, to which the eye adapts.
fn relative(color: [u8; 3], black: [u8; 3], white: [u8; 3]) -> [i32; 3] {
    const FINE: f64 = (1 << 16) as f64;
    std::array::from_fn(|channel| {
        let [color, black, white] =
            [color, black, white].map(|color| to_light(color[channel], FINE));
        (color - black) * WHITE / (white - black)
    })
}

fn saturated(color: [i32; 3], percent: i32) -> [i32; 3] {
    let [r, g, b] = color;
    let grey = (54 * r + 183 * g + 19 * b) >> 8; // the luminance of BT.709
    color.map(|light| (grey + (light - grey) * percent / 100).clamp(0, WHITE))
}

/// Chroma counts three times as much as for pages. Greys are then made of black and white, and not
/// of red, green and blue, which would tint them as soon as a panel differs from the measured one.
fn luma_and_chroma([r, g, b]: [i32; 3]) -> [i32; 3] {
    let y = (77 * r + 150 * g + 29 * b) >> 8;
    [y, ((b - y) * 3 * 166) >> 8, ((r - y) * 3 * 210) >> 8]
}
