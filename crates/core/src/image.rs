//! Reduces pictures to the few colours that a panel can show.

use serde::{Deserialize, Serialize};

use crate::settings::Turn;

mod photo;

pub use photo::{Look, Profile, dither_photo};

/// The colours of a panel. A picture for it holds their indexes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Palette {
    Mono,
    Bwr,
    Bwy,
    Bwry,
    Spectra6,
    Acep7,
}

impl Palette {
    pub fn colors(self) -> &'static [[u8; 3]] {
        match self {
            Palette::Mono => &MONO,
            Palette::Bwr => &BWR,
            Palette::Bwy => &BWY,
            Palette::Bwry => &BWRY,
            Palette::Spectra6 => &SPECTRA6,
            Palette::Acep7 => &ACEP7,
        }
    }

    /// The names of its colours, in their order.
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Palette::Mono => &NAMES[..2],
            Palette::Bwr => &["black", "white", "red"],
            Palette::Bwy => &NAMES[..3],
            Palette::Bwry => &NAMES[..4],
            Palette::Spectra6 => &NAMES[..6],
            Palette::Acep7 => &NAMES,
        }
    }
}

const NAMES: [&str; 7] = ["black", "white", "yellow", "red", "blue", "green", "orange"];

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const GREEN: [u8; 3] = [0, 255, 0];
const ORANGE: [u8; 3] = [255, 128, 0];

const MONO: [[u8; 3]; 2] = [BLACK, WHITE];
const BWR: [[u8; 3]; 3] = [BLACK, WHITE, RED];
const BWY: [[u8; 3]; 3] = [BLACK, WHITE, YELLOW];
const BWRY: [[u8; 3]; 4] = [BLACK, WHITE, YELLOW, RED];
const SPECTRA6: [[u8; 3]; 6] = [BLACK, WHITE, YELLOW, RED, BLUE, GREEN];
const ACEP7: [[u8; 3]; 7] = [BLACK, WHITE, YELLOW, RED, BLUE, GREEN, ORANGE];

/// A picture in the colours of a panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub palette: Palette,
    /// One palette index per pixel, row by row.
    pub pixels: Vec<u8>,
}

/// What is around a page on the panel, in dots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

impl Frame {
    /// The same picture with white around it.
    pub fn with_edge(&self, edge: Edge) -> Frame {
        let width = edge.left + self.width + edge.right;
        let height = edge.top + self.height + edge.bottom;
        let mut pixels = vec![1; (width * height) as usize]; // white in every palette
        let rows = pixels.chunks_exact_mut(width as usize);
        let own = self.pixels.chunks_exact(self.width as usize);
        for (row, own) in rows.skip(edge.top as usize).zip(own) {
            row[edge.left as usize..][..own.len()].copy_from_slice(own);
        }
        Frame {
            width,
            height,
            palette: self.palette,
            pixels,
        }
    }

    /// Opaque RGBA, for looking at on a screen.
    pub fn rgba(&self) -> Vec<u8> {
        let colors = self.palette.colors();
        self.pixels
            .iter()
            .flat_map(|&index| {
                let [r, g, b] = colors[usize::from(index)];
                [r, g, b, 255]
            })
            .collect()
    }

    /// The same picture in the rows of a panel that hangs turned.
    pub fn turned(&self, turn: Turn) -> Frame {
        let (width, height) = (self.width as usize, self.height as usize);
        let at = |x: usize, y: usize| self.pixels[y * width + x];
        let pixels = match turn {
            Turn::None => self.pixels.clone(),
            Turn::Half => self.pixels.iter().rev().copied().collect(),
            Turn::Right => (0..width)
                .rev()
                .flat_map(|x| (0..height).map(move |y| at(x, y)))
                .collect(),
            Turn::Left => (0..width)
                .flat_map(|x| (0..height).rev().map(move |y| at(x, y)))
                .collect(),
        };
        let (width, height) = turn.size(self.width, self.height);
        Frame {
            width,
            height,
            palette: self.palette,
            pixels,
        }
    }
}

/// Floyd–Steinberg dithering that leaves flat colours and the edges of text alone.
/// Alpha is ignored: the picture must be opaque.
///
/// # Panics
///
/// If `width` is 0 or `rgba` does not consist of whole rows.
pub fn dither(rgba: &[u8], width: u32, palette: Palette) -> Frame {
    let row = width as usize;
    assert!(
        row > 0 && rgba.len().is_multiple_of(4 * row),
        "a picture needs whole rows"
    );
    let (source, _) = rgba.as_chunks::<4>();
    // Each palette gets its own copy of the loops, which the compiler can then unroll.
    let pixels = match palette {
        Palette::Mono => reduce(source, row, &MONO),
        Palette::Bwr => reduce(source, row, &BWR),
        Palette::Bwy => reduce(source, row, &BWY),
        Palette::Bwry => reduce(source, row, &BWRY),
        Palette::Spectra6 => reduce(source, row, &SPECTRA6),
        Palette::Acep7 => reduce(source, row, &ACEP7),
    };
    Frame {
        width,
        height: (source.len() / row) as u32,
        palette,
        pixels,
    }
}

