use super::*;

pub(super) fn open_url(start: &Start, url: &str) -> SyncOpen {
    match (start.open)(url) {
        Ok(()) => SyncOpen::Opened,
        Err(_) => {
            log("sync: the browser did not open");
            SyncOpen::Refused
        }
    }
}

pub(super) fn portal_open(
    state: &State,
    start: &Start,
    feed: &dyn Feed,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    if start.platform == Platform::Android {
        return Ok(Reply::PortalOpen(SyncOpen::Hidden));
    }
    let token = match token_of(start, &current) {
        Ok(Some(token)) => token,
        Ok(None) => return Err(sign_in_first()),
        Err(_) => return Ok(Reply::PortalOpen(SyncOpen::KeysUnavailable)),
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let out = hosted::portal(&state.door, &gov, now_of(start), &token);
    feed.refresh();
    match out {
        Ok(PortalOut::NoCustomer) => Ok(Reply::PortalOpen(SyncOpen::NoCustomer)),
        Ok(PortalOut::Portal(view)) => {
            if !check(Link::Portal, &view.url, &start.pin_host) {
                return Ok(Reply::PortalOpen(SyncOpen::Refused));
            }
            Ok(Reply::PortalOpen(open_url(start, &view.url)))
        }
        Err(error) => Err(flow_error(error)),
    }
}

pub(super) fn checkout_open(
    state: &State,
    start: &Start,
    feed: &dyn Feed,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    if start.platform == Platform::Android {
        return Ok(Reply::CheckoutOpen(SyncOpen::Hidden));
    }
    if !start.checkout {
        return Ok(Reply::CheckoutOpen(SyncOpen::Refused));
    }
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let meta = match hosted::meta(&state.door, &gov, now_of(start)) {
        Ok(meta) => meta,
        Err(error) => {
            feed.refresh();
            return Err(flow_error(error));
        }
    };
    note_lobby_meta(state, start, &meta);
    feed.refresh();
    let page = match (&meta.checkout_url, meta.checkout) {
        (Some(page), true) => page,
        _ => return Ok(Reply::CheckoutOpen(SyncOpen::Hidden)),
    };
    if !check(Link::Checkout, page, &start.pin_host) {
        return Ok(Reply::CheckoutOpen(SyncOpen::Refused));
    }
    let day = checkout_day(code_until_of(start, &current), (start.wall)());
    let final_url = checkout_open_url(page, &current, &day);
    if !check_final(&final_url) {
        return Ok(Reply::CheckoutOpen(SyncOpen::Refused));
    }
    Ok(Reply::CheckoutOpen(open_url(start, &final_url)))
}

fn code_until_of(start: &Start, account: &str) -> Option<Millis> {
    start
        .govs
        .view(account)
        .and_then(|(_, view)| view.code_until)
}

pub(super) fn notice_open(
    state: &State,
    start: &Start,
    feed: &dyn Feed,
    id: &str,
) -> Result<Reply, IpcError> {
    let link = match feed.current_account() {
        Some(current) => store::read_notices(start.fs.as_ref(), &start.paths, &current)
            .ok()
            .flatten()
            .and_then(|stored| notice_link_of(&stored.file, id)),
        None => state
            .notices_out
            .as_ref()
            .and_then(|(_, stored)| notice_link_of(&stored.file, id)),
    };
    let Some(link) = link else {
        return Ok(Reply::NoticeOpen(SyncOpen::Unknown));
    };
    if !check(Link::Notice, &link, &start.pin_host) {
        return Ok(Reply::NoticeOpen(SyncOpen::Refused));
    }
    if start.platform == Platform::Android && is_billing_path(&link) {
        return Ok(Reply::NoticeOpen(SyncOpen::Refused));
    }
    Ok(Reply::NoticeOpen(open_url(start, &link)))
}

fn is_billing_path(url: &str) -> bool {
    let Some(after_scheme) = url.split_once("://").map(|(_, rest)| rest) else {
        return true;
    };
    let raw_before_qf = after_scheme.split(['?', '#']).next().unwrap_or("");
    let raw_path = raw_before_qf
        .find(['/', '\\'])
        .map(|i| &raw_before_qf[i..])
        .unwrap_or("");
    if raw_path.contains('%') || raw_path.contains('\\') || raw_path.contains(';') {
        return true;
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return true;
    };
    let path = parsed.path();
    if path.contains('%') || path.contains('\\') || path.contains(';') {
        return true;
    }
    let lower = path.to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').filter(|s| !s.is_empty()).collect();
    if segments.is_empty() {
        return true;
    }
    let rest = if matches!(segments[0], "en" | "id") {
        &segments[1..]
    } else {
        &segments[..]
    };
    let Some(&first) = rest.first() else {
        return true;
    };
    let first_stem = first.split('.').next().unwrap_or("");
    let allowed_section = matches!(
        first_stem,
        "terms" | "privacy" | "status" | "blog" | "changelog" | "docs" | "help" | "notices"
    );
    if !allowed_section {
        return true;
    }
    rest.iter().any(|segment| {
        let stem = segment.split('.').next().unwrap_or("");
        matches!(
            stem,
            "checkout"
                | "price"
                | "prices"
                | "pricing"
                | "plan"
                | "plans"
                | "billing"
                | "subscribe"
                | "subscription"
                | "subscriptions"
                | "upgrade"
                | "buy"
                | "pay"
                | "payment"
                | "payments"
                | "purchase"
                | "portal"
                | "redeem"
        )
    })
}

fn notice_link_of(file: &serde_json::Value, id: &str) -> Option<String> {
    file.get("notices")?
        .as_array()?
        .iter()
        .find(|row| row.get("id").and_then(serde_json::Value::as_str) == Some(id))
        .and_then(|row| row.get("link").and_then(serde_json::Value::as_str))
        .map(str::to_owned)
}

const HOUR_MS: u64 = 3_600_000;

const DAY_MS: u64 = 86_400_000;

pub(super) fn notices(
    state: &mut State,
    start: &Start,
    feed: &dyn Feed,
) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return notices_signed_out(state, start);
    };
    let gov = start.govs.get_or(&current, || (start.fresh_gov)());
    let now = now_of(start);
    let stored = store::read_notices(start.fs.as_ref(), &start.paths, &current)
        .ok()
        .flatten();
    if let Some(last) = state.notices_last
        && now.as_u64() < last.as_u64().saturating_add(HOUR_MS)
    {
        if let Some(stored) = &stored {
            return Ok(Reply::Notices(answer_notices(stored)));
        }
        if let Some(held) = state.notices_err.clone() {
            return Err(held);
        }
    }
    let meta = match hosted::meta(&state.door, &gov, now) {
        Ok(meta) => meta,
        Err(error) => {
            feed.refresh();
            if let Some(stored) = &stored {
                return Ok(Reply::Notices(answer_notices(stored)));
            }
            return Err(hold_notices_err(state, now, error));
        }
    };
    note_lobby_meta(state, start, &meta);
    feed.refresh();
    let behind = stored
        .as_ref()
        .is_none_or(|stored| stored.rev != meta.notices_rev);
    let stale = state
        .notices_last
        .is_none_or(|last| now.as_u64() >= last.as_u64().saturating_add(DAY_MS));
    if !behind && !stale {
        let stored = stored.expect("behind is false only with a file");
        return Ok(Reply::Notices(answer_notices(&stored)));
    }
    let etag = if behind {
        None
    } else {
        stored.as_ref().and_then(|stored| stored.etag.as_deref())
    };
    match Notices::new(&state.door, &gov).fetch(now, etag) {
        Ok(NoticesOut::NotModified) => {
            let Some(stored) = stored else {
                return Err(hold_notices_err(
                    state,
                    now,
                    FlowError::Failed { status: Some(304) },
                ));
            };
            state.notices_last = Some(now);
            state.notices_err = None;
            Ok(Reply::Notices(answer_notices(&stored)))
        }
        Ok(NoticesOut::File(file, etag)) => {
            let mut dismissed = stored.map(|stored| stored.dismissed).unwrap_or_default();
            dismissed.retain(|id| file.notices.iter().any(|row| &row.id == id));
            let value = file_value(&file);
            let next = store::NoticesState {
                etag,
                rev: file.rev.clone(),
                dismissed,
                file: value.clone(),
            };
            if store::write_notices(start.fs.as_ref(), &start.paths, &current, &next).is_err() {
                log("sync: the notices file was not saved");
                state.notices_last = Some(now);
                state.notices_err = Some(notices_unsaved());
            } else {
                state.notices_last = Some(now);
                state.notices_err = None;
            }
            Ok(Reply::Notices(SyncNotices {
                rev: file.rev,
                notices: sync_notices_of(&value, &next.dismissed),
            }))
        }
        Err(error) => {
            if matches!(error, FlowError::Failed { .. }) {
                state.notices_last = Some(now);
            }
            if let Some(stored) = &stored {
                return Ok(Reply::Notices(answer_notices(stored)));
            }
            Err(hold_notices_err(state, now, error))
        }
    }
}

