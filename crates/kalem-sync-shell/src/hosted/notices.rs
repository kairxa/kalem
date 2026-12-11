use super::*;

pub enum NoticesOut {
    File(NoticesFile, Option<String>),
    NotModified,
}

pub struct Notices<'a> {
    http: &'a Http,
    gov: &'a SharedGovernor,
    last: std::sync::Mutex<Option<Millis>>,
}

impl<'a> Notices<'a> {
    #[must_use]
    pub fn new(http: &'a Http, gov: &'a SharedGovernor) -> Self {
        Self {
            http,
            gov,
            last: std::sync::Mutex::new(None),
        }
    }

    pub fn fetch(&self, now: Millis, etag: Option<&str>) -> Result<NoticesOut, FlowError> {
        const HOUR_MS: u64 = 3600 * 1000;
        if self.gov.lock().stopped() == Some(StopKind::ClientTooOld) {
            return Err(log_failure(
                "notices",
                FlowError::Refused {
                    retry_at: None,
                    pace_only: false,
                },
            ));
        }
        {
            let last = self.last.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(at) = *last
                && now.as_u64() < at.as_u64().saturating_add(HOUR_MS)
            {
                return Err(log_failure(
                    "notices",
                    FlowError::Refused {
                        retry_at: Some(Millis::from_u64(at.as_u64().saturating_add(HOUR_MS))),
                        pace_only: false,
                    },
                ));
            }
        }
        let res = self
            .http
            .send_notices(&notices_request(etag))
            .map_err(|error| log_failure("notices", FlowError::from(error)))?;
        *self.last.lock().unwrap_or_else(|p| p.into_inner()) = Some(now);
        if res.status() == 304 {
            return Ok(NoticesOut::NotModified);
        }
        if res.status() == 200 {
            let file = parse_notices(&res)
                .map_err(|_| log_failure("notices", FlowError::Failed { status: Some(200) }))?;
            let etag = res.header("ETag").map(str::to_owned);
            return Ok(NoticesOut::File(file, etag));
        }
        Err(log_failure(
            "notices",
            FlowError::Failed {
                status: Some(res.status()),
            },
        ))
    }
}
