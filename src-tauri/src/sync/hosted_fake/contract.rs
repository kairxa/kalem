use kalem_sync_engine::model::{Key, ProofEpoch};
use kalem_sync_engine::remote::{Caps, Fault, RemoteExec, RemoteOp, Reply};
use kalem_sync_engine::sim::contract::{
    ContractControl, remote_contract as suite_contract, remote_contract_faults as suite_faults,
};

use crate::sync::hosted::HostedRemote;

use super::Fx;

const DAY: u64 = 86_400_000;

struct ContractRemote {
    remote: HostedRemote,
    epoch: ProofEpoch,
}

impl RemoteExec for ContractRemote {
    fn caps(&self) -> Caps {
        self.remote.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        let mut op = op.clone();
        match &mut op {
            RemoteOp::Put { epoch, .. }
            | RemoteOp::HistoryAppend { epoch, .. }
            | RemoteOp::HistoryBlobCreate { epoch, .. }
            | RemoteOp::UploadCreate { epoch, .. }
            | RemoteOp::UploadPart { epoch, .. }
            | RemoteOp::UploadComplete { epoch, .. } => {
                *epoch = Some(self.epoch.clone());
            }
            _ => {}
        }
        self.remote.exec_proven(&op).result
    }
}

impl ContractControl for ContractRemote {
    fn protects_live_keys(&self) -> bool {
        true
    }

    fn control_page_len(&mut self, len: usize) {
        self.remote.control_page_len(len);
    }

    fn control_expire(&mut self) {
        self.remote.control_expire();
    }

    fn control_server_delete(&mut self, key: &Key) -> bool {
        self.remote.control_server_delete(key)
    }
}

#[test]
fn remote_contract() {
    let Some(fx) = Fx::setup(serde_json::json!({})) else {
        return;
    };
    let mut remote = ContractRemote {
        remote: fx.bind(),
        epoch: fx.epoch.clone(),
    };
    suite_contract(&mut remote);
}

#[test]
fn remote_contract_faults() {
    let Some(fx) = Fx::setup(serde_json::json!({ "goneDays": 2 })) else {
        return;
    };
    let mut remote = ContractRemote {
        remote: fx.bind(),
        epoch: fx.epoch.clone(),
    };
    remote.remote.set_expire_advance_ms(3 * DAY);
    suite_faults(&mut remote);
}
