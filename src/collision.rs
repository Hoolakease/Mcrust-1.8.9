//! Block collision shapes and the axis-clipping/step selection used by Entity.moveEntity.
use crate::world::{opaque, solid, World};
use glam::DVec3;

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: DVec3,
    pub max: DVec3,
}
impl Aabb {
    pub fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        Self {
            min: DVec3::from_array(min),
            max: DVec3::from_array(max),
        }
    }
    pub fn player(position: DVec3) -> Self {
        Self {
            min: position - DVec3::new(0.3, 0., 0.3),
            max: position + DVec3::new(0.3, 1.8, 0.3),
        }
    }
    pub fn offset(self, v: DVec3) -> Self {
        Self {
            min: self.min + v,
            max: self.max + v,
        }
    }
    pub fn swept(self, v: DVec3) -> Self {
        Self {
            min: self.min + v.min(DVec3::ZERO),
            max: self.max + v.max(DVec3::ZERO),
        }
    }
    pub fn intersects(self, other: Self) -> bool {
        (0..3).all(|a| self.max[a] > other.min[a] && self.min[a] < other.max[a])
    }
    pub fn clip(self, moving: Self, axis: usize, mut delta: f64) -> f64 {
        if (0..3)
            .filter(|a| *a != axis)
            .all(|a| moving.max[a] > self.min[a] && moving.min[a] < self.max[a])
        {
            if delta > 0. && moving.max[axis] <= self.min[axis] {
                delta = delta.min(self.min[axis] - moving.max[axis]);
            } else if delta < 0. && moving.min[axis] >= self.max[axis] {
                delta = delta.max(self.max[axis] - moving.min[axis]);
            }
        }
        delta
    }
}

pub fn shapes(world: &World, x: i32, y: i32, z: i32) -> Vec<Aabb> {
    let state = world.get(x, y, z);
    let id = state >> 4;
    let meta = state & 15;
    let b = |min, max| Aabb::new(min, max).offset(DVec3::new(x as f64, y as f64, z as f64));
    let full = || vec![b([0.; 3], [1.; 3])];
    match id {
        44 | 126 | 182 => {
            if meta & 8 == 0 {
                vec![b([0.; 3], [1., 0.5, 1.])]
            } else {
                vec![b([0., 0.5, 0.], [1.; 3])]
            }
        }
        26 => vec![b([0.; 3], [1., 0.5625, 1.])],
        60 => vec![b([0.; 3], [1., 0.9375, 1.])],
        78 => {
            if meta == 0 {
                vec![]
            } else {
                vec![b([0.; 3], [1., meta as f64 / 8., 1.])]
            }
        }
        81 => vec![b([0.0625, 0., 0.0625], [0.9375, 0.9375, 0.9375])],
        88 => vec![b([0.; 3], [1., 0.875, 1.])],
        93 | 94 | 149 | 150 => vec![b([0.; 3], [1., 0.125, 1.])],
        111 => vec![b([0., 0., 0.], [1., 0.015625, 1.])],
        116 => vec![b([0.; 3], [1., 0.75, 1.])],
        171 => vec![b([0.; 3], [1., 0.0625, 1.])],
        54 | 130 | 146 => {
            let mut min = [0.0625, 0., 0.0625];
            let mut max = [0.9375, 0.875, 0.9375];
            if id != 130 {
                if world.get(x - 1, y, z) >> 4 == id {
                    min[0] = 0.;
                }
                if world.get(x + 1, y, z) >> 4 == id {
                    max[0] = 1.;
                }
                if world.get(x, y, z - 1) >> 4 == id {
                    min[2] = 0.;
                }
                if world.get(x, y, z + 1) >> 4 == id {
                    max[2] = 1.;
                }
            }
            vec![b(min, max)]
        }
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => {
            // Straight stairs; corner selection from neighboring states remains separate parity work.
            let top = meta & 4 != 0;
            let (low, high) = if top { (0., 0.5) } else { (0.5, 1.) };
            let mut result = vec![if top {
                b([0., 0.5, 0.], [1.; 3])
            } else {
                b([0.; 3], [1., 0.5, 1.])
            }];
            result.push(match meta & 3 {
                0 => b([0.5, low, 0.], [1., high, 1.]),
                1 => b([0., low, 0.], [0.5, high, 1.]),
                2 => b([0., low, 0.5], [1., high, 1.]),
                _ => b([0., low, 0.], [1., high, 0.5]),
            });
            result
        }
        85 | 113 | 188..=192 | 139 => {
            let connects = |xx, zz| {
                let other = world.get(xx, y, zz);
                other >> 4 == id || opaque(other) || matches!(other >> 4, 107 | 183..=187)
            };
            let (a, c) = if id == 139 {
                (0.25, 0.75)
            } else {
                (0.375, 0.625)
            };
            let west = connects(x - 1, z);
            let east = connects(x + 1, z);
            let north = connects(x, z - 1);
            let south = connects(x, z + 1);
            let mut result = vec![b([a, 0., a], [c, 1.5, c])];
            if west || east {
                result.push(b(
                    [if west { 0. } else { a }, 0., a],
                    [if east { 1. } else { c }, 1.5, c],
                ));
            }
            if north || south {
                result.push(b(
                    [a, 0., if north { 0. } else { a }],
                    [c, 1.5, if south { 1. } else { c }],
                ));
            }
            result
        }
        107 | 183..=187 => {
            if meta & 4 != 0 {
                vec![]
            } else if meta & 1 == 0 {
                vec![b([0., 0., 0.375], [1., 1.5, 0.625])]
            } else {
                vec![b([0.375, 0., 0.], [0.625, 1.5, 1.])]
            }
        }
        64 | 71 | 193..=197 => {
            let bottom = if meta & 8 == 0 {
                meta
            } else {
                world.get(x, y - 1, z) & 15
            };
            let upper = if meta & 8 != 0 {
                meta
            } else {
                world.get(x, y + 1, z) & 15
            };
            let facing = bottom & 3;
            let open = bottom & 4 != 0;
            let hinge = upper & 1 != 0;
            // 0=east, 1=south, 2=west, 3=north (BlockDoor.getFacing).
            let plane = if !open {
                facing
            } else {
                match (facing, hinge) {
                    (0, false) => 1,
                    (0, true) => 3,
                    (1, false) => 2,
                    (1, true) => 0,
                    (2, false) => 3,
                    (2, true) => 1,
                    (3, false) => 0,
                    _ => 2,
                }
            };
            vec![match plane {
                0 => b([0.; 3], [0.1875, 1., 1.]),
                1 => b([0.; 3], [1., 1., 0.1875]),
                2 => b([0.8125, 0., 0.], [1.; 3]),
                _ => b([0., 0., 0.8125], [1.; 3]),
            }]
        }
        96 | 167 => {
            if meta & 4 == 0 {
                if meta & 8 == 0 {
                    vec![b([0.; 3], [1., 0.1875, 1.])]
                } else {
                    vec![b([0., 0.8125, 0.], [1.; 3])]
                }
            } else {
                vec![match meta & 3 {
                    0 => b([0., 0., 0.8125], [1.; 3]),
                    1 => b([0.; 3], [1., 1., 0.1875]),
                    2 => b([0.8125, 0., 0.], [1.; 3]),
                    _ => b([0.; 3], [0.1875, 1., 1.]),
                }]
            }
        }
        _ => {
            if solid(state) {
                full()
            } else {
                vec![]
            }
        }
    }
}

