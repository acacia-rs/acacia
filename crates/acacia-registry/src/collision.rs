//! Java collision and outline boxes per state, dumped from the 26.4.1 jar with an empty context. Blocks whose shape
//! depends on the entity or on neighbours (scaffolding, powder snow) give that context's shape here, and those that
//! shift with their position ([`BlockState::java_offset`]) their unshifted one.

use std::sync::LazyLock;

use crate::state::BlockState;

/// `[min x, min y, min z, max x, max y, max z]`, block-local.
pub type CollisionBox = [f64; 6];

static COLLISION: LazyLock<Table> = LazyLock::new(|| Table::parse(include_bytes!("generated/collision.bin")));
static OUTLINE: LazyLock<Table> = LazyLock::new(|| Table::parse(include_bytes!("generated/outline.bin")));

struct Table {
    state_shape: Vec<u16>,
    first_box: Vec<u32>,
    boxes: Vec<CollisionBox>,
}

impl Table {
    fn parse(data: &[u8]) -> Self {
        let u32_at = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().expect("four bytes"));
        let states = u32_at(0) as usize;
        let shapes_at = 4 + states * 2;
        let state_shape = data[4..shapes_at].as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
        let shapes = u32_at(shapes_at) as usize;
        let first_box = (0..=shapes).map(|i| u32_at(shapes_at + 4 + i * 4)).collect();
        let boxes = data[shapes_at + 4 + (shapes + 1) * 4..]
            .as_chunks::<48>()
            .0
            .iter()
            .map(|b| std::array::from_fn(|i| f64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().expect("eight bytes"))))
            .collect();
        Self { state_shape, first_box, boxes }
    }

    fn boxes(&self, state: BlockState) -> Option<&[CollisionBox]> {
        let shape = *self.state_shape.get(state.id() as usize)? as usize;
        Some(&self.boxes[self.first_box[shape] as usize..self.first_box[shape + 1] as usize])
    }
}

impl BlockState {
    /// The state's Java collision boxes; `None` for Bedrock-only states.
    pub fn java_collision(self) -> Option<&'static [CollisionBox]> {
        COLLISION.boxes(self)
    }

    /// The state's Java outline (`getShape`), what a crosshair stops on; `None` for Bedrock-only states.
    pub fn java_outline(self) -> Option<&'static [CollisionBox]> {
        OUTLINE.boxes(self)
    }
}

#[cfg(test)]
mod tests {
    use crate::prop;
    use crate::value;
    use crate::Block;

    #[test]
    fn known_shapes() {
        assert_eq!(Block::Air.default_state().java_collision(), Some(&[][..]));
        assert_eq!(Block::Stone.default_state().java_collision(), Some(&[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]][..]));
        let slab = Block::OakSlab.default_state().with(prop::SlabType, value::SlabType::Top).unwrap();
        assert_eq!(slab.java_collision(), Some(&[[0.0, 0.5, 0.0, 1.0, 1.0, 1.0]][..]));
    }

    #[test]
    fn every_java_state_has_a_shape() {
        let last = crate::BlockState::from_java_id(0).unwrap();
        assert!(last.java_collision().is_some());
        let mut id = 0;
        while let Some(s) = crate::BlockState::from_java_id(id) {
            assert!(s.java_collision().is_some() && s.java_outline().is_some(), "{id}");
            id += 1;
        }
        assert!(id > 30_000);
    }
}
