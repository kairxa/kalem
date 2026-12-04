use crate::model::Key;
use crate::remote::RemoteExec;
use crate::remote::mem::MemRemote;

pub trait ContractControl: RemoteExec {
    fn protects_live_keys(&self) -> bool {
        false
    }
    fn control_page_len(&mut self, len: usize);

    fn control_expire(&mut self);

    fn control_server_delete(&mut self, key: &Key) -> bool;
}

impl ContractControl for MemRemote {
    fn control_page_len(&mut self, len: usize) {
        self.set_page_len(len);
    }

    fn control_expire(&mut self) {
        self.expire_cursors();
    }

    fn control_server_delete(&mut self, key: &Key) -> bool {
        self.server_delete(key)
    }
}
