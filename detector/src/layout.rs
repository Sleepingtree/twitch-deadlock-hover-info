use crate::frame::Square;
use serde::{Deserialize, Serialize};

/// Item slots in the HUD's bottom-left grid: two rows of six.
pub const SLOTS: usize = 12;
const COLUMNS: usize = 6;
/// A seasonal event's slots, one per tier.
pub const EVENT_SLOTS: usize = 4;

/// Where the grid sits: opening the shop moves it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Match,
    Shop,
}

impl Layout {
    pub const ALL: [Layout; 2] = [Layout::Match, Layout::Shop];

    /// Slot squares for a 16:9 game window this tall. Measured at 2560x1440; the HUD scales with
    /// the height. The overlay's hover zones (extension/src/hud.ts) use the same numbers.
    pub fn slot(self, index: usize, frame_height: usize) -> Square {
        let scale = frame_height as f32 / 1440.0;
        let top = self.top();
        Square {
            x: (34.0 + 82.0 * (index % COLUMNS) as f32) * scale,
            y: (top + 82.0 * (index / COLUMNS) as f32) * scale,
            size: 72.0 * scale,
        }
    }

    /// The event slots, by tier from 0: small ones right of the grid (I, III above II, IV).
    pub fn event_slot(self, index: usize, frame_height: usize) -> Square {
        let scale = frame_height as f32 / 1440.0;
        Square {
            x: (542.0 + 56.0 * (index / 2) as f32) * scale,
            y: (self.top() + 24.0 + 56.0 * (index % 2) as f32) * scale,
            size: 50.0 * scale,
        }
    }

    fn top(self) -> f32 {
        match self {
            Layout::Match => 1261.0,
            Layout::Shop => 1208.0,
        }
    }
}
