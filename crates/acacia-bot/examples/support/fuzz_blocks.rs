//! The blocks the movement fuzzer builds from.

pub const FLOORS: &[&str] = &["ice", "packed_ice", "blue_ice", "slime", "honey_block", "soul_sand"];
pub const OBSTACLES: &[&str] = &["stone", "glass", "smooth_stone_slab", "oak_stairs", "oak_fence", "cobblestone_wall", "white_carpet"];
/// Climbables lean on a stone column on their -z side (ladders and vines need one to face).
pub const CLIMBABLES: &[&str] = &["ladder [\"facing_direction\"=3]", "vine [\"vine_direction_bits\"=4]", "scaffolding", "twisting_vines"];
pub const INSIDE: &[&str] = &["powder_snow", "sweet_berry_bush [\"growth\"=3]"];
pub const SHAPES: &[&str] = &[
    "oak_fence_gate",
    "oak_trapdoor",
    "iron_bars",
    "glass_pane",
    "snow_layer [\"height\"=1]",
    "snow_layer [\"height\"=2]",
    "snow_layer [\"height\"=4]",
];
pub const COLUMN_BASES: &[&str] = &["soul_sand", "magma"];
/// `FUZZ_SHAPES=1`: a round of mostly these, the partial boxes the plain rounds leave out.
pub const MORE_SHAPES: &[&str] = &[
    "bed", "cake", "cauldron", "hopper", "lantern", "soul_lantern [\"hanging\"=true]", "daylight_detector", "end_rod", "pointed_dripstone", "azalea",
    "big_dripleaf [\"big_dripleaf_head\"=true]", "farmland", "grass_path", "campfire [\"extinguished\"=true]", "chest", "ender_chest", "anvil",
    "brewing_stand", "stonecutter_block", "enchanting_table", "lectern", "grindstone", "bell", "composter", "candle", "sea_pickle", "turtle_egg",
    "flower_pot", "skeleton_skull", "conduit", "iron_chain", "heavy_core", "decorated_pot", "mud", "bamboo", "chorus_plant", "end_portal_frame",
    "dragon_egg", "sniffer_egg", "amethyst_cluster", "unpowered_repeater", "trapdoor [\"open_bit\"=true]", "iron_door", "piston_arm_collision",
    "nether_brick_fence", "cut_copper_stairs", "slime", "scaffolding", "small_dripleaf_block", "cocoa",
];
