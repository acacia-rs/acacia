//! Finding blocks in a chunk: a palette check first, then only the sections that hold a wanted id.

use acacia_physics::BlockPos;
use acacia_world::{Chunk, SECTION_VOLUME};

/// Every block (layer 0) of `chunk` whose runtime id `want`s, with its position.
pub fn scan(chunk: &Chunk, want: &dyn Fn(u32) -> bool) -> Vec<(u32, BlockPos)> {
    let mut found = Vec::new();
    if !chunk.palette_ids().any(want) {
        return found;
    }
    let (mut blocks, mut liquid) = ([0; SECTION_VOLUME], [0; SECTION_VOLUME]);
    let min_y = chunk.dimension().min_y;
    for index in 0..chunk.section_count() {
        if chunk.section_uniform(index).is_some_and(|id| !want(id)) || !chunk.copy_section(index, &mut blocks, &mut liquid) {
            continue;
        }
        for (i, &id) in blocks.iter().enumerate().filter(|&(_, &id)| want(id)) {
            // XZY order: (x << 8) | (z << 4) | y.
            let (x, z, y) = ((i >> 8) as i32, ((i >> 4) & 15) as i32, (i & 15) as i32);
            found.push((id, [chunk.x * 16 + x, min_y + index as i32 * 16 + y, chunk.z * 16 + z]));
        }
    }
    found
}
