use crate::protocol::Reader;
use anyhow::{ensure, Result};
pub struct Attribute {
    pub name: String,
    pub base: f64,
    pub modifiers: Vec<Modifier>,
}
pub struct Modifier {
    pub uuid: [u8; 16],
    pub amount: f64,
    pub operation: u8,
}
const SPRINT: [u8; 16] = [
    0x66, 0x2a, 0x6b, 0x8d, 0xda, 0x3e, 0x4c, 0x1c, 0x88, 0x13, 0x96, 0xea, 0x60, 0x97, 0x27, 0x8d,
];
pub fn read(r: &mut Reader<'_>) -> Result<(i32, Vec<Attribute>)> {
    let entity = r.varint()?;
    let count = r.i32()?;
    ensure!((0..=1024).contains(&count), "invalid attribute count");
    let mut attributes = Vec::new();
    for _ in 0..count {
        let name = r.string(64)?;
        let base = r.f64()?;
        ensure!(base.is_finite(), "non-finite attribute base");
        let count = r.count(1024)?;
        let mut modifiers = Vec::new();
        for _ in 0..count {
            let uuid = r.take(16)?.try_into()?;
            let amount = r.f64()?;
            let operation = r.u8()?;
            ensure!(
                amount.is_finite() && operation <= 2,
                "invalid attribute modifier"
            );
            modifiers.push(Modifier {
                uuid,
                amount,
                operation,
            });
        }
        attributes.push(Attribute {
            name,
            base,
            modifiers,
        });
    }
    Ok((entity, attributes))
}
impl Attribute {
    /// ModifiableAttributeInstance.computeValue, omitting the local sprint modifier
    /// when requested because EntityPlayerSP applies it from its current sprint state.
    pub fn value(&self, omit_sprint: bool) -> f64 {
        let modifiers = self
            .modifiers
            .iter()
            .filter(|m| !omit_sprint || m.uuid != SPRINT)
            .collect::<Vec<_>>();
        let mut base = self.base;
        for m in &modifiers {
            if m.operation == 0 {
                base += m.amount;
            }
        }
        let mut value = base;
        for m in &modifiers {
            if m.operation == 1 {
                value += base * m.amount;
            }
        }
        for m in &modifiers {
            if m.operation == 2 {
                value *= 1.0 + m.amount;
            }
        }
        value
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modifier_operation_order() {
        let attr = Attribute {
            name: "generic.movementSpeed".into(),
            base: 0.1,
            modifiers: vec![
                Modifier {
                    uuid: [0; 16],
                    amount: 0.05,
                    operation: 0,
                },
                Modifier {
                    uuid: [1; 16],
                    amount: 0.2,
                    operation: 1,
                },
                Modifier {
                    uuid: SPRINT,
                    amount: 0.30000001192092896,
                    operation: 2,
                },
            ],
        };
        assert!((attr.value(true) - 0.18).abs() < 1e-15);
        assert!((attr.value(false) - 0.23400000214576724).abs() < 1e-15);
    }
}
