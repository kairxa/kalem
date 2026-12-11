use super::*;

pub struct AuthReceipt {
    pub receipt: kalem_sync_engine::gov::AccountReceipt,
    pub server_now: Option<WallMillis>,
}

impl AuthReceipt {
    fn from_reply(receipt: kalem_sync_engine::gov::AccountReceipt, res: &Response) -> Self {
        Self {
            receipt,
            server_now: parse_date(res),
        }
    }
}

pub enum SignupOut {
    SignedUp(Box<SignedUp>, Box<AuthReceipt>),
    LoginTaken,
    LoginInvalid,
    Closing,
    NoChallenge,
    KdfTooWeak,
}

pub enum SigninOut {
    SignedIn(Box<SignedIn>, Box<AuthReceipt>),
    BadCredentials,
    DeviceLimit(Vec<Device>),
}

pub enum RecoverBeginOut {
    Begun(RecoverBegun),
    BadCredentials,
}

pub enum RecoverFinishOut {
    Finished(Box<RecoverFinished>, Box<AuthReceipt>),
    Ticket,
}

pub enum PasswordOut {
    Changed,
    BadCredentials,
}

pub enum RecoveryOut {
    Rotated,
    BadCredentials,
}

pub enum ParamsOut {
    Params(ServerParams),
    KdfRefused(KdfError),
    LoginInvalid,
}

pub enum ChallengePoll {
    Passed,
    Pending,
    Gone,
}

pub fn challenge(http: &Http, gov: &SharedGovernor, now: Millis) -> Result<Challenge, FlowError> {
    let res = http
        .call(gov, now, AccountCall::Open, &challenge_request(), None)
        .map_err(|error| log_failure("challenge", error.into()))?;
    if res.status() == 201 {
        return parse_challenge(&res)
            .map_err(|_| log_failure("challenge", FlowError::Failed { status: Some(201) }));
    }
    Err(log_failure(
        "challenge",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn challenge_poll(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    id: &str,
) -> Result<ChallengePoll, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Open,
            &challenge_poll_request(id),
            None,
        )
        .map_err(|error| log_failure("challenge-poll", error.into()))?;
    if res.status() == 404 {
        return Ok(ChallengePoll::Gone);
    }
    if res.status() == 200 {
        let passed = parse_challenge_state(&res)
            .map_err(|_| log_failure("challenge-poll", FlowError::Failed { status: Some(200) }))?;
        return Ok(if passed {
            ChallengePoll::Passed
        } else {
            ChallengePoll::Pending
        });
    }
    Err(log_failure(
        "challenge-poll",
        flow_error_of(map_error(&res), res.status()),
    ))
}

pub fn params(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    login: &str,
    pinned: Option<&KdfParams>,
) -> Result<ParamsOut, FlowError> {
    let res = http
        .call(gov, now, AccountCall::Open, &params_request(login), None)
        .map_err(|error| log_failure("params", error.into()))?;
    if res.status() == 200 {
        return match checked_params(&res, pinned) {
            Ok(params) => Ok(ParamsOut::Params(params)),
            Err(ParamsError::Kdf(cause)) => Ok(ParamsOut::KdfRefused(cause)),
            Err(ParamsError::Malformed) => Err(log_failure(
                "params",
                FlowError::Failed { status: Some(200) },
            )),
        };
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 400, code, ..
        } if code == "login_invalid" => Ok(ParamsOut::LoginInvalid),
        other => Err(log_failure("params", flow_error_of(other, res.status()))),
    }
}

pub fn signup(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    args: &Signup,
) -> Result<SignupOut, FlowError> {
    let (res, receipt) = http
        .call_at(gov, now, AccountCall::Open, &signup_request(args), None)
        .map_err(|error| log_failure("sign-up", error.into()))?;
    if res.status() == 201 {
        let signed = parse_signup(&res)
            .map_err(|_| log_failure("sign-up", FlowError::Failed { status: Some(201) }))?;
        let receipt = AuthReceipt::from_reply(receipt, &res);
        return Ok(SignupOut::SignedUp(Box::new(signed), Box::new(receipt)));
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 409, code, ..
        } if code == "login_taken" => Ok(SignupOut::LoginTaken),
        HostedError::Flow {
            status: 400, code, ..
        } if code == "login_invalid" => Ok(SignupOut::LoginInvalid),
        HostedError::Flow {
            status: 400, code, ..
        } if code == "kdf_too_weak" => Ok(SignupOut::KdfTooWeak),
        HostedError::Flow {
            status: 403, code, ..
        } if code == "closing" => Ok(SignupOut::Closing),
        HostedError::Flow {
            status: 403, code, ..
        } if code == "challenge" => Ok(SignupOut::NoChallenge),
        other => Err(log_failure("sign-up", flow_error_of(other, res.status()))),
    }
}

