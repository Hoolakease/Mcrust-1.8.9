use anyhow::{ensure, Result};
use std::collections::{HashMap, HashSet};

pub type ChunkPos = (i32, i32);
pub type Section = Box<[u16; 4096]>;
pub struct Chunk {
    pub sections: [Option<Section>; 16],
}
impl Default for Chunk {
    fn default() -> Self {
        Self {
            sections: std::array::from_fn(|_| None),
        }
    }
}
#[derive(Default)]
pub struct World {
    pub chunks: HashMap<ChunkPos, Chunk>,
    pub dirty: HashSet<ChunkPos>,
    pub dimension: i32,
}
impl World {
    pub fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.chunks
            .get(&(x.div_euclid(16), z.div_euclid(16)))
            .and_then(|c| c.sections[y as usize / 16].as_ref())
            .map(|s| s[((y as usize & 15) * 16 + (z as usize & 15)) * 16 + (x as usize & 15)])
            .unwrap_or(0)
    }
    pub fn set(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let chunk = self.chunks.entry((cx, cz)).or_default();
        let section = chunk.sections[y as usize / 16].get_or_insert_with(|| Box::new([0; 4096]));
        section[((y as usize & 15) * 16 + (z as usize & 15)) * 16 + (x as usize & 15)] = state;
        self.dirty.insert((cx, cz));
        if x.rem_euclid(16) == 0 {
            self.dirty.insert((cx - 1, cz));
        }
        if x.rem_euclid(16) == 15 {
            self.dirty.insert((cx + 1, cz));
        }
        if z.rem_euclid(16) == 0 {
            self.dirty.insert((cx, cz - 1));
        }
        if z.rem_euclid(16) == 15 {
            self.dirty.insert((cx, cz + 1));
        }
    }
    pub fn apply_chunk(
        &mut self,
        x: i32,
        z: i32,
        mask: u16,
        ground_up: bool,
        sky: bool,
        data: &[u8],
    ) -> Result<()> {
        if ground_up && mask == 0 && data.is_empty() {
            self.chunks.remove(&(x, z));
            self.mark_neighbors(x, z);
            return Ok(());
        }
        let count = mask.count_ones() as usize;
        let expected =
            count * (8192 + 2048 + if sky { 2048 } else { 0 }) + if ground_up { 256 } else { 0 };
        ensure!(
            data.len() == expected,
            "chunk ({x},{z}) has invalid size: {} vs {expected}",
            data.len()
        );
        // Validate before mutation; full chunks replace missing sections, partial chunks preserve them.
        let chunk = self.chunks.entry((x, z)).or_default();
        if ground_up {
            *chunk = Chunk::default();
        }
        let mut offset = 0;
        for y in 0..16 {
            if mask & (1 << y) != 0 {
                let mut section = Box::new([0; 4096]);
                for state in section.iter_mut() {
                    *state = u16::from_le_bytes([data[offset], data[offset + 1]]);
                    offset += 2;
                }
                chunk.sections[y] = Some(section);
            }
        }
        self.mark_neighbors(x, z);
        Ok(())
    }
    fn mark_neighbors(&mut self, x: i32, z: i32) {
        self.dirty
            .extend([(x, z), (x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)]);
    }
    pub fn loaded(&self, x: f64, z: f64) -> bool {
        self.chunks.contains_key(&(
            (x.floor() as i32).div_euclid(16),
            (z.floor() as i32).div_euclid(16),
        ))
    }
    pub fn sandbox() -> Self {
        let mut w = Self::default();
        for x in -48i32..48 {
            for z in -48i32..48 {
                let h = 62 + ((x as f64 * 0.10).sin() * (z as f64 * 0.08).cos() * 2.0) as i32;
                for y in 56..=h {
                    w.set(
                        x,
                        y,
                        z,
                        (if y == h {
                            2
                        } else if y > h - 4 {
                            3
                        } else {
                            1
                        }) << 4,
                    );
                }
            }
        }
        for (x, z) in [
            (-7, 6),
            (8, 9),
            (-14, -10),
            (17, -6),
            (4, 20),
            (-27, 15),
            (25, 25),
        ] {
            let mut y = 70;
            while w.get(x, y, z) == 0 {
                y -= 1;
            }
            for dy in 1..6 {
                w.set(x, y + dy, z, 17 << 4);
            }
            for dx in -2i32..=2 {
                for dz in -2i32..=2 {
                    for dy in 3..=6 {
                        if dx.abs() + dz.abs() < 4 && (dx != 0 || dz != 0 || dy > 5) {
                            w.set(x + dx, y + dy, z + dz, 18 << 4);
                        }
                    }
                }
            }
        }
        // A small material display for verifying original asset loading.
        for (i, id) in [
            1, 4, 5, 7, 12, 14, 15, 16, 20, 22, 24, 41, 42, 45, 46, 47, 48, 49, 56, 57, 58, 61, 73,
            79, 80, 82, 87, 89, 98, 103, 112, 121, 129, 133, 152, 155,
        ]
        .iter()
        .enumerate()
        {
            w.set(-18 + i as i32, 64, -12, id << 4);
        }
        w
    }
}

pub fn solid(state: u16) -> bool {
    !matches!(state>>4,0|6|8..=11|27|28|30..=32|37..=40|50|51|55|59|63|65|66|68|69|70|72|75..=78|83|90|93|94|104..=106|111|115|119|127|131|132|141..=143|147..=150|157|171|175|176|177)
}
pub fn opaque(state: u16) -> bool {
    solid(state)
        && !matches!(state>>4,18|20|44|53|60|64|67|71|79|85|95|96|101|102|107..=109|113|114|126|128|134..=136|139|156|160..=164|167|180|182|183..=197)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_chunks_and_metadata() {
        let mut w = World::default();
        w.set(-1, 255, -17, 35 << 4 | 14);
        assert_eq!(w.get(-1, 255, -17), 574);
        assert_eq!(w.get(15, 255, 15), 0);
        assert!(w.chunks.contains_key(&(-1, -2)));
    }
    #[test]
    fn partial_chunk_and_unload() {
        let mut w = World::default();
        w.set(0, 32, 0, 16);
        let mut data = vec![0; 8192 + 2048 + 2048];
        data[0] = 0x23;
        data[1] = 1;
        w.apply_chunk(0, 0, 1, false, true, &data).unwrap();
        assert_eq!(w.get(0, 0, 0), 0x123);
        assert_eq!(w.get(0, 32, 0), 16);
        assert!(w.apply_chunk(0, 0, 1, true, true, &data).is_err());
        assert_eq!(w.get(0, 32, 0), 16);
        data.extend([0; 256]);
        w.apply_chunk(0, 0, 1, true, true, &data).unwrap();
        assert_eq!(w.get(0, 32, 0), 0);
        w.apply_chunk(0, 0, 0, true, true, &[]).unwrap();
        assert!(w.chunks.is_empty());
    }
}
