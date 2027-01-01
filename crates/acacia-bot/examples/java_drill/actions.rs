//! What combat and building checks watch: `combat` kills husks that walk at the bot, `combat_strafe` hits while
//! circling, `bridge` bridges a gap with held blocks, `goto` takes the pathfinder over a mixed course, `dig_through`
//! digs a path through a wall, and `pillar` climbs by jump-placing.

use acacia_bot::pathfind::{Goal, GotoOpts};

use crate::drills::{check, start, Outcome};
use crate::{Drill, FLOOR};

pub const NAMES: &[&str] = &["combat", "combat_strafe", "bridge", "goto", "dig_through", "pillar"];

const SURFACE: i32 = FLOOR + 1;
/// A sword's full recharge, a player's pace between swings.
const SWING_TICKS: u32 = 13;

fn husks(d: &Drill) -> Vec<u64> {
    let at = d.feet();
    let near = |p: &acacia_bot::proto::types::Vec3f| (f64::from(p.x) - at[0]).hypot(f64::from(p.z) - at[2]) < 12.0;
    d.bot.state().entities.iter().filter(|e| e.kind.contains("husk") && near(&e.position)).map(|e| e.runtime_id).collect()
}

async fn combat(d: &mut Drill, x: i32, strafe: bool) -> Outcome {
    let summon = |dx: i32, dz: i32| format!("summon husk {} {SURFACE} {dz} {{IsBaby:0b,PersistenceRequired:1b}}", x + dx);
    let (one, two) = (summon(7, 0), summon(9, 2));
    let base = start(d, x, &["difficulty easy", "effect give @s resistance 60 4 true", "give @s iron_sword", &one, &two]).await?;
    let mut hits = 0;
    for tick in 0..500 {
        let targets = husks(d);
        let Some(&target) = targets.first() else { break };
        if let Some(e) = d.bot.state().entities.get(target) {
            let p = [e.position.x, e.position.y, e.position.z];
            let at = d.feet();
            let yaw = (-(p[0] - at[0] as f32)).atan2(p[2] - at[2] as f32).to_degrees();
            if let Some(c) = d.bot.controls() {
                (c.yaw, c.pitch) = (yaw, 10.0);
                let away = (f64::from(p[0]) - at[0]).hypot(f64::from(p[2]) - at[2]);
                c.forward = if away > 2.5 { 1.0 } else { 0.0 };
                c.strafe = if !strafe { 0.0 } else if tick / 20 % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        if tick % SWING_TICKS == 0 && d.bot.attack(target).await.is_ok() {
            hits += 1;
        }
        d.ticks(1).await?;
    }
    if let Some(c) = d.bot.controls() {
        c.stop();
    }
    d.ticks(20).await?;
    let left = husks(d).len();
    d.bot.command("difficulty peaceful");
    d.ticks(5).await?;
    Ok((base, check(left == 0 && hits >= 4, || format!("{hits} hits, {left} husks left"))))
}

async fn go(d: &mut Drill, x: i32, goal: [i32; 3], dig: bool, bridge: bool, extra: &[String]) -> Outcome {
    let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
    let base = start(d, x, &extra).await?;
    let mut opts = GotoOpts::default();
    (opts.search.allow_dig, opts.search.allow_bridge) = (dig, bridge);
    let result = d.bot.goto_with(Goal::Block(goal), opts).await;
    d.ticks(20).await?;
    let at = d.feet().map(|v| v.floor() as i32);
    Ok((base, check(result.is_ok() && at[0] == goal[0], || format!("{result:?} at {at:?}, goal {goal:?}"))))
}

pub async fn run(name: &str, d: &mut Drill, x: i32) -> Outcome {
    let s = SURFACE;
    let fill = |a: [i32; 3], b: [i32; 3], block: &str| format!("fill {} {} {} {} {} {} {block}", x + a[0], s + a[1], a[2], x + b[0], s + b[1], b[2]);
    match name {
        "combat" => combat(d, x, false).await,
        "combat_strafe" => combat(d, x, true).await,
        "bridge" => {
            let gap = fill([4, -3, -4], [12, -1, 4], "air");
            go(d, x, [x + 16, s, 0], false, true, &[gap, "give @s cobblestone 32".into()]).await
        }
        "goto" => {
            let course = [
                fill([3, 0, -4], [3, 0, 4], "stone"),
                fill([6, -1, -4], [7, -1, 4], "water"),
                fill([10, 0, -4], [10, 1, 3], "stone"),
                fill([13, 0, -4], [13, 0, 4], "oak_stairs[facing=east]"),
                fill([14, 0, -4], [16, 0, 4], "stone"),
                fill([19, 0, -4], [19, 0, 4], "smooth_stone_slab"),
            ];
            go(d, x, [x + 24, s, 2], false, false, &course).await
        }
        "dig_through" => {
            let wall = fill([5, 0, -4], [6, 4, 4], "dirt");
            go(d, x, [x + 12, s, 0], true, false, &[wall, "give @s iron_shovel".into()]).await
        }
        _ => {
            let tower = fill([6, 0, 0], [8, 3, 0], "stone");
            go(d, x, [x + 7, s + 4, 0], false, true, &[tower, "give @s cobblestone 32".into()]).await
        }
    }
}
