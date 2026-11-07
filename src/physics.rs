//! 20 Hz movement with axis-aligned block collisions. Fluids, ladders, potions,
//! entity collisions and several specialized block interactions remain parity work.
use crate::world::World;
use glam::DVec3;

#[derive(Default, Clone, Copy)]
pub struct Input {
    pub forward: f64,
    pub strafe: f64,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}
#[derive(Clone)]
pub struct Player {
    pub position: DVec3,
    pub velocity: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    pub can_fly: bool,
    pub ready: bool,
    pub walk_speed: f64,
    pub fly_speed: f64,
    pub ability_walk_speed: f32,
    pub jump_boost: Option<u8>,
    pub jump_ticks: u8,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            position: DVec3::new(0.5, 66.0, 0.5),
            velocity: DVec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            flying: false,
            can_fly: false,
            ready: false,
            walk_speed: 0.10000000149011612,
            fly_speed: 0.05,
            ability_walk_speed: 0.1,
            jump_boost: None,
            jump_ticks: 0,
        }
    }
}
impl Player {
    pub fn direction(&self) -> DVec3 {
        let (y, p) = (self.yaw.to_radians() as f64, self.pitch.to_radians() as f64);
        DVec3::new(-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos())
    }
    pub fn eye(&self) -> DVec3 {
        self.position + DVec3::new(0.0, 1.62, 0.0)
    }
    pub fn look(&mut self, dx: f64, dy: f64) {
        self.yaw = (self.yaw as f64 + dx as f32 as f64 * 0.15) as f32;
        self.pitch = ((self.pitch as f64 + dy as f32 as f64 * 0.15) as f32).clamp(-90.0, 90.0);
    }
    pub fn tick(&mut self, world: &World, input: Input) {
        if !self.ready || !world.loaded(self.position.x, self.position.z) {
            return;
        }
        if self.jump_ticks > 0 {
            self.jump_ticks -= 1;
        }
        for axis in 0..3 {
            if self.velocity[axis].abs() < 0.005 {
                self.velocity[axis] = 0.0;
            }
        }
        let mut forward = input.forward as f32;
        let mut strafe = input.strafe as f32;
        if input.sneak {
            forward *= 0.3;
            strafe *= 0.3;
        }
        forward *= 0.98;
        strafe *= 0.98;
        let floor = world.get(
            self.position.x.floor() as i32,
            self.position.y.floor() as i32 - 1,
            self.position.z.floor() as i32,
        ) >> 4;
        let slipperiness: f32 = match floor {
            79 | 174 => 0.98,
            165 => 0.8,
            _ => 0.6,
        };
        let friction = if self.on_ground {
            slipperiness * 0.91_f32
        } else {
            0.91_f32
        };
        let speed = (self.walk_speed
            * if input.sprint {
                1.300_000_011_920_929
            } else {
                1.0
            }) as f32;
        let air = if self.flying {
            self.fly_speed as f32 * if input.sprint { 2.0 } else { 1.0 }
        } else if input.sprint {
            (0.02_f32 as f64 + 0.02_f32 as f64 * 0.3) as f32
        } else {
            0.02_f32
        };
        let accel = if self.on_ground {
            speed * (0.16277136_f32 / (friction * friction * friction))
        } else {
            air
        };
        let yaw = self.yaw * std::f32::consts::PI / 180.0;
        let sin = crate::java_math::sin(yaw);
        let cos = crate::java_math::cos(yaw);
        if self.flying {
            if input.jump {
                self.velocity.y += (self.fly_speed as f32 * 3.0) as f64;
            }
            if input.sneak {
                self.velocity.y -= (self.fly_speed as f32 * 3.0) as f64;
            }
        } else if input.jump && self.on_ground && self.jump_ticks == 0 {
            self.velocity.y = 0.42_f32 as f64
                + self
                    .jump_boost
                    .map(|n| ((n as f32 + 1.0) * 0.1) as f64)
                    .unwrap_or(0.0);
            if input.sprint {
                let angle = self.yaw * 0.017453292_f32;
                self.velocity.x -= (crate::java_math::sin(angle) * 0.2_f32) as f64;
                self.velocity.z += (crate::java_math::cos(angle) * 0.2_f32) as f64;
            }
            self.jump_ticks = 10;
        }
        if !input.jump {
            self.jump_ticks = 0;
        }
        let norm = strafe * strafe + forward * forward;
        if norm >= 1.0e-4_f32 {
            let factor = accel / (norm as f64).sqrt().max(1.0) as f32;
            strafe *= factor;
            forward *= factor;
            self.velocity.x += (strafe * cos - forward * sin) as f64;
            self.velocity.z += (forward * cos + strafe * sin) as f64;
        }
        let flying_vertical = self.velocity.y;
        let original = self.velocity;
        let (position, actual) = crate::collision::move_player(
            world,
            self.position,
            original,
            self.on_ground,
            input.sneak && !self.flying,
        );
        self.position = position;
        self.on_ground = original.y < 0.0 && actual.y != original.y;
        for a in 0..3 {
            if original[a] != actual[a] {
                self.velocity[a] = 0.0;
            }
        }
        self.velocity.y = if self.flying {
            flying_vertical * 0.6
        } else {
            (self.velocity.y - 0.08) * 0.9800000190734863
        };
        self.velocity.x *= friction as f64;
        self.velocity.z *= friction as f64;
    }
}
/// EntityRenderer's exact sensitivity curve; 0.5 corresponds to the vanilla default.
pub fn sensitivity_scale(sensitivity: f32) -> f32 {
    let f = sensitivity.clamp(0.0, 1.0) * 0.6 + 0.2;
    f * f * f * 8.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dry_movement_matches_java_reference_traces() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../data/physics-walking.json")).unwrap();
        for scenario in fixtures.as_array().unwrap() {
            let mut world = World::default();
            for x in -32..64 {
                for z in -32..64 {
                    world.set(x, 0, z, (scenario["block"].as_u64().unwrap() as u16) << 4);
                }
            }
            let mut p = Player {
                position: DVec3::new(0.5, 1., 0.5),
                yaw: scenario["yaw"].as_f64().unwrap() as f32,
                on_ground: true,
                ready: true,
                ..Default::default()
            };
            for (index, tick) in scenario["ticks"].as_array().unwrap().iter().enumerate() {
                let i = &tick["input"];
                p.tick(
                    &world,
                    Input {
                        forward: i[0].as_f64().unwrap(),
                        strafe: i[1].as_f64().unwrap(),
                        jump: i[2].as_bool().unwrap(),
                        sneak: i[3].as_bool().unwrap(),
                        sprint: i[4].as_bool().unwrap(),
                    },
                );
                for axis in 0..3 {
                    let expected = tick["position"][axis].as_f64().unwrap();
                    assert!(
                        (p.position[axis] - expected).abs() < 1e-10,
                        "position tick {index} axis {axis}: {} vs {expected}",
                        p.position[axis]
                    );
                    let expected = tick["velocity"][axis].as_f64().unwrap();
                    assert!(
                        (p.velocity[axis] - expected).abs() < 1e-12,
                        "velocity tick {index} axis {axis}: {} vs {expected}",
                        p.velocity[axis]
                    );
                }
                assert_eq!(p.on_ground, tick["ground"].as_bool().unwrap());
            }
        }
    }
    #[test]
    fn vanilla_sensitivity_curve() {
        assert_eq!(sensitivity_scale(0.5), 1.0);
        assert!((sensitivity_scale(0.0) - 0.064).abs() < 1e-6);
        assert!((sensitivity_scale(1.0) - 4.096).abs() < 1e-6);
    }
    #[test]
    fn land_jump_and_wall_collision() {
        let mut w = World::default();
        for x in -4..4 {
            for z in -4..4 {
                w.set(x, 0, z, 16);
            }
        }
        let mut p = Player {
            position: DVec3::new(0.5, 4.0, 0.5),
            ready: true,
            ..Default::default()
        };
        for _ in 0..40 {
            p.tick(&w, Input::default());
        }
        assert!((p.position.y - 1.0).abs() < 1e-9);
        assert!(p.on_ground);
        p.tick(
            &w,
            Input {
                jump: true,
                ..Default::default()
            },
        );
        assert!(p.position.y > 1.4);
        w.set(1, 1, 0, 16);
        w.set(1, 2, 0, 16);
        p.position = DVec3::new(0.5, 1.0, 0.5);
        p.velocity = DVec3::new(10.0, 0.0, 0.0);
        p.tick(&w, Input::default());
        assert!(p.position.x <= 0.7 + 1e-9);
    }
}