fn hold_notices_err(state: &mut State, now: Millis, error: FlowError) -> IpcError {
    let held = flow_error(error);
    state.notices_last = Some(now);
    state.notices_err = Some(held.clone());
    held
}

fn notices_unsaved() -> IpcError {
    IpcError {
        kind: ErrorKind::Io,
        message: "Sync's notices can't be saved right now".into(),
    }
}

fn notices_signed_out(state: &mut State, start: &Start) -> Result<Reply, IpcError> {
    let now = now_of(start);
    if let Some((last, stored)) = state.notices_out.as_ref()
        && now.as_u64() < last.as_u64().saturating_add(HOUR_MS)
    {
        return Ok(Reply::Notices(answer_notices(stored)));
    }
    let held_etag = state
        .notices_out
        .as_ref()
        .and_then(|(_, stored)| stored.etag.clone());
    match Notices::new(&state.door, &state.lobby).fetch(now, held_etag.as_deref()) {
        Ok(NoticesOut::File(file, etag)) => {
            let value = file_value(&file);
            let next = store::NoticesState {
                etag,
                rev: file.rev.clone(),
                dismissed: Vec::new(),
                file: value,
            };
            let out = Reply::Notices(answer_notices(&next));
            state.notices_out = Some((now, next));
            Ok(out)
        }
        Ok(NoticesOut::NotModified) => {
            if held_etag.is_none() {
                return Err(flow_error(FlowError::Failed { status: Some(304) }));
            }
            match state.notices_out.as_mut() {
                Some((last, stored)) => {
                    *last = now;
                    Ok(Reply::Notices(answer_notices(stored)))
                }
                None => Err(flow_error(FlowError::Failed { status: Some(304) })),
            }
        }
        Err(error) => Err(flow_error(error)),
    }
}

