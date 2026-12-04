use kalem_sync_engine::hosted::account::{AccountView, account_from_text};

pub(super) enum Incoming {
    Hello {
        vaults: Vec<(String, String)>,
        account: Option<AccountView>,
        notices: Option<String>,
    },
    HelloBad,
    Changed {
        vault: String,
    },
    AccountMsg(AccountView),
    Revoked,
    Bye {
        replaced: bool,
    },
    Unknown,
}

pub(super) fn parse_incoming(text: &str) -> Incoming {
    let Ok(body) = serde_json::from_str::<serde_json::Value>(text) else {
        return Incoming::Unknown;
    };
    let Some(kind) = body.get("t").and_then(serde_json::Value::as_str) else {
        return Incoming::Unknown;
    };
    match kind {
        "hello" => {
            let Some(vaults) = body.get("vaults").and_then(|v| v.as_object()) else {
                return Incoming::HelloBad;
            };
            let mut ids = Vec::with_capacity(vaults.len());
            for (id, cursor) in vaults {
                if let Some(cursor) = cursor.as_str() {
                    ids.push((id.clone(), cursor.to_owned()));
                }
            }
            let account = body
                .get("account")
                .and_then(|nested| account_from_text(&nested.to_string()));
            let notices = body
                .get("notices")
                .and_then(serde_json::Value::as_str)
                .filter(|rev| {
                    !rev.is_empty() && rev.len() <= 64 && rev.bytes().all(|b| b.is_ascii_graphic())
                })
                .map(str::to_owned);
            Incoming::Hello {
                vaults: ids,
                account,
                notices,
            }
        }
        "changed" => match body.get("vault").and_then(serde_json::Value::as_str) {
            Some(vault) => Incoming::Changed {
                vault: vault.to_owned(),
            },
            None => Incoming::Unknown,
        },
        "account" => match body
            .get("account")
            .and_then(|nested| account_from_text(&nested.to_string()))
        {
            Some(view) => Incoming::AccountMsg(view),
            None => Incoming::Unknown,
        },
        "revoked" => Incoming::Revoked,
        "bye" => Incoming::Bye {
            replaced: body.get("reason").and_then(serde_json::Value::as_str) == Some("replaced"),
        },
        _ => Incoming::Unknown,
    }
}
