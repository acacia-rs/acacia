//! A path node's work, done by the caller while the pilot waits
//! ([`NavStatus::Working`](crate::pathfind::goto::NavStatus::Working)).

use super::Pilot;
use crate::ActionError;
use crate::pathfind::PathNode;
use crate::pathfind::follow::Follower;

impl Pilot {
    /// The node whose work is due, while [`Pilot::drive`] returns `Working`.
    pub fn pending_work(&self) -> Option<PathNode> {
        self.follower.as_ref().and_then(Follower::pending_work).copied()
    }

    pub fn work_done(&mut self) {
        self.follower.as_mut().into_iter().for_each(Follower::work_done);
    }

    /// The work took the bot off the path ([`Step::SailOn`](crate::pathfind::work::Step::SailOn)): plan again
    /// from there, uncounted.
    pub fn work_moved_off(&mut self) {
        self.drop_follower(false);
    }

    /// The work failed: re-plan (counted).
    pub fn work_failed(&mut self, why: String) -> Result<(), ActionError> {
        self.drop_follower(false);
        self.count_replan(why)
    }
}
