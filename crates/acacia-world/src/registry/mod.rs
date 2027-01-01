//! Block states in runtime-id order for 1.26.50+ (Geyser `block_palette.26_50.nbt`).
//!
//! Runtime id = index into the palette sorted by FNV-1 64 of the block name (stable, so states of
//! one block keep their canonical order). Custom blocks from `StartGame.block_properties` are merged
//! into that sort; see [`BlockRegistry::with_custom_blocks`].

mod blob;
mod java;
mod mining;
mod neutral;
mod offset;
mod state;

use std::ops::Range;
use std::sync::{Arc, LazyLock, OnceLock, Weak};

use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};

pub use mining::{Material, Mining, Tool, ToolKind, ToolTier};
pub use neutral::NeutralFlags;
pub use offset::SelectionOffset;
pub use state::{Aabb, BlockFlags, BlockState};

#[derive(Debug)]
pub struct BlockRegistry {
    states: Vec<BlockState>,
    air: u32,
    by_hash: OnceLock<FxHashMap<u32, u32>>,
    /// Each block's runtime ids: one run, as the palette is sorted by name.
    by_name: OnceLock<FxHashMap<&'static str, Range<u32>>>,
    /// Vanilla palette index → runtime id, for registries with custom blocks merged in.
    from_vanilla: OnceLock<Vec<u32>>,
    /// Ids are neutral state ids ([`BlockRegistry::java`]).
    pub(crate) ids_are_neutral: bool,
}

/// A block from `StartGame.block_properties`. `state_count` is the product of the value counts of
/// its `properties[].enum` lists (1 when it has none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomBlock {
    pub name: String,
    pub state_count: u32,
}

static VANILLA: LazyLock<Arc<BlockRegistry>> =
    LazyLock::new(|| Arc::new(BlockRegistry::from_states(blob::vanilla_states())));

