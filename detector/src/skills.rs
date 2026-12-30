use crate::frame::{Frame, Square};
use crate::layout::Layout;
use serde::{Deserialize, Serialize};

const CELLS: usize = 28;
/// A hero counts when its four icons' mean similarity is at least this...
const SURE: f32 = 0.4;
/// ...and beats the second-best hero by this.
const LEAD: f32 = 0.12;
/// The bar is on screen when its discs' edges stand out this much, whatever is on the discs. Over two
/// whole streams, frames without a bar reached 0.46 and bars that couldn't be read started at 0.59.
const DISCS: f32 = 0.53;

/// Where the four skill icons are: seasonal events put frames around them that spread them out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bar {
    Match,
    MatchFestive,
    Shop,
    ShopFestive,
    /// Not a bar: the loading screen's page with the player's hero ("Joining the fight as...").
    Loading,
}

impl Bar {
    pub fn of(layout: Layout) -> [Bar; 2] {
        match layout {
            Layout::Match => [Bar::Match, Bar::MatchFestive],
            Layout::Shop => [Bar::Shop, Bar::ShopFestive],
        }
    }

    /// The same kind of bar in this layout.
    pub fn moved_to(self, layout: Layout) -> Bar {
        let festive = matches!(self, Bar::MatchFestive | Bar::ShopFestive);
        Bar::of(layout)[usize::from(festive)]
    }

    /// The icons' centres and size on a 2560x1440 frame (the picture, not the disc around it).
    /// extension/src/hud.ts has the same centres.
    fn icons(self) -> ([(f32, f32); 4], f32) {
        match self {
            Bar::Match => ([(1099.0, 1363.0), (1219.0, 1341.0), (1340.0, 1341.0), (1459.0, 1363.0)], 66.0),
            Bar::MatchFestive => ([(1073.0, 1365.0), (1211.0, 1343.0), (1349.0, 1343.0), (1487.0, 1365.0)], 60.0),
            Bar::Shop => ([(1130.0, 1377.0), (1230.0, 1377.0), (1330.0, 1377.0), (1430.0, 1377.0)], 56.0),
            Bar::ShopFestive => ([(1106.0, 1378.0), (1222.0, 1378.0), (1338.0, 1378.0), (1454.0, 1378.0)], 50.0),
            Bar::Loading => ([(396.0, 823.0), (528.0, 823.0), (660.0, 823.0), (798.0, 823.0)], 73.0),
        }
    }

    /// The radius of the discs around the icons.
    fn radius(self) -> f32 {
        match self {
            Bar::Match => 46.0,
            Bar::MatchFestive => 38.0,
            Bar::Shop => 39.0,
            Bar::ShopFestive => 32.0,
            Bar::Loading => 51.0,
        }
    }
}

/// A skill icon's shape: how white each cell is.
pub struct Shape(Vec<f32>);

impl Shape {
    /// From the icon's file: a white picture on a see-through background.
    pub fn from_icon(icon: &image::DynamicImage) -> Self {
        let icon = icon.to_luma_alpha8();
        let rgb = icon.pixels().flat_map(|p| [(u16::from(p.0[0]) * u16::from(p.0[1]) / 255) as u8; 3]).collect();
        let (width, height) = (icon.width() as usize, icon.height() as usize);
        let size = width.max(height) as f32;
        let square = Square { x: (width as f32 - size) / 2.0, y: (height as f32 - size) / 2.0, size };
        Self::sample(&Frame::new(width, height, rgb), square)
    }

    /// All its numbers, from 0 to 1.
    pub fn numbers(&self) -> impl Iterator<Item = f32> {
        self.0.iter().copied()
    }

    /// Back from `numbers`. None when there aren't enough.
    pub fn from_numbers(numbers: &mut impl Iterator<Item = f32>) -> Option<Self> {
        let shape: Vec<f32> = numbers.take(CELLS * CELLS).collect();
        (shape.len() == CELLS * CELLS).then_some(Self(shape))
    }

    fn sample(frame: &Frame, square: Square) -> Self {
        Self(frame.sample(square, CELLS).iter().map(|c| (c[0] + c[1] + c[2]) / 3.0).collect())
    }

    /// 0..=1. Dark on white when ready and white on dark on cooldown, so the sign doesn't matter.
    fn similarity(&self, other: &Shape) -> f32 {
        let (mut n, mut a, mut b, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, (x, y)) in self.0.iter().zip(&other.0).enumerate() {
            if !clear(i) {
                continue;
            }
            n += 1.0;
            a += x;
            b += y;
            aa += x * x;
            bb += y * y;
            ab += x * y;
        }
        let spread: f32 = (n * aa - a * a) * (n * bb - b * b);
        if spread <= 1e-6 { 0.0 } else { ((n * ab - a * b) / spread.sqrt()).abs() }
    }
}

/// Cells nothing is drawn over: not the key's label (bottom), the small badge (bottom right) or the
/// disc's edge.
fn clear(cell: usize) -> bool {
    let at = |n: usize| (n as f32 + 0.5) / CELLS as f32 - 0.5;
    let (x, y) = (at(cell % CELLS), at(cell / CELLS));
    x.hypot(y) < 0.55 && !(y > 0.31 && x.abs() < 0.27) && !(x > 0.28 && y > 0.16) && y > -0.42
}