pub fn signin(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    login: &str,
    auth_key: &AuthKey,
    platform: Platform,
    replace_device: Option<&str>,
) -> Result<SigninOut, FlowError> {
    let (res, receipt) = http
        .call_at(
            gov,
            now,
            AccountCall::Open,
            &signin_request(login, auth_key, platform, replace_device),
            None,
        )
        .map_err(|error| log_failure("sign-in", error.into()))?;
    if res.status() == 200 {
        let signed = parse_signin(&res)
            .map_err(|_| log_failure("sign-in", FlowError::Failed { status: Some(200) }))?;
        let receipt = AuthReceipt::from_reply(receipt, &res);
        return Ok(SigninOut::SignedIn(Box::new(signed), Box::new(receipt)));
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "bad_credentials" => Ok(SigninOut::BadCredentials),
        HostedError::Flow {
            status: 409, code, ..
        } if code == "device_limit" => {
            let devices = parse_flow_devices(res.body())
                .ok_or_else(|| log_failure("sign-in", FlowError::Failed { status: Some(409) }))?;
            Ok(SigninOut::DeviceLimit(devices))
        }
        other => Err(log_failure("sign-in", flow_error_of(other, res.status()))),
    }
}

pub fn recover_begin(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    login: &str,
    recovery_auth: &RecoveryAuth,
) -> Result<RecoverBeginOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Open,
            &recover_begin_request(login, recovery_auth),
            None,
        )
        .map_err(|error| log_failure("recover-begin", error.into()))?;
    if res.status() == 200 {
        let begun = parse_recover_begin(&res)
            .map_err(|_| log_failure("recover-begin", FlowError::Failed { status: Some(200) }))?;
        return Ok(RecoverBeginOut::Begun(begun));
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "bad_credentials" => Ok(RecoverBeginOut::BadCredentials),
        other => Err(log_failure(
            "recover-begin",
            flow_error_of(other, res.status()),
        )),
    }
}

pub fn recover_finish(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    args: &RecoverFinish,
) -> Result<RecoverFinishOut, FlowError> {
    let (res, receipt) = http
        .call_at(
            gov,
            now,
            AccountCall::Open,
            &recover_finish_request(args),
            None,
        )
        .map_err(|error| log_failure("recover-finish", error.into()))?;
    if res.status() == 200 {
        let finished = parse_recover_finish(&res)
            .map_err(|_| log_failure("recover-finish", FlowError::Failed { status: Some(200) }))?;
        let receipt = AuthReceipt::from_reply(receipt, &res);
        return Ok(RecoverFinishOut::Finished(
            Box::new(finished),
            Box::new(receipt),
        ));
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "ticket" => Ok(RecoverFinishOut::Ticket),
        other => Err(log_failure(
            "recover-finish",
            flow_error_of(other, res.status()),
        )),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn password(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    auth_key: &AuthKey,
    salt: &[u8; SALT_LEN],
    kdf: &KdfParams,
    new_auth_key: &AuthKey,
    wrap_pw: &[u8],
    sign_out_others: bool,
) -> Result<PasswordOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &password_request(auth_key, salt, kdf, new_auth_key, wrap_pw, sign_out_others),
            Some(token),
        )
        .map_err(|error| log_failure("password", error.into()))?;
    if res.status() == 204 {
        parse_empty(&res)
            .map_err(|_| log_failure("password", FlowError::Failed { status: Some(204) }))?;
        return Ok(PasswordOut::Changed);
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "bad_credentials" => Ok(PasswordOut::BadCredentials),
        other => Err(log_failure("password", flow_error_of(other, res.status()))),
    }
}

pub fn recovery(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
    auth_key: &AuthKey,
    recovery_auth: &RecoveryAuth,
    wrap_rec: &[u8],
) -> Result<RecoveryOut, FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &recovery_request(auth_key, recovery_auth, wrap_rec),
            Some(token),
        )
        .map_err(|error| log_failure("recovery", error.into()))?;
    if res.status() == 204 {
        parse_empty(&res)
            .map_err(|_| log_failure("recovery", FlowError::Failed { status: Some(204) }))?;
        return Ok(RecoveryOut::Rotated);
    }
    match map_error(&res) {
        HostedError::Flow {
            status: 401, code, ..
        } if code == "bad_credentials" => Ok(RecoveryOut::BadCredentials),
        other => Err(log_failure("recovery", flow_error_of(other, res.status()))),
    }
}

pub fn signout(
    http: &Http,
    gov: &SharedGovernor,
    now: Millis,
    token: &str,
) -> Result<(), FlowError> {
    let res = http
        .call(
            gov,
            now,
            AccountCall::Token,
            &signout_request(),
            Some(token),
        )
        .map_err(|error| log_failure("sign-out", error.into()))?;
    if res.status() == 204 {
        return parse_empty(&res)
            .map_err(|_| log_failure("sign-out", FlowError::Failed { status: Some(204) }));
    }
    Err(log_failure(
        "sign-out",
        flow_error_of(map_error(&res), res.status()),
    ))
}
