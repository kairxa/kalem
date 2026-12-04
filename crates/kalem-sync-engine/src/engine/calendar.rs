use crate::gov::Governor;
use crate::model::{Millis, WallMillis, WallSample};

#[derive(Default)]
pub(super) struct Calendar {
    wall: Option<WallSample>,
    pub(super) last_settled: Option<WallMillis>,
}

impl Calendar {
    pub(super) fn take(&mut self, gov: &Governor) {
        if let Some(sample) = gov.wall_sample()
            && self.wall.is_none_or(|held| sample.elapsed >= held.elapsed)
        {
            self.wall = Some(sample);
        }
    }

    pub(super) fn wall_at(&self, now: Millis) -> WallMillis {
        WallSample::wall_at(self.wall, now)
    }
}
