//! Executing a macro move live: the follower hands the move's controller the live body every tick and
//! checks it against the prediction made when the move started.

use acacia_physics::{BlockPos, Vec3};

use super::PathNode;
use super::control::{Controller, Phase};
use super::lookahead::Ahead;
use super::mac::Macro;
use super::node::Entry;
use super::retry::retry_yaws;
use super::rollout::{self, Body, Kept, Spend};
use super::shortcut::ShortcutCtl;
use super::solve::Solver;
use crate::cadence::splitmix;
use crate::movement::{Controls, Sim, SimWorld, StepIn};

/// Prediction horizon; controllers fail long before it.
pub(super) const MAX_TICKS: u32 = 120;

/// How a finished macro move went, for tests and logs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MacroReport {
    /// Ticks the first prediction took.
    pub predicted: usize,
    pub executed: usize,
    /// Largest live-vs-predicted difference seen within tolerance.
    pub max_error: f32,
    /// Times the live body left the tolerance and the move was predicted (or solved) again from it.
    pub repredicted: u32,
    /// The planned controller did not finish from the live start and was solved again.
    pub resolved: bool,
}

pub(super) enum MacroStep {
    /// The current node is no macro move (or has no live state to run one): steer classically.
    Idle,
    Going,
    /// The move is due but this tick's rollout budget is spent: start it on the next tick.
    Wait,
    /// The move finished this tick, on the path node of this index.
    Done(usize),
    Diverged,
}

/// The follower's macro side: the move running now, if any, and the next one checked from where it ends.
#[derive(Default)]
pub(super) struct MacroRunner {
    exec: Option<Exec>,
    /// Path index whose macro move has finished.
    done: Option<usize>,
    report: Option<MacroReport>,
    ahead: Option<Ahead>,
    /// Jitter streams of the moves run live.
    pub rng: u64,
}

impl MacroRunner {
    pub fn active(&self) -> bool {
        self.exec.is_some()
    }

    /// The macro move of path index `index` has run.
    pub fn finished(&self, index: usize) -> bool {
        self.done == Some(index)
    }

    pub fn take_report(&mut self) -> Option<MacroReport> {
        self.report.take()
    }

    /// Runs a shortcut the follower found, predicted as `predicted` (ending as `end`), ending on path index `last`.
    pub fn begin<S: Sim>(&mut self, ctl: ShortcutCtl, (predicted, end): (Vec<Body>, S), last: usize) {
        let report = MacroReport { predicted: predicted.len() - 1, executed: 0, max_error: 0.0, repredicted: 0, resolved: false };
        let tolerance = ctl.aim.profile.tolerance();
        self.exec = Some(Exec { ctl: Macro::Shortcut(ctl), predicted, end: Kept::new(end), t: 0, tolerance, want: None, last, report });
    }

    /// Runs the move under way, else starts the macro move of `path[index]` if due, setting `c` for the tick
    /// after `live`. Budget left over checks the next move from where this one ends ([`Ahead`]).
    pub fn tick<S: StepIn<W>, W: SimWorld + ?Sized>(&mut self, path: &[PathNode], index: usize, live: Option<&S>, w: &W, c: &mut Controls, spend: &mut Spend) -> MacroStep {
        let Some(live) = live else { return MacroStep::Idle };
        let exec = match &mut self.exec {
            Some(e) => e,
            None => {
                let Some(planned) = path[index].mac.filter(|_| self.done != Some(index)) else { return MacroStep::Idle };
                // Planned from standing on the node before: a classic jump onto it still in the air (an Ascend counts as
                // reached mid-air) lands first, steered classically.
                if !live.body().on_ground {
                    return MacroStep::Idle;
                }
                let checked = self.ahead.take().and_then(|a| a.found_for(index));
                let mac = checked.unwrap_or(planned).reseeded(splitmix(&mut self.rng));
                // Rollouts already spent this tick went on the shortcut search, which runs once per node.
                let starved = spend.ticks > 0;
                match Exec::start(mac, want(&path[index]), index, live, *c, w, spend) {
                    Some(e) => self.exec.insert(e),
                    None if starved && spend.short => return MacroStep::Wait,
                    None => return MacroStep::Diverged,
                }
            }
        };
        match exec.tick(live, w, c, spend) {
            Phase::Going => {
                let next = exec.last + 1;
                if let (Some(mac), Some(end)) = (path.get(next).and_then(|n| n.mac), exec.end.get::<S>()) {
                    let ahead = self.ahead.get_or_insert_with(|| Ahead::new(next, mac, end));
                    if !ahead.starts(next, end) {
                        *ahead = Ahead::new(next, mac, end);
                    }
                    ahead.step::<S, W>(want(&path[next]), w, *c, spend);
                }
                MacroStep::Going
            }
            Phase::Done => {
                let last = exec.last;
                (self.report, self.done) = (Some(exec.report), Some(last));
                self.exec = None;
                MacroStep::Done(last)
            }
            Phase::Failed => {
                self.exec = None;
                MacroStep::Diverged
            }
        }
    }
}

