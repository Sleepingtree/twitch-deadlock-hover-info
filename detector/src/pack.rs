//! All a detector needs in one small file (data/fingerprints.bin), for the app that streamers
//! download: the icons as the numbers they're compared by, not the icons themselves.
//! A length (u32), that much JSON, then the numbers from 0 to 1 as u16, all little-endian.

use crate::matcher::Print;
use crate::skills::{Set, Shape};
use crate::{Detector, Item};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Head {
    items: Vec<Item>,
    hero_names: Vec<(u32, String)>,
    /// Each set of four skills: whose, and whether it's their other form.
    sets: Vec<(u32, bool)>,
}

impl Detector {
    pub fn pack(&self) -> Vec<u8> {
        let head = Head {
            items: self.items.clone(),
            hero_names: self.hero_names.clone(),
            sets: self.skills.iter().map(|set| (set.hero, set.alternate)).collect(),
        };
        let head = serde_json::to_vec(&head).expect("plain data");
        let mut out = (head.len() as u32).to_le_bytes().to_vec();
        out.extend(head);
        let prints = self.prints.iter().flat_map(Print::numbers);
        let shapes = self.skills.iter().flat_map(|set| &set.icons).flat_map(Shape::numbers);
        out.extend(prints.chain(shapes).flat_map(|n| ((n * 65535.0).round() as u16).to_le_bytes()));
        out
    }

    pub fn unpack(packed: &[u8]) -> Result<Self, String> {
        let broken = || "the fingerprints are broken".to_string();
        let (length, rest) = packed.split_first_chunk::<4>().ok_or_else(broken)?;
        let (head, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize).ok_or_else(broken)?;
        let head: Head = serde_json::from_slice(head).map_err(|e| format!("{}: {e}", broken()))?;
        let mut numbers = rest.as_chunks::<2>().0.iter().map(|n| f32::from(u16::from_le_bytes(*n)) / 65535.0);
        let prints = head.items.iter().map(|_| Print::from_numbers(&mut numbers)).collect::<Option<_>>();
        let skills = head.sets.iter().map(|&(hero, alternate)| {
            let mut shape = || Shape::from_numbers(&mut numbers);
            Some(Set { hero, alternate, icons: [shape()?, shape()?, shape()?, shape()?] })
        });
        let skills = skills.collect::<Option<_>>().ok_or_else(broken)?;
        Ok(Self { prints: prints.ok_or_else(broken)?, skills, items: head.items, hero_names: head.hero_names })
    }
}