fn answer_notices(stored: &store::NoticesState) -> SyncNotices {
    SyncNotices {
        rev: stored.rev.clone(),
        notices: sync_notices_of(&stored.file, &stored.dismissed),
    }
}

fn file_value(file: &NoticesFile) -> serde_json::Value {
    serde_json::json!({
        "notices": file.notices.iter().map(notice_row).collect::<Vec<_>>(),
    })
}

fn notice_row(row: &Notice) -> serde_json::Value {
    serde_json::json!({
        "id": row.id,
        "kind": match row.kind {
            NoticeKind::Limits => "limits",
            NoticeKind::Price => "price",
            NoticeKind::Terms => "terms",
            NoticeKind::Collection => "collection",
            NoticeKind::Feature => "feature",
            NoticeKind::Shutdown => "shutdown",
            NoticeKind::Other => "other",
        },
        "severity": match row.severity {
            Severity::Info => "info",
            Severity::Change => "change",
            Severity::Urgent => "urgent",
        },
        "published_on": row.published_on,
        "effective_on": row.effective_on,
        "title_en": row.title_en,
        "title_id": row.title_id,
        "body_en": row.body_en,
        "body_id": row.body_id,
        "link": row.link,
    })
}

fn sync_notices_of(file: &serde_json::Value, dismissed: &[String]) -> Vec<SyncNotice> {
    file.get("notices")
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| sync_notice_of(row, dismissed))
                .collect()
        })
        .unwrap_or_default()
}

fn sync_notice_of(row: &serde_json::Value, dismissed: &[String]) -> Option<SyncNotice> {
    let id = row.get("id")?.as_str()?;
    let kind = match row.get("kind")?.as_str()? {
        "limits" => SyncNoticeKind::Limits,
        "price" => SyncNoticeKind::Price,
        "terms" => SyncNoticeKind::Terms,
        "collection" => SyncNoticeKind::Collection,
        "feature" => SyncNoticeKind::Feature,
        "shutdown" => SyncNoticeKind::Shutdown,
        _ => SyncNoticeKind::Other,
    };
    let severity = match row.get("severity")?.as_str()? {
        "info" => SyncNoticeSeverity::Info,
        "urgent" => SyncNoticeSeverity::Urgent,
        _ => SyncNoticeSeverity::Change,
    };
    Some(SyncNotice {
        id: id.to_owned(),
        kind,
        severity,
        published_on: row.get("published_on")?.as_str()?.to_owned(),
        effective_on: row.get("effective_on")?.as_str()?.to_owned(),
        title_en: row.get("title_en")?.as_str()?.to_owned(),
        title_id: row.get("title_id")?.as_str()?.to_owned(),
        body_en: row.get("body_en")?.as_str()?.to_owned(),
        body_id: row.get("body_id")?.as_str()?.to_owned(),
        has_link: row
            .get("link")
            .and_then(serde_json::Value::as_str)
            .is_some(),
        dismissed: dismissed.iter().any(|known| known == id),
    })
}

