use kalem_sync_engine::gov::AccountOutcome;
use kalem_sync_engine::hosted::{BudgetScope, HostedError, Response, is_success, map_error};
use kalem_sync_engine::model::{Millis, WallMillis};
use kalem_sync_engine::remote::BudgetWait;

#[must_use]
pub fn account_outcome(res: &Response) -> AccountOutcome {
    if is_success(res.status()) {
        return AccountOutcome::Success;
    }
    match map_error(res) {
        HostedError::Stop(kind) => AccountOutcome::Stop(kind),
        HostedError::Edge { .. } => AccountOutcome::Edge,
        HostedError::NoJsonBody { .. } | HostedError::Unusable(_) => {
            AccountOutcome::UnusableResponse
        }
        HostedError::Busy { retry_after } => AccountOutcome::JsonError { retry_after },
        HostedError::Refused(_) => AccountOutcome::JsonError { retry_after: None },
        HostedError::Budget {
            scope: BudgetScope::Download,
            until,
            retry_after,
            ..
        } => AccountOutcome::DownloadBudget {
            wait: budget_wait(until, res, None, retry_after),
            retry_after,
        },
        HostedError::Quota(kind) => AccountOutcome::Quota(kind),
        HostedError::Budget { retry_after, .. } => AccountOutcome::JsonError { retry_after },
        HostedError::Flow { .. }
        | HostedError::NotFound
        | HostedError::CursorExpired
        | HostedError::NoResend { .. }
        | HostedError::HashMismatch
        | HostedError::UploadExpired
        | HostedError::StaleEpoch
        | HostedError::StaleTip
        | HostedError::StaleParent
        | HostedError::ThinningBusy { .. }
        | HostedError::HistoryReserve { .. }
        | HostedError::Precondition { .. } => AccountOutcome::Neutral,
    }
}

#[must_use]
pub fn parse_date(res: &Response) -> Option<WallMillis> {
    parse_date_header(res.header("Date")?)
}

pub(super) fn parse_date_header(text: &str) -> Option<WallMillis> {
    let naive = chrono::NaiveDateTime::parse_from_str(text, "%a, %d %b %Y %H:%M:%S GMT").ok()?;
    u64::try_from(naive.and_utc().timestamp_millis())
        .ok()
        .map(WallMillis::from_unix_ms)
}

pub(in crate::sync) fn budget_wait(
    until: Option<Millis>,
    res: &Response,
    wall: Option<WallMillis>,
    retry_after: Option<u64>,
) -> BudgetWait {
    let wait = || BudgetWait::from_ms(retry_after.unwrap_or(0).saturating_mul(1000));
    match (until, parse_date(res)) {
        (Some(until), Some(server_now)) if until.as_u64() > server_now.unix_ms() => {
            BudgetWait::from_ms(until.as_u64() - server_now.unix_ms())
        }
        (Some(until), None) if retry_after.is_none() => wall.map_or(BudgetWait::Unusable, |wall| {
            BudgetWait::from_ms(until.as_u64().saturating_sub(wall.unix_ms()))
        }),
        _ => wait(),
    }
}
