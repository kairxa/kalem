use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::sync) struct DiscoveryScope {
    session: SessionId,
    revision: u64,
}

impl DiscoveryScope {
    pub(in crate::sync) fn session(self) -> SessionId {
        self.session
    }
}

struct GovEntry {
    gov: SharedGovernor,
    resumed: bool,
    checkout: bool,
    discovery: DiscoveryScope,
    project_metadata: BTreeMap<String, hosted::ProjectTitle>,
}

impl GovEntry {
    fn new(gov: SharedGovernor) -> Self {
        Self {
            discovery: DiscoveryScope {
                session: gov.session(),
                revision: 0,
            },
            gov,
            resumed: false,
            checkout: false,
            project_metadata: BTreeMap::new(),
        }
    }
}

// adr:e4-2c-1-account-thread
#[derive(Clone, Default)]
pub struct Govs(Arc<Mutex<BTreeMap<String, GovEntry>>>);

impl Govs {
    pub fn get_or(&self, account: &str, make: impl FnOnce() -> SharedGovernor) -> SharedGovernor {
        let mut entries = lock(&self.0);
        entries
            .entry(account.to_owned())
            .or_insert_with(|| GovEntry::new(make()))
            .gov
            .clone()
    }

    pub fn get(&self, account: &str) -> Option<SharedGovernor> {
        lock(&self.0).get(account).map(|entry| entry.gov.clone())
    }

    pub fn adopt(&self, account: &str, gov: SharedGovernor) {
        let mut entries = lock(&self.0);
        if entries
            .get(account)
            .is_some_and(|entry| entry.gov.session() == gov.session())
        {
            return;
        }
        if let Some(previous) = entries.insert(account.to_owned(), GovEntry::new(gov)) {
            previous.gov.retire();
        }
    }

    pub fn authenticate(
        &self,
        account: &str,
        lobby: &SharedGovernor,
        now: Millis,
        candidate: &hosted::AuthReceipt,
        view: &AccountView,
        checkout: bool,
    ) -> SharedGovernor {
        let mut entries = lock(&self.0);
        let entry = entries
            .entry(account.to_owned())
            .or_insert_with(|| GovEntry::new(lobby.clone()));
        let gov =
            entry
                .gov
                .authenticate(lobby, now, &candidate.receipt, view, candidate.server_now);
        entry.gov = gov.clone();
        entry.checkout |= checkout;
        entry.discovery = DiscoveryScope {
            session: gov.session(),
            revision: 0,
        };
        entry.project_metadata.clear();
        gov
    }

    pub fn remove(&self, account: &str) {
        let mut entries = lock(&self.0);
        if let Some(previous) = entries.remove(account) {
            previous.gov.retire();
        }
    }

    pub fn is_current(&self, account: &str, session: SessionId) -> bool {
        lock(&self.0)
            .get(account)
            .is_some_and(|entry| entry.gov.session() == session)
    }

    pub fn with_view<T>(
        &self,
        account: &str,
        session: SessionId,
        use_view: impl FnOnce(AccountStamp, Option<AccountStamp>, &AccountView, bool) -> T,
    ) -> Option<T> {
        let entries = lock(&self.0);
        let entry = entries
            .get(account)
            .filter(|entry| entry.gov.session() == session)?;
        let gov = entry.gov.lock_current()?;
        let (stamp, view) = gov.latest_account()?;
        Some(use_view(
            stamp,
            gov.account_usage_stamp(),
            view,
            entry.checkout,
        ))
    }

    pub(in crate::sync) fn discovery_scope(&self, account: &str) -> Option<DiscoveryScope> {
        lock(&self.0).get(account).map(|entry| entry.discovery)
    }

    pub(in crate::sync) fn discovery_scope_for(
        &self,
        account: &str,
        gov: &SharedGovernor,
    ) -> Option<DiscoveryScope> {
        lock(&self.0)
            .get(account)
            .filter(|entry| entry.gov.session() == gov.session())
            .map(|entry| entry.discovery)
    }

    pub(in crate::sync) fn project_title(
        &self,
        account: &str,
        scope: DiscoveryScope,
        rpid: &str,
    ) -> Option<hosted::ProjectTitle> {
        let entries = lock(&self.0);
        let entry = entries
            .get(account)
            .filter(|entry| entry.discovery == scope)?;
        entry.project_metadata.get(rpid).cloned()
    }

    pub(in crate::sync) fn remember_project(
        &self,
        account: &str,
        scope: DiscoveryScope,
        rpid: &str,
        title: &hosted::ProjectTitle,
    ) {
        if let Some(entry) = lock(&self.0)
            .get_mut(account)
            .filter(|entry| entry.discovery == scope)
        {
            entry
                .project_metadata
                .insert(rpid.to_owned(), title.clone());
        }
    }

    pub(in crate::sync) fn discovery_vault_gone(&self, account: &str, rpid: &str) {
        if let Some(entry) = lock(&self.0).get_mut(account) {
            entry.project_metadata.remove(rpid);
            entry.discovery.revision += 1;
        }
    }

    pub(in crate::sync) fn clear_project_metadata(
        &self,
        account: &str,
        scope: DiscoveryScope,
        invalidate: bool,
    ) -> Option<DiscoveryScope> {
        let mut entries = lock(&self.0);
        let entry = entries
            .get_mut(account)
            .filter(|entry| entry.discovery == scope)?;
        entry.project_metadata.clear();
        if invalidate {
            entry.discovery.revision += 1;
        }
        Some(entry.discovery)
    }

    pub fn claim_resume(&self, account: &str) -> bool {
        lock(&self.0)
            .get_mut(account)
            .is_some_and(|entry| !std::mem::replace(&mut entry.resumed, true))
    }

    #[cfg(test)]
    pub fn seed_view(&self, account: &str, view: &AccountView) -> u64 {
        let Some(shared) = self.get(account) else {
            return 0;
        };
        let mut gov = shared.lock();
        let at = gov
            .account_stamp()
            .map_or(Millis::from_u64(0), |stamp| stamp.at);
        gov.note_account(at, view, None);
        gov.account_stamp()
            .expect("the test view was adopted")
            .sequence()
    }

    pub fn note_checkout_for(&self, account: &str, session: SessionId, checkout: bool) {
        if let Some(entry) = lock(&self.0)
            .get_mut(account)
            .filter(|entry| entry.gov.session() == session)
        {
            entry.checkout = checkout;
        }
    }

    #[cfg(test)]
    pub fn note_checkout(&self, account: &str, checkout: bool) {
        let gov = self.get(account).expect("the test account exists");
        self.note_checkout_for(account, gov.session(), checkout);
    }

    pub fn checkout(&self, account: &str) -> bool {
        lock(&self.0)
            .get(account)
            .is_some_and(|entry| entry.checkout)
    }

    pub fn view(&self, account: &str) -> Option<(u64, AccountView)> {
        let entries = lock(&self.0);
        let gov = entries.get(account)?.gov.lock_current()?;
        gov.latest_account()
            .map(|(stamp, view)| (stamp.sequence(), view.clone()))
    }
}