impl BlockRegistry {
    pub fn vanilla() -> &'static BlockRegistry {
        &VANILLA
    }

    pub fn vanilla_arc() -> Arc<BlockRegistry> {
        VANILLA.clone()
    }

    /// Vanilla with `blocks` merged in, shared while alive: a swarm's bots on one server hold one copy
    /// (1.6 MB each), and a list that adds nothing new is vanilla itself.
    pub fn vanilla_with_custom_blocks(blocks: &[CustomBlock]) -> Arc<BlockRegistry> {
        type Shared = (Vec<CustomBlock>, Weak<BlockRegistry>);
        static LAST: LazyLock<Mutex<Option<Shared>>> = LazyLock::new(Mutex::default);
        let new: Vec<CustomBlock> = VANILLA.new_blocks(blocks).cloned().collect();
        if new.is_empty() {
            return VANILLA.clone();
        }
        let mut last = LAST.lock();
        if let Some((key, shared)) = &*last
            && *key == new
            && let Some(shared) = shared.upgrade()
        {
            return shared;
        }
        let registry = Arc::new(VANILLA.with_custom_blocks(&new));
        *last = Some((new, Arc::downgrade(&registry)));
        registry
    }

    fn from_states(states: Vec<BlockState>) -> Self {
        let air = states
            .iter()
            .position(|s| s.name == "minecraft:air")
            .expect("palette has minecraft:air") as u32;
        BlockRegistry { states, air, by_hash: OnceLock::new(), by_name: OnceLock::new(), from_vanilla: OnceLock::new(), ids_are_neutral: false }
    }

    /// The runtime id of an edition-neutral state. `None` past the neutral range.
    pub fn runtime_id_of(&self, state: acacia_registry::BlockState) -> Option<u32> {
        if self.ids_are_neutral {
            return (state.id() < self.states.len() as u32).then_some(state.id());
        }
        let vanilla = *neutral::TABLES.from_neutral.get(state.id() as usize)?;
        let from_vanilla = self.from_vanilla.get_or_init(|| {
            (0u32..).zip(&self.states).filter(|(_, s)| s.neutral.is_some()).map(|(id, _)| id).collect()
        });
        from_vanilla.get(vanilla as usize).copied()
    }

    /// The runtime ids of the block `name`; empty for one the registry does not have.
    fn ids_of(&self, name: &str) -> Range<u32> {
        let index = self.by_name.get_or_init(|| {
            let mut index: FxHashMap<&'static str, Range<u32>> = FxHashMap::default();
            for (id, state) in (0u32..).zip(&self.states) {
                index.entry(state.name).and_modify(|ids| ids.end = id + 1).or_insert(id..id + 1);
            }
            index
        });
        index.get(name).cloned().unwrap_or(0..0)
    }

    /// Runtime id for a hashed network id (see [`BlockState::network_hash`]).
    pub fn runtime_id_from_hash(&self, hash: u32) -> Option<u32> {
        let map = self.by_hash.get_or_init(|| {
            let hashed = self.states.iter().enumerate().filter(|(_, s)| s.network_hash != 0);
            hashed.map(|(i, s)| (s.network_hash, i as u32)).collect()
        });
        map.get(&hash).copied()
    }

    /// Inverse of [`BlockRegistry::runtime_id_from_hash`], for encoding chunks with hashed ids.
    /// Unknown ids and custom blocks (which have no hash) give 0.
    pub fn network_hash(&self, runtime_id: u32) -> u32 {
        self.get(runtime_id).map_or(0, |s| s.network_hash)
    }

    /// Registry with custom blocks merged in the client's order. Names already present are skipped:
    /// since 26.50 servers also list data-driven vanilla blocks (wool stairs etc.) in
    /// `block_properties`, and those are already part of the vanilla palette.
    /// Custom states have no properties and collide as full cubes.
    pub fn with_custom_blocks(&self, blocks: &[CustomBlock]) -> BlockRegistry {
        let mut states = self.states.clone();
        for b in self.new_blocks(blocks) {
            let name = intern(&b.name);
            states.extend((0..b.state_count.max(1)).map(|_| custom_state(name)));
        }
        states.sort_by_key(|s| fnv1_64(s.name));
        BlockRegistry::from_states(states)
    }

    /// The air runtime id [`BlockRegistry::with_custom_blocks`] would have, without building it.
    pub fn air_id_with_custom_blocks(&self, blocks: &[CustomBlock]) -> u32 {
        let air = fnv1_64("minecraft:air");
        let before = self.new_blocks(blocks).filter(|b| fnv1_64(&b.name) < air);
        self.air + before.map(|b| b.state_count.max(1)).sum::<u32>()
    }

    fn new_blocks<'a>(&self, blocks: &'a [CustomBlock]) -> impl Iterator<Item = &'a CustomBlock> {
        let known: FxHashSet<&str> = self.states.iter().map(|s| s.name).collect();
        blocks.iter().filter(move |b| !known.contains(b.name.as_str()))
    }

    pub fn get(&self, runtime_id: u32) -> Option<&BlockState> {
        self.states.get(runtime_id as usize)
    }

    pub fn air_id(&self) -> u32 {
        self.air
    }

    pub fn len(&self) -> usize {
        self.states.len()
    }

    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// `properties` is `k=v` pairs in any order (`""` for none).
    pub fn find(&self, name: &str, properties: &str) -> Option<u32> {
        let mut want: Vec<&str> = properties.split(',').filter(|s| !s.is_empty()).collect();
        want.sort_unstable();
        let want = want.join(",");
        self.states_of(name).find(|(_, s)| s.properties == want).map(|(id, _)| id)
    }

    /// All `(runtime_id, state)` of one block.
    pub fn states_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = (u32, &'a BlockState)> {
        self.ids_of(name).map(|id| (id, &self.states[id as usize]))
    }
}

fn custom_state(name: &'static str) -> BlockState {
    static FULL: [Aabb; 1] = [Aabb::FULL];
    BlockState {
        name,
        properties: "",
        boxes: &FULL,
        selection: &FULL,
        selection_offset: SelectionOffset::None,
        friction: 0.6,
        flags: BlockFlags::FULL_CUBE,
        liquid_depth: 0,
        network_hash: 0,
        mining: Mining::UNKNOWN,
        light_emission: 0,
        light_filter: 15,
        neutral: None,
        neutral_flags: NeutralFlags::default(),
    }
}

/// Custom block names live as long as the process; each distinct name is leaked once.
fn intern(name: &str) -> &'static str {
    static NAMES: LazyLock<Mutex<FxHashSet<&'static str>>> = LazyLock::new(Default::default);
    let mut names = NAMES.lock();
    if let Some(n) = names.get(name) {
        return n;
    }
    let leaked: &'static str = Box::leak(name.into());
    names.insert(leaked);
    leaked
}

/// FNV-1 (multiply, then xor) 64-bit, the block-name sort key of the client and Geyser.
pub fn fnv1_64(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h: u64, b| {
        h.wrapping_mul(0x0000_0100_0000_01b3) ^ b as u64
    })
}
