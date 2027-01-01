//! `forge`: the Bedrock control. Each tick of a walk also sends a forged input half a block ahead, which an
//! anticheat that is on must correct (java_gate has Java's controls).

use crate::drills::{check, start, Outcome};
use crate::forge::forge;
use crate::Drill;

pub const NAMES: &[&str] = &["forge"];

pub async fn run(d: &mut Drill, x: i32) -> Outcome {
    let base = start(d, x, &[]).await?;
    for _ in 0..40 {
        d.walk(1, 1.0, false, false).await?;
        if !forge(&d.bot) {
            return Err("forge needs DRILL_BEDROCK".into());
        }
    }
    let caught = d.setbacks() - base;
    Ok((base, check(caught > 0, || "the forged inputs went unnoticed".to_owned())))
}