/// The hero whose skills are on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skills {
    pub bar: Bar,
    pub hero: u32,
    /// They're in their other form (Silver as a wolf), with other skills.
    pub alternate: bool,
    pub similarity: f32,
    pub lead: f32,
    /// How clearly the discs behind the icons are there.
    pub discs: f32,
}

impl Skills {
    pub fn sure(&self) -> bool {
        self.similarity >= SURE && self.lead >= LEAD
    }

    /// The same for the loading screen.
    pub fn sure_loading(&self) -> bool {
        self.sure() && self.discs >= DISCS
    }

    /// The bar is on screen, also when its icons can't be made out (cooldowns, locked skills).
    pub fn on_screen(&self) -> bool {
        self.sure() || self.discs >= DISCS
    }
}

/// One set of four skills. A hero with two forms has two.
pub struct Set {
    pub hero: u32,
    pub alternate: bool,
    pub icons: [Shape; 4],
}

/// How clearly a disc's edge runs around this centre: the step in brightness across it, less when it
/// varies along the edge.
fn disc(frame: &Frame, (x, y): (f32, f32), radius: f32, scale: f32) -> f32 {
    let brightness = |angle: f32, radius: f32| {
        let at = |centre: f32, side: f32, size: usize| {
            (((centre + radius * side) * scale).round().max(0.0) as usize).min(size - 1)
        };
        let (column, row) = (at(x, angle.cos(), frame.width), at(y, angle.sin(), frame.height));
        let i = (row * frame.width + column) * 3;
        0.299 * f32::from(frame.rgb[i]) + 0.587 * f32::from(frame.rgb[i + 1]) + 0.114 * f32::from(frame.rgb[i + 2])
    };
    let spread = |values: &[f32]| {
        let n = values.len() as f32;
        let mean = values.iter().sum::<f32>() / n;
        (mean, (values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n).sqrt())
    };
    // Not where the badge, the key's label (below) or a seasonal bow (above) cover the edge.
    let angles = || {
        (0..360u16).step_by(6).filter(|a| !(16..125).contains(a) && !(236..305).contains(a)).map(|a| f32::from(a).to_radians())
    };
    [-3.0, 0.0, 3.0]
        .map(|off| {
            let edge = radius + off;
            let pair = |a: f32, near: f32, far: f32| (brightness(a, edge + near) + brightness(a, edge + far)) / 2.0;
            let inside: Vec<f32> = angles().map(|a| pair(a, -5.0, -8.0)).collect();
            let steps: Vec<f32> = angles().zip(&inside).map(|(a, i)| i - pair(a, 5.0, 8.0)).collect();
            let ((_, uneven), (step, varies)) = (spread(&inside), spread(&steps));
            step.abs() / (varies + 4.0) / (1.0 + uneven / 20.0)
        })
        .into_iter()
        .fold(0.0, f32::max)
}

/// The mean of the three clearest discs: something may cover one.
fn discs(frame: &Frame, bar: Bar, scale: f32) -> f32 {
    let mut found = bar.icons().0.map(|centre| disc(frame, centre, bar.radius(), scale));
    found.sort_by(|a, b| b.total_cmp(a));
    found[..3].iter().sum::<f32>() / 3.0
}

/// The best guess for the icons of this bar, without looking for its discs.
fn icons_on(frame: &Frame, bar: Bar, sets: &[Set]) -> Skills {
    let scale = frame.height as f32 / 1440.0;
    let (centers, size) = bar.icons();
    let size = size * scale;
    let seen = centers.map(|(x, y)| {
        Shape::sample(frame, Square { x: x * scale - size / 2.0, y: y * scale - size / 2.0, size })
    });
    let mut best = Skills { bar, hero: 0, alternate: false, similarity: 0.0, lead: 0.0, discs: 0.0 };
    let mut second = 0.0;
    for set in sets {
        let similarity = seen.iter().zip(&set.icons).map(|(s, i)| s.similarity(i)).sum::<f32>() / 4.0;
        // The lead is over other heroes: a hero's two forms share a skill.
        if similarity > best.similarity {
            if set.hero != best.hero {
                second = best.similarity;
            }
            best = Skills { hero: set.hero, alternate: set.alternate, similarity, ..best };
        } else if similarity > second && set.hero != best.hero {
            second = similarity;
        }
    }
    best.lead = best.similarity - second;
    best
}

/// The best guess for the match's HUD.
pub fn read(frame: &Frame, layout: Layout, sets: &[Set]) -> Skills {
    let scale = frame.height as f32 / 1440.0;
    let bars = Bar::of(layout);
    let [a, b] = bars.map(|bar| icons_on(frame, bar, sets));
    let discs = bars.map(|bar| discs(frame, bar, scale)).into_iter().fold(0.0, f32::max);
    Skills { discs, ..if a.similarity >= b.similarity { a } else { b } }
}

/// The best guess for the loading screen.
pub fn read_loading(frame: &Frame, sets: &[Set]) -> Skills {
    let discs = discs(frame, Bar::Loading, frame.height as f32 / 1440.0);
    Skills { discs, ..icons_on(frame, Bar::Loading, sets) }
}
