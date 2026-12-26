use crate::frame::{Frame, Square};

const CELLS: usize = 24;
/// Cooldowns darken a pie slice of the icon, so slices are compared separately.
const SLICES: usize = 8;

/// An icon (or a slot on screen) reduced to what can be compared.
#[derive(Clone)]
pub struct Print {
    /// Colours of the cells in use, grouped by pie slice.
    slices: [Vec<[f32; 3]>; SLICES],
}

/// The cells compared, as (cell index, slice): inside the circle that round (active) items are cut
/// to, and clear of the tier flag in the top-right corner.
fn cells() -> impl Iterator<Item = (usize, usize)> {
    (0..CELLS * CELLS).filter_map(|i| {
        let at = |n: usize| (n as f32 + 0.5) / CELLS as f32 - 0.5;
        let (x, y) = (at(i % CELLS), at(i / CELLS));
        if x.hypot(y) > 0.46 || x - y > 0.42 {
            return None;
        }
        let turn = y.atan2(x) / std::f32::consts::TAU + 0.5;
        Some((i, ((turn * SLICES as f32) as usize).min(SLICES - 1)))
    })
}

impl Print {
    pub fn new(frame: &Frame, square: Square) -> Self {
        let colours = frame.sample(square, CELLS);
        let mut slices: [Vec<[f32; 3]>; SLICES] = Default::default();
        for (cell, slice) in cells() {
            slices[slice].push(colours[cell]);
        }
        Self { slices }
    }

    /// All its numbers, from 0 to 1.
    pub fn numbers(&self) -> impl Iterator<Item = f32> {
        self.slices.iter().flatten().flatten().copied()
    }

    /// Back from `numbers`. None when there aren't enough.
    pub fn from_numbers(numbers: &mut impl Iterator<Item = f32>) -> Option<Self> {
        let mut slices: [Vec<[f32; 3]>; SLICES] = Default::default();
        for (s, slice) in slices.iter_mut().enumerate() {
            for _ in cells().filter(|(_, of)| *of == s) {
                slice.push([numbers.next()?, numbers.next()?, numbers.next()?]);
            }
        }
        Some(Self { slices })
    }

    /// How much the picture varies: an empty slot is nearly flat.
    pub fn contrast(&self) -> f32 {
        let all: Vec<f32> = self.slices.iter().flatten().map(|c| (c[0] + c[1] + c[2]) / 3.0).collect();
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        (all.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / all.len() as f32).sqrt()
    }

    /// 1 = same picture, around 0 = unrelated. Ignores brightness and contrast, over the whole
    /// icon or slice by slice (for icons on cooldown), whichever fits better.
    pub fn similarity(&self, other: &Print) -> f32 {
        let pairs = |s: usize| self.slices[s].iter().zip(&other.slices[s]);
        let whole = correlation((0..SLICES).flat_map(pairs));
        // A slice with little in it says little: weigh it by the reference's detail.
        let (mut sum, mut weights) = (0.0, 0.0);
        for (s, reference) in other.slices.iter().enumerate() {
            let weight = spread(reference);
            sum += correlation(pairs(s)) * weight;
            weights += weight;
        }
        whole.max(if weights > 0.0 { sum / weights } else { 0.0 })
    }
}

fn spread(colours: &[[f32; 3]]) -> f32 {
    let n = (colours.len() * 3) as f32;
    let mean = colours.iter().flatten().sum::<f32>() / n;
    (colours.iter().flatten().map(|v| (v - mean).powi(2)).sum::<f32>() / n).sqrt()
}

/// Pearson correlation over all three channels together.
fn correlation<'a>(pairs: impl Iterator<Item = (&'a [f32; 3], &'a [f32; 3])>) -> f32 {
    let (mut n, mut a, mut b, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in pairs.flat_map(|(x, y)| x.iter().zip(y)) {
        n += 1.0;
        a += x;
        b += y;
        aa += x * x;
        bb += y * y;
        ab += x * y;
    }
    let spread = (n * aa - a * a) * (n * bb - b * b);
    if spread <= 1e-6 { 0.0 } else { (n * ab - a * b) / spread.sqrt() }
}
