//! `BlockBehaviour.OffsetType.XZ`: where a column puts the shapes of flowers, bamboo and spikes.

use crate::generated::offsets::offset_limit;
use crate::state::BlockState;

/// `Mth.getSeed(x, 0, z)`.
fn seed(x: i32, z: i32) -> i64 {
    let seed = i64::from(x.wrapping_mul(3_129_871)) ^ i64::from(z).wrapping_mul(116_129_781);
    seed.wrapping_mul(seed).wrapping_mul(42_317_861).wrapping_add(seed.wrapping_mul(11)) >> 16
}

impl BlockState {
    /// `getOffset` at a column, `[x, z]`, which Java adds to the state's collision and outline boxes; `None` for the
    /// blocks whose shapes stay put.
    pub fn java_offset(self, x: i32, z: i32) -> Option<[f64; 2]> {
        let limit = offset_limit(self.block())?;
        let seed = seed(x, z);
        Some([seed, seed >> 8].map(|bits| ((f64::from((bits & 15) as f32 / 15.0) - 0.5) * 0.5).clamp(-limit, limit)))
    }
}

#[cfg(test)]
mod tests {
    use crate::Block;

    #[test]
    fn only_the_offset_blocks_move_and_within_their_limit() {
        assert_eq!(Block::Stone.default_state().java_offset(3, 4), None);
        for (block, limit) in [(Block::Bamboo, 0.25), (Block::PointedDripstone, 0.125)] {
            assert_eq!(block.default_state().java_offset(0, 0), Some([-limit; 2]));
            let shifts: Vec<f64> = (0..64).map(|x| block.default_state().java_offset(x, 7).unwrap()[0]).collect();
            assert!(shifts.iter().all(|s| s.abs() <= limit) && shifts.contains(&limit) && shifts.contains(&-limit), "{block:?} {shifts:?}");
        }
    }
}
