//! Finding blocks by name round a position: every block in the live view, and indexed ones ([`indexes`]) in the
//! chunk cache's copies of chunks out of view.

use acacia_physics::BlockPos;

use super::WorldTracker;
#[cfg(doc)]
use super::disk::indexes;
use super::scan::scan;

impl WorldTracker {
    /// Up to `limit` blocks whose name `want`s within `radius` chunks of `centre`, nearest first. Out of view only
    /// indexed blocks are found, from the cache (none without one).
    pub fn find_blocks(&self, want: &dyn Fn(&str) -> bool, centre: BlockPos, radius: i32, limit: usize) -> Vec<BlockPos> {
        let (Some(view), Some(registry)) = (&self.view, &self.registry) else { return Vec::new() };
        let wanted: Vec<bool> = (0..registry.len() as u32).map(|id| registry.get(id).is_some_and(|s| want(s.name))).collect();
        let want_id = |id: u32| wanted.get(id as usize).copied().unwrap_or(false);
        let at = (centre[0] >> 4, centre[2] >> 4);
        let near = |(x, z): (i32, i32)| (x - at.0).abs() <= radius && (z - at.1).abs() <= radius;
        let mut found: Vec<BlockPos> = view
            .positions()
            .filter(|&p| near(p))
            .filter_map(|(x, z)| view.chunk(x, z))
            .flat_map(|c| scan(&c.read(), &want_id))
            .map(|(_, p)| p)
            .collect();
        if let Some(cache) = &self.cache {
            found.extend(cache.find(at, radius, &want_id, &|(x, z)| view.chunk(x, z).is_some()).into_iter().map(|(_, p)| p));
        }
        let dist = |p: &BlockPos| (0..3).map(|i| i64::from(p[i] - centre[i]).pow(2)).sum::<i64>();
        found.sort_by_key(dist);
        found.truncate(limit);
        found
    }
}