pub(super) fn notice_dismiss(start: &Start, feed: &dyn Feed, id: &str) -> Result<Reply, IpcError> {
    let Some(current) = feed.current_account() else {
        return Err(sign_in_first());
    };
    let Some(mut stored) = store::read_notices(start.fs.as_ref(), &start.paths, &current)
        .ok()
        .flatten()
    else {
        return Ok(Reply::NoticeDismiss);
    };
    if !stored.dismissed.iter().any(|known| known == id) {
        stored.dismissed.push(id.to_owned());
        if store::write_notices(start.fs.as_ref(), &start.paths, &current, &stored).is_err() {
            return Err(IpcError {
                kind: ErrorKind::Io,
                message: "the dismissal was not saved".into(),
            });
        }
    }
    Ok(Reply::NoticeDismiss)
}

pub(super) fn report_context(start: &Start, feed: &dyn Feed) -> Result<Reply, IpcError> {
    let snap = feed.snapshot();
    Ok(Reply::ReportContext(SyncReportContext {
        version: start.version.clone(),
        platform: crate::snapshot::FromEngine::from_engine(start.platform),
        run: snap.run,
        stop: snap.stop,
        notice_code: snap.notice_code,
        stage: snap.book.as_ref().map(|book| book.stage),
        pause: snap.book.as_ref().and_then(|book| book.pause.clone()),
        keys: snap.book.as_ref().map(|book| book.keys),
        signed_in: feed.current_account().is_some(),
        books: feed.driven_books(),
        live_off: snap.live_off,
    }))
}

#[cfg(test)]
mod billing_path_tests {
    use super::is_billing_path;

    #[test]
    fn android_notice_filter_blocks_billing_and_allows_non_billing_paths() {
        for blocked in [
            "https://kalem.ink",
            "https://kalem.ink/",
            "https://kalem.ink/id/",
            "https://kalem.ink/prices",
            "https://kalem.ink/id/prices",
            "https://kalem.ink/sync/checkout",
            "https://kalem.ink/sync/checkout#account=abc",
            "https://kalem.ink/sync/checkout.html",
            "https://kalem.ink/id/pricing",
            "https://kalem.ink/en/pricing",
            "https://kalem.ink/Pricing/bundle",
            "https://kalem.ink/pricing.html",
            "https://kalem.ink/pricing;v=2",
            "https://kalem.ink/billing",
            "https://kalem.ink/sync/billing",
            "https://kalem.ink/plans",
            "https://kalem.ink/sync/plans",
            "https://kalem.ink/checkout",
            "https://kalem.ink/subscribe",
            "https://kalem.ink/upgrade",
            "https://kalem.ink/buy",
            "https://kalem.ink/pay",
            "https://kalem.ink/payment",
            "https://kalem.ink/portal",
            "https://kalem.ink/redeem",
            "https://kalem.ink//pricing",
            "https://kalem.ink//sync/checkout",
            "https://kalem.ink/%70ricing",
            "https://kalem.ink/sync/%63heckout",
            "https://kalem.ink/docs\\intro",
            "https://kalem.ink/docs/%2e/intro",
            "https://kalem.ink/pricing\\%2e%2e/terms",
            "https://kalem.ink/blog/pricing",
            "https://kalem.ink/unknown-section",
            "not a url",
        ] {
            assert!(is_billing_path(blocked), "should block {blocked}");
        }
        for allowed in [
            "https://kalem.ink/terms",
            "https://kalem.ink/id/privacy",
            "https://kalem.ink/blog/sync-launch",
            "https://kalem.ink/status",
            "https://kalem.ink/en/changelog",
            "https://kalem.ink/notices/2026-limits",
        ] {
            assert!(!is_billing_path(allowed), "should allow {allowed}");
        }
    }
}
