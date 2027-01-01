//! `fuzz`: random terrain in a walled pad and random held keys, as the Bedrock `fuzz` example does. A setback is a
//! movement disagreement. `FUZZ_SEED`, `FUZZ_ROUNDS` (4), `FUZZ_TICKS` (400) and `FUZZ_OFF=web,lava,...` or `FUZZ_ONLY=...`,
//! which drop features without changing the rest of a seed's round. Prints `FUZZ seed <s> round <r> setbacks <n>`.

use acacia_bot::movement::Controls;

use crate::drills::{check, Outcome};
use crate::Drill;

pub const NAMES: &[&str] = &["fuzz"];

/// The pad's surface, over the flat world, and its walk area (offsets from the pad's corner).
const SURFACE: i32 = -40;
const SIZE: i32 = 22;
const MARGIN: i32 = 2;
/// Water and lava finish spreading before a round.
const SETTLE: u32 = 100;
const PAD_X: i32 = 3000;

const FLOORS: &[&str] = &["ice", "packed_ice", "blue_ice", "slime_block", "honey_block", "soul_sand", "magma_block"];
const OBSTACLES: &[&str] = &["stone", "glass", "smooth_stone_slab", "oak_stairs", "oak_fence", "cobblestone_wall", "white_carpet", "chest", "anvil"];
const CLIMBABLES: &[&str] = &["ladder[facing=south]", "vine[north=true]", "scaffolding[distance=0]", "twisting_vines_plant"];
const INSIDE: &[&str] = &["powder_snow", "sweet_berry_bush[age=3]"];
const SHAPES: &[&str] = &[
    "oak_fence_gate", "oak_trapdoor", "iron_bars", "glass_pane", "snow[layers=2]", "snow[layers=5]", "lantern", "cake", "daylight_detector",
    "white_bed", "end_rod", "pointed_dripstone", "azalea", "big_dripleaf", "farmland", "dirt_path", "campfire[lit=false]", "hopper", "cauldron",
];
const COLUMN_BASES: &[&str] = &["soul_sand", "magma_block"];

type Cell = [i32; 3];

fn env(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn on(feature: &str) -> bool {
    let listed = |var: &str| std::env::var(var).ok().map(|list| list.split(',').any(|f| f == feature));
    listed("FUZZ_ONLY").unwrap_or(true) && !listed("FUZZ_OFF").unwrap_or(false)
}

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        lo + ((self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) % (hi - lo) as u64) as i32
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.range(0, from.len() as i32) as usize]
    }

    fn chance(&mut self, percent: i32) -> bool {
        self.range(0, 100) < percent
    }
}

fn fill(a: Cell, b: Cell, block: &str) -> String {
    let at = |c: Cell| format!("{} {} {}", PAD_X + c[0], SURFACE + c[1], c[2]);
    format!("fill {} {} {block}", at(a), at(b))
}

fn terrain(rng: &mut Rng) -> Vec<String> {
    let edge = SIZE + MARGIN;
    let mut out = vec![
        fill([-MARGIN, 0, -MARGIN], [edge, 12, edge], "air"),
        fill([-MARGIN, -6, -MARGIN], [edge, -1, edge], "stone"),
        fill([-MARGIN - 1, -1, -MARGIN - 1], [-MARGIN - 1, 12, edge + 1], "barrier"),
        fill([edge + 1, -1, -MARGIN - 1], [edge + 1, 12, edge + 1], "barrier"),
        fill([-MARGIN, -1, -MARGIN - 1], [edge, 12, -MARGIN - 1], "barrier"),
        fill([-MARGIN, -1, edge + 1], [edge, 12, edge + 1], "barrier"),
    ];
    for _ in 0..rng.range(12, 22) {
        let (x, z, w, d) = (rng.range(0, SIZE), rng.range(1, SIZE), rng.range(0, 4), rng.range(0, 4));
        let (kind, top, depth) = (rng.range(0, 14), rng.range(0, 2), rng.range(1, 5));
        let (floor, obstacle, climbable) = (rng.pick(FLOORS), rng.pick(OBSTACLES), rng.pick(CLIMBABLES));
        let (inside, shape, base) = (rng.pick(INSIDE), rng.pick(SHAPES), rng.pick(COLUMN_BASES));
        let (a, b) = ([x, 0, z], [(x + w).min(SIZE), 0, (z + d).min(SIZE)]);
        let pool = ([x, -depth, z], [(b[0] + 3).min(SIZE), -1, (b[2] + 3).min(SIZE)]);
        match kind {
            0 | 1 if on("floors") => out.push(fill([a[0], -1, a[2]], [b[0], -1, b[2]], floor)),
            2 if on("obstacles") => out.push(fill(a, [b[0], top, b[2]], obstacle)),
            3 if on("web") => out.push(fill(a, a, "cobweb")),
            4 if on("pools") => out.push(fill(pool.0, pool.1, "water")),
            5 if on("flow") => out.push(fill(a, a, "water")),
            6 if on("climb") => out.extend([fill([x, 0, z - 1], [x, 2 + top, z - 1], "stone"), fill([x, 0, z], [x, 2 + top, z], climbable)]),
            7 if on("honeywall") => out.push(fill(a, [b[0], 1 + top, a[2]], "honey_block")),
            8 if on("inside") => out.push(fill(a, b, inside)),
            9 if on("lava") => out.push(fill(pool.0, pool.1, "lava")),
            10 if on("bubbles") => {
                out.push(fill([x, -depth - 1, z], [pool.1[0], -depth - 1, pool.1[2]], base));
                out.push(fill(pool.0, pool.1, "water"));
            }
            11 if on("ceiling") => out.extend([fill(a, b, "smooth_stone_slab"), fill([a[0], 2, a[2]], [b[0], 2, b[2]], "stone")]),
            12 | 13 if on("shapes") => out.push(fill(a, [b[0], 0, b[2]], shape)),
            _ => {}
        }
    }
    let m = SIZE / 2;
    out.extend([fill([m, 0, m], [m, 2, m], "air"), fill([m, -1, m], [m, -1, m], "stone")]);
    out
}

