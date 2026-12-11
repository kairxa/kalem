use super::*;

impl Worker {
    pub(in crate::worker) fn now(&self) -> Millis {
        (self.clock)()
    }

    pub(in crate::worker) fn wall_now(&self) -> WallMillis {
        (self.wall)()
    }

    pub(in crate::worker) fn reading(&self) -> snapshot::Reading {
        snapshot::Reading {
            now: self.now(),
            wall: self.wall_now(),
        }
    }

    pub(in crate::worker) fn sync_gov_wall(&self, now: Millis) {
        if let Some(ctx) = &self.ctx
            && let Some(mut gov) = ctx.gov.lock_current()
        {
            gov.sync_wall(now, self.wall_now());
        }
    }
}
