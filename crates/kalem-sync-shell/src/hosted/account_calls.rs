use super::*;

pub enum PatchOut {
    Patched,
    Gone,
}

pub enum RedeemOut {
    Redeemed(Box<AccountView>),
    CodeUnknown,
    CodeUsed,
    NotApplicable,
}

pub enum PortalOut {
    Portal(PortalView),
    NoCustomer,
}

pub enum AccountDeleteOut {
    Deleted,
    BadCredentials,
}

pub fn account(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<AccountView, FlowError> {
    account_stamped(http, gov, now, token).map(|(view, _)| view)
}

pub fn account_stamped(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<(AccountView, AccountStamp), FlowError> {
    let (res, receipt) = http
        .call_at(
            gov,
            now,
            AccountCall::Token,
            &account_request(),
            Some(token),
        )
        .map_err(|error| log_failure("account", error.into()))?;
    if res.status() == 200 {
        let viewed = parse_account(&res)
            .map_err(|_| log_failure("account", FlowError::Failed { status: Some(200) }))?;
        note_fresh_account(gov, &receipt, &res, &viewed);
        return Ok((viewed, receipt.stamp));
    }
    Err(log_failure(
        "account",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn account_delete(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    auth_key: &AuthKey,
) -> Result<AccountDeleteOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &account_delete_request(auth_key),
            Some(token),
        )
        .map_err(|error| log_failure("account-delete", error.into()))?;
    if res.status() == 202 {
        parse_empty(&res)
            .map_err(|_| log_failure("account-delete", FlowError::Failed { status: Some(202) }))?;
        return Ok(AccountDeleteOut::Deleted);
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "bad_credentials" => Ok(AccountDeleteOut::BadCredentials),
        other => Err(log_failure(
            "account-delete",
            flow_error_of(other, res.status()),
        )),
    }
}

pub fn devices(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<Vec<Device>, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &devices_request(),
            Some(token),
        )
        .map_err(|error| log_failure("devices", error.into()))?;
    if res.status() == 200 {
        return parse_devices(&res)
            .map_err(|_| log_failure("devices", FlowError::Failed { status: Some(200) }));
    }
    Err(log_failure(
        "devices",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn device_patch(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    id: &str,
    label: &[u8],
) -> Result<PatchOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &device_patch_request(id, label),
            Some(token),
        )
        .map_err(|error| log_failure("device-patch", error.into()))?;
    if res.status() == 404 {
        return Ok(PatchOut::Gone);
    }
    if res.status() == 204 {
        parse_empty(&res)
            .map_err(|_| log_failure("device-patch", FlowError::Failed { status: Some(204) }))?;
        return Ok(PatchOut::Patched);
    }
    Err(log_failure(
        "device-patch",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn device_delete(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    id: &str,
) -> Result<(), FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &device_delete_request(id),
            Some(token),
        )
        .map_err(|error| log_failure("device-delete", error.into()))?;
    if res.status() == 404 {
        return Ok(());
    }
    if res.status() == 204 {
        return parse_empty(&res)
            .map_err(|_| log_failure("device-delete", FlowError::Failed { status: Some(204) }));
    }
    Err(log_failure(
        "device-delete",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn redeem(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    code: &str,
) -> Result<RedeemOut, FlowError> {
    let (res, receipt) = http
        .call_at(
            gov,
            now,
            AccountCall::Token,
            &redeem_request(code),
            Some(token),
        )
        .map_err(|error| log_failure("redeem", error.into()))?;
    if res.status() == 200 {
        let viewed = parse_redeem(&res)
            .map_err(|_| log_failure("redeem", FlowError::Failed { status: Some(200) }))?;
        if let Some(mut gov) = gov.lock_current() {
            gov.note_account_grant(&receipt, &viewed, parse_date(&res));
        }
        return Ok(RedeemOut::Redeemed(Box::new(viewed)));
    }
    let out = match map_error(&res) {
        HostedError::Flow {
            status: 404, code, ..
        } if code == "code_unknown" => RedeemOut::CodeUnknown,
        HostedError::Flow {
            status: 409, code, ..
        } if code == "code_used" => RedeemOut::CodeUsed,
        HostedError::Flow {
            status: 409, code, ..
        } if code == "not_applicable" => RedeemOut::NotApplicable,
        other => return Err(log_failure("redeem", flow_error_of(other, res.status()))),
    };
    Ok(out)
}

pub fn billing(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<BillingView, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &billing_request(),
            Some(token),
        )
        .map_err(|error| log_failure("billing", error.into()))?;
    if res.status() == 200 {
        return parse_billing(&res)
            .map_err(|_| log_failure("billing", FlowError::Failed { status: Some(200) }));
    }
    Err(log_failure(
        "billing",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn portal(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<PortalOut, FlowError> {
    let res = http
        .call(gov, now, AccountCall::Token, &portal_request(), Some(token))
        .map_err(|error| log_failure("portal", error.into()))?;
    if res.status() == 200 {
        let viewed = parse_portal(&res)
            .map_err(|_| log_failure("portal", FlowError::Failed { status: Some(200) }))?;
        return Ok(PortalOut::Portal(viewed));
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 404, code, ..
        } if code == "no_customer" => Ok(PortalOut::NoCustomer),
        other => Err(log_failure("portal", flow_error_of(other, res.status()))),
    }
}

pub fn meta(http: &Http, gov: &SharedGovernor, now: Millis) -> Result<MetaView, FlowError> {
    let res = http
        .call(gov, now, AccountCall::Meta, &meta_request(), None)
        .map_err(|error| log_failure("meta", error.into()))?;
    if res.status() == 200 {
        let viewed = parse_meta(&res)
            .map_err(|_| log_failure("meta", FlowError::Failed { status: Some(200) }))?;
        if meta_clears_426(&viewed, env!("CARGO_PKG_VERSION"))
            && let Some(mut gov) = gov.lock_current()
        {
            gov.clear_stop(StopKind::ClientTooOld);
        }
        return Ok(viewed);
    }
    Err(log_failure(
        "meta",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn ticket(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<Ticket, FlowError> {
    let res = http
        .call(gov, now, AccountCall::Token, &ticket_request(), Some(token))
        .map_err(|error| log_failure("ticket", error.into()))?;
    if res.status() == 200 {
        return parse_ticket(&res)
            .map_err(|_| log_failure("ticket", FlowError::Failed { status: Some(200) }));
    }
    Err(log_failure(
        "ticket",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn publish_assertion(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<PublishAssertion, FlowError> {
    let mut res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &publish_assertion_request(),
            Some(token),
        )
        .map_err(|error| log_failure("publish-assertion", error.into()))?;
    let status = res.status();
    if status == 200 {
        let parsed = parse_publish_assertion(&res);
        res.zeroize_body();
        return parsed.map_err(|_| {
            log_failure("publish-assertion", FlowError::Failed { status: Some(200) })
        });
    }
    let mapped = map_error(&res);
    res.zeroize_body();
    Err(log_failure(
        "publish-assertion",
        flow_error_of(mapped, status),
    ))
}