/// The named blocks in the cells around the feet, `dy` layer by layer.
fn around(d: &Drill) -> String {
    let feet = d.feet().map(|v| v.floor() as i32);
    let mut out = Vec::new();
    for dy in -1..=2 {
        for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))) {
            let name = d.bot.block_name([feet[0] + dx, feet[1] + dy, feet[2] + dz].into()).unwrap_or("?");
            let name = name.trim_start_matches("minecraft:");
            if !matches!(name, "air" | "stone" | "barrier") {
                out.push(format!("{dx},{dy},{dz} {name}"));
            }
        }
    }
    out.join("; ")
}

async fn drive(d: &mut Drill, rng: &mut Rng, ticks: u32) -> Result<(), String> {
    let (mut left, mut turn, mut c) = (0, 0.0, Controls::default());
    let mut setbacks = d.setbacks();
    for tick in 0..ticks {
        if left == 0 {
            left = rng.range(2, 21);
            turn = rng.range(-6, 7) as f32;
            c.forward = [1.0, 1.0, 1.0, 0.0, -1.0][rng.range(0, 5) as usize];
            c.strafe = [0.0, 0.0, 1.0, -1.0][rng.range(0, 4) as usize];
            (c.sprint, c.jump, c.sneak) = (rng.chance(40), rng.chance(25), rng.chance(10));
            c.pitch = rng.range(-40, 41) as f32;
            (c.sprint, c.jump, c.sneak) = (c.sprint && on("sprint"), c.jump && on("jump"), c.sneak && on("sneak"));
        }
        left -= 1;
        c.yaw += turn;
        let [x, _, z] = d.feet();
        let (x, z, size) = (x - f64::from(PAD_X), z, f64::from(SIZE));
        if !(0.0..size).contains(&x) || !(0.0..size).contains(&z) {
            c.yaw = (-(size / 2.0 - x)).atan2(size / 2.0 - z).to_degrees() as f32;
            (c.forward, c.strafe) = (1.0, 0.0);
        }
        if let Some(controls) = d.bot.controls() {
            *controls = c;
        }
        d.ticks(1).await?;
        if d.setbacks() != setbacks {
            setbacks = d.setbacks();
            println!("  around: {}", around(d));
            println!("  setback at tick {tick}, feet {:.3?} (pad {:.2},{:.2},{:.2})", d.feet(), x, d.feet()[1] - f64::from(SURFACE), z);
        }
    }
    if let Some(controls) = d.bot.controls() {
        controls.stop();
    }
    d.ticks(15).await
}

pub async fn run(d: &mut Drill) -> Outcome {
    let seed = env("FUZZ_SEED", 1);
    let (rounds, ticks) = (env("FUZZ_ROUNDS", 4), env("FUZZ_TICKS", 400) as u32);
    let (m, surface) = (PAD_X + SIZE / 2, SURFACE);
    let tp = format!("tp @s {m}.5 {surface} {}.5 0 0", SIZE / 2);
    let park = format!("tp @s {m}.5 {} {}.5 0 0", surface + 13, SIZE / 2);
    let perch = format!("setblock {m} {} {} glass", surface + 12, SIZE / 2);
    let base = [
        "gamemode survival @s", "effect clear @s", "clear @s", "difficulty peaceful", "gamerule random_tick_speed 0",
        "effect give @s fire_resistance infinite 0 true", "effect give @s resistance infinite 4 true",
    ];
    d.setup(&[&base[..], &["forceload add 2990 -16 3040 40"]].concat()).await?;
    let mut total = 0;
    for round in 0..rounds {
        let mut rng = Rng((seed + round).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let build = terrain(&mut rng);
        // Off the pad while it is rebuilt: the perch is above the cleared cells' last layer.
        d.setup(&[&perch, &park]).await?;
        for command in &build {
            d.bot.command(command);
            d.ticks(1).await?;
        }
        d.setup(&[&perch]).await?;
        d.ticks(SETTLE).await?;
        d.setup(&[&tp]).await?;
        let before = d.setbacks();
        println!("FUZZ seed {} start", seed + round);
        drive(d, &mut rng, ticks).await?;
        let found = d.setbacks() - before;
        total += found;
        println!("FUZZ seed {} round {round} setbacks {found}", seed + round);
    }
    // The setups' own teleports are not setbacks of the course.
    Ok((d.setbacks() - total, check(true, String::new)))
}
