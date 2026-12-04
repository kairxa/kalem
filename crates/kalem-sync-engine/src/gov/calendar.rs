use super::*;

pub(super) fn download_day(server: WallMillis) -> u64 {
    server.utc_day()
}

impl Governor {
    pub fn sync_wall(&mut self, now: Millis, wall: WallMillis) {
        if self.wall.is_none_or(|held| now >= held.elapsed) {
            let sample = WallSample { elapsed: now, wall };
            self.wall = Some(sample);
            self.receipts.wall(sample);
        }
    }

    #[must_use]
    pub fn wall_at(&self, now: Millis) -> WallMillis {
        WallSample::wall_at(self.wall, now)
    }

    pub(super) fn calibrate_server_stamped(&mut self, stamp: AccountStamp, server_now: WallMillis) {
        if self.account_order.server.is_none_or(|held| stamp >= held) {
            self.account_order.server = Some(stamp);
            let sample = WallSample {
                elapsed: stamp.at,
                wall: server_now,
            };
            self.server = Some(sample);
            self.receipts.server(sample);
        }
    }

    #[must_use]
    pub(super) fn server_at(&self, now: Millis) -> WallMillis {
        WallSample::wall_at(self.server.or(self.wall), now)
    }

    #[must_use]
    pub fn wall_sample(&self) -> Option<WallSample> {
        self.wall
    }

    #[must_use]
    pub fn request_day(&self, now: Millis) -> u64 {
        self.wall_at(now)
            .utc_day()
            .max(self.day.unwrap_or(0))
            .max(self.reserved.map_or(0, |(day, _)| day))
    }

    #[must_use]
    pub fn request_midnight_wall(&self, now: Millis) -> WallMillis {
        WallMillis::from_utc_day(self.request_day(now).saturating_add(1))
    }

    #[must_use]
    pub fn request_midnight_due(&self, now: Millis) -> Millis {
        WallSample::elapsed_until(self.wall, now, self.request_midnight_wall(now), 2 * DAY_MS)
    }
}
