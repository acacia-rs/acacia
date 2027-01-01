//! One solid thing in a collision query: a block's boxes, moved by its column's offset, or an entity's.

use acacia_registry::{BlockState, CollisionBox};

use crate::aabb::Aabb;
use crate::collide::EPS;

/// The one box of a bamboo or a spike where its column puts it; `None` for blocks that stay put.
fn offset_box(state: BlockState, boxes: &[CollisionBox], x: i32, z: i32) -> Option<CollisionBox> {
    let &[[x0, y0, z0, x1, y1, z1]] = boxes else { return None };
    let [dx, dz] = state.java_offset(x, z)?;
    Some([x0 + dx, y0, z0 + dz, x1 + dx, y1, z1 + dz])
}

enum Boxes {
    Block(&'static [CollisionBox]),
    Own([CollisionBox; 1]),
}

pub(crate) struct Shape {
    pub pos: [i32; 3],
    boxes: Boxes,
}

impl Shape {
    pub fn block(pos: [i32; 3], state: BlockState, boxes: &'static [CollisionBox]) -> Self {
        let own = offset_box(state, boxes, pos[0], pos[2]);
        Self { pos, boxes: own.map_or(Boxes::Block(boxes), |b| Boxes::Own([b])) }
    }

    pub fn entity(bounds: &Aabb) -> Self {
        let ([x0, y0, z0], [x1, y1, z1]) = (bounds.min, bounds.max);
        Self { pos: [0; 3], boxes: Boxes::Own([[x0, y0, z0, x1, y1, z1]]) }
    }

    fn boxes(&self) -> &[CollisionBox] {
        match &self.boxes {
            Boxes::Block(b) => b,
            Boxes::Own(b) => b,
        }
    }

    fn offset(&self) -> [f64; 3] {
        self.pos.map(|v| v as f64)
    }

    pub fn collide(&self, axis: usize, moving: &Aabb, mut distance: f64) -> f64 {
        if distance.abs() < EPS {
            return 0.0;
        }
        let at = self.offset();
        let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
        for part in self.boxes() {
            let (lo, hi) = part.split_at(3);
            let overlaps = |o: usize| lo[o] + at[o] < moving.max[o] - EPS && hi[o] + at[o] > moving.min[o] + EPS;
            if !overlaps(b) || !overlaps(c) {
                continue;
            }
            if distance > 0.0 {
                let wall = lo[axis] + at[axis] - moving.max[axis];
                if wall >= -EPS {
                    distance = distance.min(wall);
                }
            } else {
                let wall = hi[axis] + at[axis] - moving.min[axis];
                if wall <= EPS {
                    distance = distance.max(wall);
                }
            }
        }
        distance
    }

    pub fn intersects(&self, area: &Aabb) -> bool {
        let at = self.offset();
        self.boxes().iter().any(|b| {
            let part = Aabb {
                min: [b[0] + at[0], b[1] + at[1], b[2] + at[2]],
                max: [b[3] + at[0], b[4] + at[1], b[5] + at[2]],
            };
            part.intersects(area)
        })
    }

    pub fn y_coords(&self) -> Vec<f64> {
        let mut ys: Vec<f64> = self.boxes().iter().flat_map(|b| [b[1], b[4]]).collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup();
        ys.iter().map(|y| y + self.pos[1] as f64).collect()
    }
}