pub fn query(world: &World, bounds: Aabb) -> Vec<Aabb> {
    let mut result = Vec::new();
    // Fences/walls in the block below can extend half a block above their cell.
    for x in bounds.min.x.floor() as i32..=bounds.max.x.floor() as i32 {
        for y in (bounds.min.y.floor() as i32 - 1).max(0)..=(bounds.max.y.floor() as i32).min(255) {
            for z in bounds.min.z.floor() as i32..=bounds.max.z.floor() as i32 {
                result.extend(
                    shapes(world, x, y, z)
                        .into_iter()
                        .filter(|b| b.intersects(bounds)),
                );
            }
        }
    }
    result
}
fn resolve(mut bounds: Aabb, delta: DVec3, obstacles: &[Aabb]) -> (Aabb, DVec3) {
    let mut actual = delta;
    for axis in [1, 0, 2] {
        for b in obstacles {
            actual[axis] = b.clip(bounds, axis, actual[axis]);
        }
        let mut offset = DVec3::ZERO;
        offset[axis] = actual[axis];
        bounds = bounds.offset(offset);
    }
    (bounds, actual)
}

pub fn move_player(
    world: &World,
    position: DVec3,
    delta: DVec3,
    on_ground: bool,
    sneak: bool,
) -> (DVec3, DVec3) {
    let original = Aabb::player(position);
    let mut delta = delta;
    if on_ground && sneak {
        // Entity.moveEntity's edge clamp: decrease horizontal motion in 0.05 increments.
        for axis in [0, 2] {
            while delta[axis] != 0. {
                let mut offset = DVec3::new(0., -1., 0.);
                offset[axis] = delta[axis];
                if !query(world, original.offset(offset)).is_empty() {
                    break;
                }
                delta[axis] = reduce(delta[axis]);
            }
        }
        while delta.x != 0.
            && delta.z != 0.
            && query(world, original.offset(DVec3::new(delta.x, -1., delta.z))).is_empty()
        {
            delta.x = reduce(delta.x);
            delta.z = reduce(delta.z);
        }
    }
    let obstacles = query(world, original.swept(delta));
    let (mut bounds, mut actual) = resolve(original, delta, &obstacles);
    let grounded = on_ground || (delta.y < 0. && delta.y != actual.y);
    if grounded && (actual.x != delta.x || actual.z != delta.z) {
        let height = 0.6000000238418579;
        let obstacles = query(world, original.swept(DVec3::new(delta.x, height, delta.z)));
        let mut candidates = Vec::with_capacity(2);
        for swept in [true, false] {
            let test = if swept {
                original.swept(DVec3::new(delta.x, 0., delta.z))
            } else {
                original
            };
            let up = obstacles.iter().fold(height, |d, b| b.clip(test, 1, d));
            let raised = original.offset(DVec3::new(0., up, 0.));
            let (raised, moved) = resolve(raised, DVec3::new(delta.x, 0., delta.z), &obstacles);
            let down = obstacles.iter().fold(-up, |d, b| b.clip(raised, 1, d));
            candidates.push((
                raised.offset(DVec3::new(0., down, 0.)),
                DVec3::new(moved.x, up + down, moved.z),
            ));
        }
        // Java selects the second candidate on equal horizontal travel.
        let (stepped, moved) =
            if candidates[0].1.xz().length_squared() > candidates[1].1.xz().length_squared() {
                candidates[0]
            } else {
                candidates[1]
            };
        if moved.xz().length_squared() > actual.xz().length_squared() {
            bounds = stepped;
            actual = moved;
        }
    }
    (
        DVec3::new(
            (bounds.min.x + bounds.max.x) * 0.5,
            bounds.min.y,
            (bounds.min.z + bounds.max.z) * 0.5,
        ),
        actual,
    )
}
fn reduce(n: f64) -> f64 {
    if n.abs() <= 0.05 {
        0.
    } else {
        n - n.signum() * 0.05
    }
}

