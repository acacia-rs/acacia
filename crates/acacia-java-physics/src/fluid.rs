use acacia_registry::prop::{Level, Waterlogged};
use acacia_registry::{Block, BlockState, BlockTag};

use crate::aabb::Aabb;
use crate::collide::{full_face, Blocks};
use crate::fluid_scan::FluidScan;
use crate::mth::{floor, normalize};
use crate::player::Player;

const HORIZONTAL: [([i32; 3], Face); 4] = [
    ([0, 0, -1], Face::North),
    ([1, 0, 0], Face::East),
    ([0, 0, 1], Face::South),
    ([-1, 0, 0], Face::West),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Down,
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fluid {
    pub lava: bool,
    pub source: bool,
    pub amount: u8,
    pub falling: bool,
}

impl Fluid {
    fn own_height(self) -> f32 {
        self.amount as f32 / 9.0
    }
}

const SOURCE_WATER: Fluid = Fluid { lava: false, source: true, amount: 8, falling: false };

fn from_level(lava: bool, level: u8) -> Fluid {
    match level {
        0 => Fluid { lava, source: true, amount: 8, falling: false },
        1..=7 => Fluid { lava, source: false, amount: 8 - level, falling: false },
        _ => Fluid { lava, source: false, amount: 8, falling: true },
    }
}

pub fn fluid_of(state: BlockState) -> Option<Fluid> {
    match state.block() {
        Block::Water => return Some(from_level(false, state.get(Level).unwrap_or(0))),
        Block::Lava => return Some(from_level(true, state.get(Level).unwrap_or(0))),
        Block::BubbleColumn | Block::Kelp | Block::KelpPlant | Block::Seagrass | Block::TallSeagrass => return Some(SOURCE_WATER),
        _ => {}
    }
    (state.get(Waterlogged) == Some(true)).then_some(SOURCE_WATER)
}

pub(crate) fn fluid_at(world: &impl Blocks, pos: [i32; 3]) -> Option<Fluid> {
    fluid_of(world.block_state(pos))
}

/// `LevelReader.containsAnyLiquid`: a box that ends on a cell's edge counts the cell beyond it too.
pub fn contains_any_liquid(world: &impl Blocks, area: &Aabb) -> bool {
    let low = area.min.map(floor);
    let high = area.max.map(floor);
    (low[0]..=high[0]).any(|x| (low[1]..=high[1]).any(|y| (low[2]..=high[2]).any(|z| fluid_at(world, [x, y, z]).is_some())))
}

fn offset(pos: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]]
}

/// `FluidState.getHeight`.
pub(crate) fn height(world: &impl Blocks, pos: [i32; 3], fluid: Fluid) -> f32 {
    let above = fluid_at(world, offset(pos, [0, 1, 0]));
    if above.is_some_and(|a| a.lava == fluid.lava) { 1.0 } else { fluid.own_height() }
}

pub(crate) fn camera_height(world: &impl Blocks, pos: [i32; 3], fluid: Fluid) -> f32 {
    if fluid.source && full_face(world.block_state(offset(pos, [0, 1, 0])), Face::Down) {
        return 1.0;
    }
    height(world, pos, fluid)
}

fn solid_face(world: &impl Blocks, pos: [i32; 3], face: Face, lava: bool) -> bool {
    let state = world.block_state(pos);
    if fluid_of(state).is_some_and(|f| f.lava == lava) || matches!(state.block(), Block::Ice | Block::FrostedIce | Block::BrittleIce) {
        return false;
    }
    full_face(state, face)
}

pub(crate) fn flow(world: &impl Blocks, pos: [i32; 3], fluid: Fluid) -> [f64; 3] {
    let affects = |f: Option<Fluid>| f.is_none_or(|f| f.lava == fluid.lava);
    let (mut flow_x, mut flow_z) = (0.0_f64, 0.0_f64);
    for (step, _) in HORIZONTAL {
        let side = offset(pos, step);
        let neighbour = fluid_at(world, side);
        if !affects(neighbour) {
            continue;
        }
        let side_height = neighbour.map_or(0.0, Fluid::own_height);
        let mut distance = 0.0_f32;
        if side_height == 0.0 {
            if !world.block_state(side).block().is(BlockTag::BlocksFluidFlow) {
                let below = fluid_at(world, offset(side, [0, -1, 0]));
                if affects(below) {
                    let below_height = below.map_or(0.0, Fluid::own_height);
                    if below_height > 0.0 {
                        distance = fluid.own_height() - (below_height - 0.8888889);
                    }
                }
            }
        } else if side_height > 0.0 {
            distance = fluid.own_height() - side_height;
        }
        if distance != 0.0 {
            flow_x += (step[0] as f32 * distance) as f64;
            flow_z += (step[2] as f32 * distance) as f64;
        }
    }
    let mut current = [flow_x, 0.0, flow_z];
    if fluid.falling {
        for (step, face) in HORIZONTAL {
            let side = offset(pos, step);
            if solid_face(world, side, face, fluid.lava) || solid_face(world, offset(side, [0, 1, 0]), face, fluid.lava) {
                current = normalize(current);
                current[1] += -6.0;
                break;
            }
        }
    }
    normalize(current)
}

impl Player {
    /// `Entity.updateFluidInteraction`, including the push from currents.
    pub(crate) fn update_fluids(&mut self, world: &impl Blocks) {
        let pushed = self.mount.map_or(!self.flying, |m| m.pushed_by_fluids);
        let scan = FluidScan::of(world, self.bounding_box(), Some((self.eye_y(), self.block_pos())), pushed);
        self.fluids = scan.contact;
        self.in_water = self.fluids.height(false) > 0.0;
        if pushed {
            scan.push(&mut self.delta, self.fast_lava, self.mount.is_none());
        }
    }

    pub(crate) fn water_at_block(&self, world: &impl Blocks) -> bool {
        fluid_at(world, self.block_pos()).is_some_and(|f| !f.lava)
    }

    pub(crate) fn fluid_above_feet(&self, world: &impl Blocks) -> bool {
        let pos = [floor(self.pos[0]), floor(self.pos[1] + 1.0 - 0.1), floor(self.pos[2])];
        fluid_at(world, pos).is_some()
    }
}
