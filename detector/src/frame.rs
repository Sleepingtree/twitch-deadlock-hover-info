/// One picture of the game, 3 bytes (RGB) per pixel.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// A square on a frame, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

impl Frame {
    pub fn new(width: usize, height: usize, rgb: Vec<u8>) -> Self {
        assert_eq!(rgb.len(), width * height * 3, "not an RGB frame");
        Self { width, height, rgb }
    }

    /// The square averaged down to `cells` x `cells` colours (0..=1), row by row.
    pub fn sample(&self, square: Square, cells: usize) -> Vec<[f32; 3]> {
        let step = square.size / cells as f32;
        let span = |start: f32, max: usize| {
            let from = (start.round().max(0.0) as usize).min(max - 1);
            let to = ((start + step).round().max(0.0) as usize).clamp(from + 1, max);
            from..to
        };
        let mut out = Vec::with_capacity(cells * cells);
        for row in 0..cells {
            let ys = span(square.y + row as f32 * step, self.height);
            for col in 0..cells {
                let xs = span(square.x + col as f32 * step, self.width);
                let mut sum = [0u32; 3];
                for y in ys.clone() {
                    for x in xs.clone() {
                        let at = (y * self.width + x) * 3;
                        for (s, v) in sum.iter_mut().zip(&self.rgb[at..at + 3]) {
                            *s += u32::from(*v);
                        }
                    }
                }
                let n = (ys.len() * xs.len()) as f32 * 255.0;
                out.push(sum.map(|s| s as f32 / n));
            }
        }
        out
    }
}
