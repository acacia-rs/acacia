//! Vanilla block-breaking time.
//!
//! Bedrock semantics (Dragonfly `server/block/break_info.go` `BreakDuration`, PocketMine
//! `BlockBreakInfo::getBreakTime`): the effective tool's tier speed (1 by hand, for the wrong tool,
//! or for a tool below the block's harvest tier), + level² + 1 for Efficiency, × (1 + 0.2 × Haste),
//! × Mining Fatigue (0.3 / 0.09 / 0.0027 / 0.00081, Java and Geyser), ÷ 5 under water without Aqua
//! Affinity, ÷ 5 off the ground. Damage per tick = speed / hardness / (30 if harvestable else 100);
//! the block breaks after ceil(1 / damage) ticks. Sword and shears speeds follow Java 1.21
//! (cobweb 15, leaves/wool/vines 15/5/2 for shears, 1.5 for swords on plants), which is never
//! faster than Bedrock. Geyser checks progress with Java semantics (≥ 0.65 at `PredictBreak`),
//! which is equal to or faster than this, so these times pass there too.

use acacia_world::{Material, Mining, Tool, ToolKind, ToolTier};

/// Everything about the player that changes how fast it breaks blocks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BreakConditions {
    /// Held tool; `None` for the hand or any item that is not a tool.
    pub tool: Option<Tool>,
    /// Efficiency level of the held tool.
    pub efficiency: u8,
    /// Haste (or Conduit Power) level, 0 when absent.
    pub haste: u8,
    pub mining_fatigue: u8,
    /// Eyes in water without Aqua Affinity.
    pub underwater: bool,
    pub on_ground: bool,
}

/// Ticks from `StartBreak` until the block breaks (1 = instantly); `None` if it cannot be broken
/// or its hardness is unknown (custom blocks).
pub fn break_ticks(mining: &Mining, c: &BreakConditions) -> Option<u32> {
    let (speed, divisor) = match damage(mining, c)? {
        Damage::Instant => return Some(1),
        Damage::Per { speed, divisor } => (speed, divisor),
    };
    let ticks = f64::from(mining.hardness) * divisor / f64::from(speed);
    // Hardnesses like 0.6 are not exact in f32; the epsilon keeps 18.0000007 from rounding up to 19.
    Some((ticks - 1e-4).ceil().max(1.0) as u32)
}

/// Java's `getDestroyProgress`: the share of the block one tick of digging takes, 1 or more when the start breaks it.
#[cfg(any(test, feature = "java"))]
pub fn java_progress(mining: &Mining, c: &BreakConditions) -> Option<f32> {
    Some(match damage(mining, c)? {
        Damage::Instant => 1.0,
        Damage::Per { speed, divisor } => speed / mining.hardness / divisor as f32,
    })
}

/// Java's dig in ticks after `START_DESTROY_BLOCK`, 0 when the start breaks it: `MultiPlayerGameMode` sums each
/// tick's [`java_progress`] in f32 and stops at 1, so stone by hand takes 151, not 150.
#[cfg(test)]
fn java_dig_ticks(mining: &Mining, c: &BreakConditions) -> Option<u32> {
    let per_tick = java_progress(mining, c)?;
    if per_tick >= 1.0 {
        return Some(0);
    }
    let (mut done, mut ticks) = (0.0_f32, 0);
    while done < 1.0 {
        done += per_tick;
        ticks += 1;
    }
    Some(ticks)
}

enum Damage {
    Instant,
    Per { speed: f32, divisor: f64 },
}