/// Marks a pixel whose source is not a colour of the palette, until the whole picture is done.
const MIXED: u8 = 0x80;

fn reduce<const N: usize>(source: &[[u8; 4]], row: usize, colors: &[[u8; 3]; N]) -> Vec<u8> {
    let targets = colors.map(|color| target(ycc(color.map(i32::from))));
    let mut pixels: Vec<u8> = source
        .iter()
        .map(|&[r, g, b, _]| flat_index([r, g, b], colors).unwrap_or(MIXED))
        .collect();
    // Sixteenths of an error, with a spare cell at both ends of a row.
    let mut errors = vec![[0; 3]; row + 2];
    let mut errors_below = errors.clone();

    for (y, line) in source.chunks_exact(row).enumerate() {
        for (x, &[r, g, b, _]) in line.iter().enumerate() {
            let i = y * row + x;
            if pixels[i] < MIXED {
                continue;
            }
            let color = [r, g, b].map(i32::from);
            if touches_flat(&pixels, row, x, i) {
                pixels[i] = MIXED | nearest(ycc(color), &targets);
                continue;
            }
            let wanted = add_error(color, errors[x + 1]);
            let index = nearest(ycc(wanted), &targets);
            pixels[i] = MIXED | index;
            let chosen = colors[usize::from(index)].map(i32::from);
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
    for pixel in &mut pixels {
        *pixel &= !MIXED;
    }
    pixels
}

/// The index of a pixel that has a colour of the palette.
fn flat_index(color: [u8; 3], colors: &[[u8; 3]]) -> Option<u8> {
    let index = colors.iter().position(|c| *c == color)?;
    Some(index as u8)
}

/// Whether a pixel beside, above or below has a colour of the palette. Then this one is the edge of
/// a shape, where a passing error would leave specks.
fn touches_flat(pixels: &[u8], row: usize, x: usize, i: usize) -> bool {
    (x > 0 && pixels[i - 1] < MIXED)
        || (x + 1 < row && pixels[i + 1] < MIXED)
        || (i >= row && pixels[i - row] < MIXED)
        || (i + row < pixels.len() && pixels[i + row] < MIXED)
}

fn add_error(color: [i32; 3], error: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|channel| (color[channel] + error[channel] / 16).clamp(0, 255))
}

/// The index of the closest target; the lower one of two that are equally close.
fn nearest<const N: usize>([y, b, r]: [i32; 3], targets: &[[i32; 4]; N]) -> u8 {
    // The square of the distance without the squares of `wanted`, which are the same for all.
    let distance = |&[ty, tb, tr, squares]: &[i32; 4]| squares - (y * ty + b * tb + r * tr);
    (0u8..)
        .zip(targets)
        .min_by_key(|&(_, target)| distance(target))
        .map_or(0, |(index, _)| index)
}

/// A colour of the palette for `nearest`: twice its luma and chroma, and the sum of their squares.
fn target([y, b, r]: [i32; 3]) -> [i32; 4] {
    [2 * y, 2 * b, 2 * r, y * y + b * b + r * r]
}

/// Luma and stretched chroma (BT.601). In plain RGB, grey edges of black text pick up coloured
/// specks, and without the stretch the dark yellow between yellow and black is nearest to green.
fn ycc([r, g, b]: [i32; 3]) -> [i32; 3] {
    let y = (77 * r + 150 * g + 29 * b) >> 8;
    [y, ((b - y) * 166) >> 8, ((r - y) * 210) >> 8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_picture() {
        let turned = |width, pixels: &[u8], turn| {
            let frame = Frame {
                width,
                height: pixels.len() as u32 / width,
                palette: Palette::Spectra6,
                pixels: pixels.to_vec(),
            };
            let turned = frame.turned(turn);
            (turned.width, turned.height, turned.pixels)
        };
        let tall = [0, 1, 2, 3, 4, 5];
        assert_eq!(turned(2, &tall, Turn::None), (2, 3, tall.to_vec()));
        assert_eq!(
            turned(2, &tall, Turn::Right),
            (3, 2, vec![1, 3, 5, 0, 2, 4])
        );
        assert_eq!(turned(2, &tall, Turn::Left), (3, 2, vec![4, 2, 0, 5, 3, 1]));
        assert_eq!(turned(3, &tall, Turn::Half), (3, 2, vec![5, 4, 3, 2, 1, 0]));
    }

    const SIX_COLORS: [u32; 6] = [0x000000, 0xffffff, 0xffff00, 0xff0000, 0x0000ff, 0x00ff00];

    fn rgba(colors: &[u32]) -> Vec<u8> {
        colors
            .iter()
            .flat_map(|color| (color << 8 | 0xff).to_be_bytes())
            .collect()
    }

    fn greys(values: &[u8]) -> Vec<u8> {
        values.iter().flat_map(|&v| [v, v, v, 255]).collect()
    }

    #[test]
    fn palette_colours_stay_as_they_are() {
        let source = rgba(&SIX_COLORS);
        let frame = dither(&source, 6, Palette::Spectra6);
        assert_eq!((frame.width, frame.height), (6, 1));
        assert_eq!(frame.pixels, [0, 1, 2, 3, 4, 5]);
        assert_eq!(frame.rgba(), source);
    }

    #[test]
    fn a_flat_grey_becomes_a_pattern() {
        let dark = dither(&greys(&[64; 12]), 4, Palette::Mono);
        assert_eq!((dark.width, dark.height), (4, 3));
        assert_eq!(dark.pixels, [0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0]);
        let middle = dither(&greys(&[128; 8]), 4, Palette::Mono);
        assert_eq!(middle.pixels, [1, 0, 1, 0, 0, 1, 0, 1]);
    }

    #[test]
    fn an_edge_neither_gives_nor_takes_an_error() {
        // In a row, and in a column.
        for width in [4, 1] {
            let after = dither(&greys(&[0, 128, 128, 128]), width, Palette::Mono);
            assert_eq!(after.pixels, [0, 1, 1, 0], "width {width}");
        }
        for width in [3, 1] {
            let before = dither(&greys(&[128, 128, 0]), width, Palette::Mono);
            assert_eq!(before.pixels, [1, 1, 0], "width {width}");
        }
    }

    #[test]
    fn edges_of_coloured_shapes_get_no_specks() {
        let grey = dither(&greys(&[0, 127, 255]), 3, Palette::Spectra6);
        assert_eq!(grey.pixels, [0, 0, 1]);
        let yellow = dither(&rgba(&[0x000000, 0x808000, 0xffff00]), 3, Palette::Spectra6);
        assert_eq!(yellow.pixels, [0, 2, 2]);
    }

    #[test]
    fn a_photo_spreads_its_errors_exactly() {
        let source: Vec<u8> = (0..4)
            .flat_map(|y| (0..8).map(move |x| (x, y)))
            .flat_map(|(x, y)| [20 + x * 200 / 7, 40 + y * 160 / 3, 200 - x * 150 / 7, 255])
            .map(|value| value as u8)
            .collect();
        #[rustfmt::skip]
        let expected = [
            4, 0, 4, 0, 3, 0, 3, 3,
            4, 1, 0, 1, 4, 1, 3, 1,
            5, 4, 1, 0, 1, 0, 2, 3,
            1, 5, 1, 5, 1, 5, 1, 2,
        ];
        assert_eq!(dither(&source, 8, Palette::Spectra6).pixels, expected);
    }

    #[test]
    fn the_nearest_colour_has_the_smallest_distance() {
        let targets = SPECTRA6.map(|color| target(ycc(color.map(i32::from))));
        for i in 0..52_i32.pow(3) {
            let wanted = [i % 52, i / 52 % 52, i / 52 / 52].map(|v| v * 5);
            let distance = |color: &[u8; 3]| -> i32 {
                let (a, b) = (ycc(wanted), ycc(color.map(i32::from)));
                (0..3).map(|channel| (a[channel] - b[channel]).pow(2)).sum()
            };
            let closest = (0u8..6).min_by_key(|&index| distance(&SPECTRA6[usize::from(index)]));
            assert_eq!(Some(nearest(ycc(wanted), &targets)), closest, "{wanted:?}");
        }
    }

    #[test]
    fn rows_do_not_touch_at_their_ends() {
        let above = dither(&greys(&[128, 128, 0, 128, 128, 128]), 3, Palette::Mono);
        assert_eq!(above.pixels, [1, 1, 0, 0, 1, 1]);
        let below = dither(&greys(&[128, 128, 128, 0, 128, 128]), 3, Palette::Mono);
        assert_eq!(below.pixels, [1, 1, 0, 0, 1, 1]);
    }

    #[test]
    #[should_panic = "whole rows"]
    fn an_incomplete_pixel_is_refused() {
        dither(&[0; 7], 1, Palette::Mono);
    }
}
