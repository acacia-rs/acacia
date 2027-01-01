//! The landing columns a leap is looked for in, relative to its node, with the cells the straight line to each
//! crosses.

use std::sync::LazyLock;

/// Farthest cardinal leap (blocks to the landing cell): the widest gap with a run-up long enough to hop along
/// ([`LeapCtl::hops`](super::leap::LeapCtl::hops): a hop is about four blocks).
pub(super) const MAX_CARDINAL: i32 = 11;
/// Farthest cardinal leap with a plain run-up.
pub(super) const MAX_PLAIN: i32 = 7;
/// Farthest landing off the axes, along its longer side.
const MAX_OFF_AXIS: i32 = 7;
/// Widest gap (blocks between the two cells) of an off-axis landing offered: what a jump onto the lowest dry floor
/// spans. Which of them a node's jump reaches is the arc's to say ([`JumpArc::spans`](super::arc::JumpArc::spans)).
const MAX_DIAGONAL_GAP: f32 = 6.0;

/// A landing column relative to the node and the cells the straight line to it crosses.
pub(super) struct Offset {
    pub to: (i32, i32),
    /// `to` divided by its components' greatest common divisor: offsets on one line share it.
    pub unit: (i32, i32),
    pub crossed: Vec<(i32, i32)>,
    pub diagonal: bool,
}

fn gcd(a: i32, b: i32) -> i32 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Every offset, nearest first, so a blocked cell is found before the targets it shadows.
pub(super) static OFFSETS: LazyLock<Vec<Offset>> = LazyLock::new(|| {
    let diagonals = (2..=MAX_OFF_AXIS).flat_map(|a| (1..=a).map(move |b| (a, b))).filter(|&(a, b)| ((a - 1) as f32).hypot((b - 1) as f32) <= MAX_DIAGONAL_GAP);
    let mut tos: Vec<(i32, i32)> = (2..=MAX_CARDINAL).map(|k| (k, 0)).chain(diagonals).collect();
    tos = tos.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).flat_map(|(a, b)| [(a, b), (-a, b), (a, -b), (-a, -b)]).collect();
    tos.sort_by_key(|&(a, b)| (a * a + b * b, a, b));
    tos.dedup();
    tos.into_iter()
        .map(|to| {
            let g = gcd(to.0, to.1);
            Offset { to, unit: (to.0 / g, to.1 / g), crossed: crossed(to), diagonal: to.0 != 0 && to.1 != 0 }
        })
        .collect()
});

/// Cells (besides both ends) the segment between the two cell centres passes through.
fn crossed((a, b): (i32, i32)) -> Vec<(i32, i32)> {
    let steps = 16 * (a.abs() + b.abs());
    let mut out: Vec<(i32, i32)> = Vec::new();
    for i in 1..steps {
        let f = i as f32 / steps as f32;
        let c = ((0.5 + a as f32 * f).floor() as i32, (0.5 + b as f32 * f).floor() as i32);
        if c != (0, 0) && c != (a, b) && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}