fn damage(mining: &Mining, c: &BreakConditions) -> Option<Damage> {
    let hardness = mining.hardness;
    if hardness.is_nan() || mining.is_unbreakable() {
        return None;
    }
    let harvestable = mining.can_harvest(c.tool);
    let Some(mut speed) = tool_speed(mining.material, c.tool) else { return Some(Damage::Instant) };
    if !harvestable {
        speed = 1.0;
    }
    if speed > 1.0 && c.efficiency > 0 {
        speed += f32::from(c.efficiency).powi(2) + 1.0;
    }
    speed *= 1.0 + 0.2 * f32::from(c.haste);
    speed *= match c.mining_fatigue {
        0 => 1.0,
        1 => 0.3,
        2 => 0.09,
        3 => 0.0027,
        _ => 0.00081,
    };
    if c.underwater {
        speed /= 5.0;
    }
    if !c.on_ground {
        speed /= 5.0;
    }
    if hardness == 0.0 {
        return Some(Damage::Instant);
    }
    Some(Damage::Per { speed, divisor: if harvestable { 30.0 } else { 100.0 } })
}

/// Mining speed of `tool` on `material`, `None` when it breaks the block instantly.
fn tool_speed(material: Material, tool: Option<Tool>) -> Option<f32> {
    use Material as M;
    use ToolKind as K;
    let Some(tool) = tool else { return Some(1.0) };
    let tier = tool.tier.map_or(1.0, ToolTier::speed);
    Some(match (material, tool.kind) {
        (M::SwordInstant, K::Sword) => return None,
        (M::Cobweb, K::Sword | K::Shears) | (M::Leaves, K::Shears) => 15.0,
        (M::Wool, K::Shears) => 5.0,
        (M::Vine, K::Shears) => 2.0,
        (M::Leaves | M::Plant | M::Gourd | M::Vine, K::Sword) => 1.5,
        (M::Pickaxe, K::Pickaxe)
        | (M::Shovel, K::Shovel)
        | (M::Axe | M::Plant | M::Gourd | M::Vine, K::Axe)
        | (M::Hoe | M::Leaves, K::Hoe) => tier,
        _ => 1.0,
    })
}

/// Destroy progress summed tick by tick at each tick's own speed, as BDS sums it: jumping, entering water or
/// an effect mid-break changes the remaining time, not the whole break.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Progress {
    done: f64,
    ticks: u32,
}

impl Progress {
    /// One tick of mining at `ticks_now`, the break time under this tick's conditions; true when it finishes.
    pub fn step(&mut self, ticks_now: u32) -> bool {
        self.ticks += 1;
        self.done += 1.0 / f64::from(ticks_now.max(1));
        self.done >= 1.0 - 1e-9
    }

    /// One Java tick: `continueDestroyBlock` adds this tick's [`java_progress`] in f32; true when it reaches 1.
    #[cfg(feature = "java")]
    pub fn add_java(&mut self, progress: f32) -> bool {
        self.ticks += 1;
        let done = self.done as f32 + progress;
        self.done = f64::from(done);
        done >= 1.0
    }

    /// Ticks mined so far.
    pub fn ticks(&self) -> u32 {
        self.ticks
    }