use glam::Vec3Swizzles;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slabs_step_up_and_low_ceilings() {
        let mut w = World::default();
        for x in -2..4 {
            w.set(x, 0, 0, 16);
        }
        w.set(1, 1, 0, 44 << 4);
        let (p, _) = move_player(
            &w,
            DVec3::new(0.5, 1., 0.5),
            DVec3::new(0.8, -0.08, 0.),
            true,
            false,
        );
        assert!((p.x - 1.3).abs() < 1e-9);
        assert!((p.y - 1.5).abs() < 1e-9);
        w.set(0, 3, 0, 16);
        w.set(1, 3, 0, 16);
        let (p, _) = move_player(
            &w,
            DVec3::new(0.5, 1., 0.5),
            DVec3::new(0.8, -0.08, 0.),
            true,
            false,
        );
        assert!((p.x - 0.7).abs() < 1e-9);
        assert!((p.y - 1.).abs() < 1e-9);
    }
    #[test]
    fn upper_slab_and_fence_height() {
        let mut w = World::default();
        w.set(0, 1, 0, (44 << 4) | 8);
        let (p, _) = move_player(
            &w,
            DVec3::new(0.5, 4., 0.5),
            DVec3::new(0., -3., 0.),
            false,
            false,
        );
        assert_eq!(p.y, 2.);
        w.set(0, 1, 0, 85 << 4);
        let (p, _) = move_player(
            &w,
            DVec3::new(0.5, 4., 0.5),
            DVec3::new(0., -3., 0.),
            false,
            false,
        );
        assert_eq!(p.y, 2.5);
    }
    #[test]
    fn sneak_stays_on_edge() {
        let mut w = World::default();
        w.set(0, 0, 0, 16);
        let start = DVec3::new(0.7, 1., 0.5);
        let (p, _) = move_player(&w, start, DVec3::new(0.8, -0.08, 0.), true, true);
        assert!(p.x < 1.3);
        assert_eq!(p.y, 1.);
    }
    #[test]
    fn door_hinge_and_open_gate() {
        let mut w = World::default();
        w.set(0, 0, 0, 64 << 4);
        w.set(0, 1, 0, 64 << 4 | 8);
        assert_eq!(shapes(&w, 0, 0, 0)[0].max.x, 0.1875);
        w.set(0, 0, 0, 64 << 4 | 4);
        assert_eq!(shapes(&w, 0, 0, 0)[0].max.z, 0.1875);
        w.set(0, 1, 0, 64 << 4 | 9);
        assert_eq!(shapes(&w, 0, 0, 0)[0].min.z, 0.8125);
        w.set(1, 0, 0, 107 << 4 | 4);
        assert!(shapes(&w, 1, 0, 0).is_empty());
    }
}