/// The horizontal velocity `n` is planned to be entered with; a node entered at rest (water) plans none.
fn want(n: &PathNode) -> Option<Vec3> {
    (n.entry != Entry::Rest).then(|| n.mom.velocity())
}

/// A predicted run of a macro move: the controller as it starts, its bodies and the state it ends in.
pub(super) type Predicted<S> = (Macro, Vec<Body>, S);

struct Exec {
    ctl: Macro,
    predicted: Vec<Body>,
    /// Where the prediction ends: the next move's start.
    end: Kept,
    /// Index into `predicted` of the body expected now.
    t: usize,
    tolerance: f32,
    /// The planned arrival velocity, if any.
    want: Option<Vec3>,
    /// The path index the move ends on.
    last: usize,
    report: MacroReport,
}

/// Arriving this much faster or slower (blocks/tick) than planned starts the next move off its plan.
pub(super) const ARRIVAL_SLOP: f32 = 0.03;

/// How far (blocks/tick) the end of `p` arrives from the horizontal velocity `want`.
pub(super) fn arrival_off(p: &[Body], want: Option<Vec3>) -> f32 {
    let end = p[p.len() - 1].vel;
    want.map_or(0.0, |v| (end[0] - v[0]).hypot(end[2] - v[2]))
}

impl Exec {
    /// Predicts `ctl` from the live state; solves it again if it does not finish from there, or arrives
    /// too far from the planned velocity `want`.
    fn start<S: StepIn<W>, W: SimWorld + ?Sized>(ctl: Macro, want: Option<Vec3>, last: usize, live: &S, c: Controls, w: &W, spend: &mut Spend) -> Option<Self> {
        let planned = predict(ctl, live, c, w, spend).filter(|p| arrival_off(&p.1, want) <= ARRIVAL_SLOP);
        let ((ctl, predicted, end), resolved) = match planned {
            Some(p) => (p, false),
            None => (resolve(&ctl, want, live, c, w, spend).or_else(|| predict(ctl, live, c, w, spend))?, true),
        };
        let report = MacroReport { predicted: predicted.len() - 1, executed: 0, max_error: 0.0, repredicted: 0, resolved };
        Some(Self { ctl, predicted, end: Kept::new(end), t: 0, tolerance: ctl.profile().tolerance(), want, last, report })
    }

    /// Steps the controller on the live body, predicting again from it when it left the tolerance.
    /// `Failed` when nothing from the live body finishes the move.
    fn tick<S: StepIn<W>, W: SimWorld + ?Sized>(&mut self, live: &S, w: &W, c: &mut Controls, spend: &mut Spend) -> Phase {
        let b = live.body();
        let err = self.predicted.get(self.t).map_or(f32::INFINITY, |p| p.error(&b));
        if err > self.tolerance {
            let expected = self.predicted.get(self.t).copied();
            let again = predict(self.ctl, live, *c, w, spend).or_else(|| resolve(&self.ctl, self.want, live, *c, w, spend));
            let Some((ctl, again, end)) = again else { return Phase::Failed };
            tracing::debug!(t = self.t, err, ?expected, live = ?b, "macro move off its prediction; predicted again");
            (self.ctl, self.predicted, self.end, self.t) = (ctl, again, Kept::new(end), 0);
            self.report.repredicted += 1;
        } else {
            self.report.max_error = self.report.max_error.max(err);
        }
        let phase = self.ctl.step(&b, &mut |pc: &Controls| rollout::peek(live, pc, w), c);
        if phase == Phase::Going {
            self.t += 1;
            self.report.executed += 1;
        }
        phase
    }
}

/// `ctl` run on from `from`, if it finishes (and the budget allows the run).
pub(super) fn predict<S: StepIn<W>, W: ?Sized>(ctl: Macro, from: &S, c: Controls, w: &W, spend: &mut Spend) -> Option<Predicted<S>> {
    if !spend.affords(u64::from(MAX_TICKS)) {
        return None;
    }
    let (start, mut ctl) = (ctl, ctl);
    let mut end = from.clone();
    let trace = rollout::run(&mut end, &mut ctl, c, MAX_TICKS, w);
    spend.ticks += u64::from(trace.ticks);
    trace.landed.then_some((start, trace.bodies, end))
}

/// Another way to finish `ctl`'s move from the live state, arriving near velocity `want`: a leap's other
/// timings, coasts or takeoff yaws ([`retry_yaws`]).
fn resolve<S: StepIn<W>, W: SimWorld + ?Sized>(ctl: &Macro, want: Option<Vec3>, live: &S, held: Controls, w: &W, spend: &mut Spend) -> Option<Predicted<S>> {
    let Macro::Leap(l) = ctl else { return None };
    let avoid = |p: BlockPos| w.hazard(p);
    let mut s = Solver::new(w, &avoid, &|_| false, l.aim.profile, false, held);
    s.budget = spend.left();
    let found = retry_yaws(l).iter().find_map(|yaws| s.retry(l, live, yaws, want));
    spend.charge(&s);
    found.map(|a| (Macro::Leap(a.ctl), a.bodies, a.end))
}