    pub fn fraction(&self) -> f32 {
        self.done.min(1.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use acacia_world::BlockRegistry;

    use super::*;

    #[test]
    fn progress_finishes_on_the_last_tick_and_follows_slowdowns() {
        let mut p = Progress::default();
        assert!(!(0..17).any(|_| p.step(18)));
        assert!(p.step(18), "18 ticks at 18 per break");
        let mut p = Progress::default();
        assert!(!(0..9).any(|_| p.step(18)));
        assert!(!(0..44).any(|_| p.step(90)), "airborne: five times slower");
        assert!(p.step(90));
        assert_eq!(p.ticks(), 54);
    }

    fn mining(name: &str) -> Mining {
        BlockRegistry::vanilla().states_of(name).next().unwrap().1.mining
    }

    fn ticks(block: &str, tool: &str, tweak: impl FnOnce(&mut BreakConditions)) -> Option<u32> {
        let mut c = BreakConditions { tool: Tool::from_identifier(tool), on_ground: true, ..BreakConditions::default() };
        tweak(&mut c);
        break_ticks(&mining(block), &c)
    }

    #[test]
    fn vanilla_times() {
        // Bedrock wiki / in-game: stone by hand 7.5 s, wooden pickaxe 1.15 s; dirt by hand 0.75 s;
        // obsidian with a diamond pickaxe 6.6 s (hardness 35; Java has 50).
        assert_eq!(ticks("minecraft:stone", "", |_| {}), Some(150));
        assert_eq!(ticks("minecraft:stone", "minecraft:wooden_pickaxe", |_| {}), Some(23));
        assert_eq!(ticks("minecraft:dirt", "", |_| {}), Some(15));
        assert_eq!(ticks("minecraft:obsidian", "minecraft:diamond_pickaxe", |_| {}), Some(132));
        assert_eq!(ticks("minecraft:oak_log", "minecraft:stone_axe", |_| {}), Some(15));
        assert_eq!(ticks("minecraft:dirt", "minecraft:iron_shovel", |_| {}), Some(3));
    }

    #[test]
    fn java_sums_progress_in_f32() {
        let java = |block: &str, tool: &str| java_dig_ticks(&mining(block), &BreakConditions { tool: Tool::from_identifier(tool), on_ground: true, ..BreakConditions::default() });
        assert_eq!(java("minecraft:dirt", ""), Some(15));
        assert_eq!(java("minecraft:grass_block", ""), Some(18));
        assert_eq!(java("minecraft:stone", ""), Some(151));
        assert_eq!(java("minecraft:short_grass", ""), Some(0));
    }

    #[test]
    fn harvest_tier_and_wrong_tool() {
        // Wooden pickaxe cannot harvest iron ore: no tier bonus and the ×100 divisor (Bedrock).
        assert_eq!(ticks("minecraft:iron_ore", "minecraft:wooden_pickaxe", |_| {}), Some(300));
        assert_eq!(ticks("minecraft:iron_ore", "minecraft:stone_pickaxe", |_| {}), Some(23));
        assert_eq!(ticks("minecraft:stone", "minecraft:diamond_shovel", |_| {}), Some(150));
        assert_eq!(ticks("minecraft:stone", "minecraft:apple", |_| {}), Some(150));
    }

    #[test]
    fn modifiers() {
        assert_eq!(ticks("minecraft:stone", "minecraft:diamond_pickaxe", |c| c.efficiency = 5), Some(2));
        assert_eq!(ticks("minecraft:stone", "minecraft:wooden_pickaxe", |c| c.on_ground = false), Some(113));
        assert_eq!(ticks("minecraft:stone", "minecraft:wooden_pickaxe", |c| c.underwater = true), Some(113));
        assert_eq!(ticks("minecraft:stone", "minecraft:wooden_pickaxe", |c| c.haste = 2), Some(17));
        assert_eq!(ticks("minecraft:stone", "minecraft:wooden_pickaxe", |c| c.mining_fatigue = 1), Some(75));
        // Efficiency does nothing for a tool that is not effective on the block.
        assert_eq!(ticks("minecraft:stone", "minecraft:diamond_axe", |c| c.efficiency = 5), Some(150));
    }

    #[test]
    fn special_tools_and_blocks() {
        assert_eq!(ticks("minecraft:web", "minecraft:iron_sword", |_| {}), Some(8));
        assert_eq!(ticks("minecraft:web", "", |_| {}), Some(400));
        assert_eq!(ticks("minecraft:white_wool", "minecraft:shears", |_| {}), Some(5));
        assert_eq!(ticks("minecraft:oak_leaves", "minecraft:shears", |_| {}), Some(1));
        assert_eq!(ticks("minecraft:bamboo", "minecraft:wooden_sword", |_| {}), Some(1));
        assert_eq!(ticks("minecraft:short_grass", "", |_| {}), Some(1));
        assert_eq!(ticks("minecraft:bedrock", "minecraft:netherite_pickaxe", |_| {}), None);
    }
}
