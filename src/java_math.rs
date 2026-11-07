//! MathHelper's default 65536-entry float sine lookup table.
const SINE: &[u8; 262144] = include_bytes!("../data/sin-table.bin");
pub fn sin(n: f32) -> f32 {
    let index = ((n * 10430.378) as i32 & 65535) as usize;
    f32::from_le_bytes(SINE[index * 4..index * 4 + 4].try_into().unwrap())
}
pub fn cos(n: f32) -> f32 {
    let index = ((n * 10430.378 + 16384.0) as i32 & 65535) as usize;
    f32::from_le_bytes(SINE[index * 4..index * 4 + 4].try_into().unwrap())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mathhelper_cardinal_angles() {
        assert_eq!(sin(0.), 0.);
        assert_eq!(cos(0.), 1.);
        assert_eq!(sin(std::f32::consts::FRAC_PI_2), 1.);
        assert_eq!(cos(std::f32::consts::PI), -1.);
    }
}
