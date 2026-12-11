use super::*;
use crate::core::git::checkpoint_key::{CheckpointBinding, CheckpointKey, prepare_checkpoint_key};
use hosted::{KProjectScan, ProjectReader};

pub(crate) type WallClock = Arc<dyn Fn() -> WallMillis + Send + Sync>;

pub(crate) fn wall_clock() -> WallClock {
    Arc::new(wall_now)
}

fn wall_now() -> WallMillis {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    WallMillis::from_unix_ms(u64::try_from(ms).unwrap_or(u64::MAX))
}

pub(crate) fn elapsed_clock() -> Clock {
    static ORIGIN: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();
    let (origin, counted) = *ORIGIN.get_or_init(|| (wall_now().unix_ms(), elapsed_count_ms()));
    Arc::new(move || {
        Millis::from_u64(origin.saturating_add(elapsed_count_ms().saturating_sub(counted)))
    })
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn elapsed_count_ms() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid, writable timespec for the call's duration.
    let read = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &raw mut ts) };
    if read != 0 {
        return instant_count_ms();
    }
    let secs = u64::try_from(ts.tv_sec).unwrap_or(0);
    let nanos = u64::try_from(ts.tv_nsec).unwrap_or(0);
    secs.saturating_mul(1_000).saturating_add(nanos / 1_000_000)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn elapsed_count_ms() -> u64 {
    instant_count_ms()
}

fn instant_count_ms() -> u64 {
    static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let started = *STARTED.get_or_init(std::time::Instant::now);
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

pub trait VaultRemote {
    fn caps(&self) -> Caps;
    fn exec_at(&mut self, now: Millis, op: &RemoteOp) -> RemoteResult;
}

impl VaultRemote for HostedRemote {
    fn caps(&self) -> Caps {
        RemoteExec::caps(self)
    }

    fn exec_at(&mut self, now: Millis, op: &RemoteOp) -> RemoteResult {
        self.set_now(now);
        self.exec_proven(op)
    }
}

pub struct VaultAccess {
    pub keys: VaultKeys,
    pub remote_project_id: Option<String>,
}

impl VaultAccess {
    fn of(rpid: &str, meta: ProjectMeta) -> Self {
        Self {
            keys: VaultKeys {
                rpid: rpid.to_owned(),
                content: content_key(&meta.pk),
                name: name_key(&meta.pk),
                blob: blob_key(&meta.pk),
                ident: ident_key(&meta.pk),
            },
            remote_project_id: Some(meta.project_id),
        }
    }
}

pub enum VaultKeysOut {
    Ready(VaultAccess),
    NoKeys,
    NoProject,
    Flow(FlowError),
}

pub struct FoundBook {
    pub rpid: String,
    pub title: String,
}

#[derive(Clone)]
pub struct OpenBook {
    pub shared: Arc<Shared>,
    pub project_id: String,
    pub title: String,
}

pub struct BookAccess<'a> {
    pub(in crate::sync) door: &'a Http,
    pub(in crate::sync) gov: &'a SharedGovernor,
    pub(in crate::sync) govs: &'a Govs,
    pub(in crate::sync) scope: DiscoveryScope,
    pub(in crate::sync) account: &'a str,
    pub(in crate::sync) token: &'a str,
    pub(in crate::sync) now: Millis,
}

impl BookAccess<'_> {
    fn at(&self) -> Millis {
        self.door.completion(self.now)
    }

    fn list(&self) -> Result<Vec<hosted::VaultRow>, FlowError> {
        hosted::vaults_list(self.door, self.gov, self.now, self.token)
    }

    fn create(
        &self,
        rpid: &str,
        project_claim: Option<&str>,
    ) -> Result<hosted::VaultCreateOut, FlowError> {
        hosted::vault_create_once(
            self.door,
            self.gov,
            self.at(),
            self.token,
            rpid,
            project_claim,
        )
    }

    fn seal(&self, rpid: &str, seal: &store::ProjectSeal) -> Result<KProjectWrite, FlowError> {
        let request =
            hosted::project_seal_request(rpid, &Cond::IfNoneMatchAny, &seal.bytes, &seal.hash);
        hosted::put_kproject(self.door, self.gov, self.at(), self.token, &request)
    }
}

pub struct ReservedBook {
    pub(in crate::sync) rpid: String,
    pub(in crate::sync) seal: store::ProjectSeal,
}

pub enum MintOut {
    Created(String),
    ProjectClaimed(String),
}

pub enum AdoptOut {
    Adopted(ReservedBook),
    Found(FoundBook),
    Gone,
}

pub struct ResumeTarget<'a> {
    pub(in crate::sync) rpid: &'a str,
    pub(in crate::sync) seal: &'a store::ProjectSeal,
    pub(in crate::sync) project_id: &'a str,
    pub(in crate::sync) claim: bool,
}

pub enum ResumeOut {
    Done,
    ProjectClaimed(String),
}

enum EmptyVaultState {
    Empty,
    NonEmpty,
    Gone,
}

#[derive(Default)]
pub struct MintBook {
    reserved: Option<ReservedBook>,
    created: bool,
    retried: bool,
}

#[derive(Default)]
pub enum RecoveryProof {
    #[default]
    Inventory,
    Project {
        empty_listing: bool,
    },
    EmptyVault,
    Create,
    Seal,
    Done,
}

pub(super) fn recovery_collision() -> IpcError {
    IpcError {
        kind: ErrorKind::Conflict,
        message: "the new synced copy was written by another device".into(),
    }
}

pub trait Doors {
    fn governor(&self) -> SharedGovernor;
    fn token(&self, account: &str) -> Option<Zeroizing<String>>;
    fn http(&self) -> Http;
    fn live(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        token: &str,
        seed: u64,
        now: Millis,
    ) -> Option<Live>;
    fn remote(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> Box<dyn VaultRemote>;
    fn kit_pending(&self, account: &str) -> bool;
    fn kit_saved_day(&self, account: &str) -> Option<String>;
    fn keychain_ok(&self) -> bool;
    fn checkpoint_key(
        &self,
        _binding: &CheckpointBinding,
        _expected: Option<blake3::Hash>,
    ) -> Option<CheckpointKey> {
        None
    }

    fn vault_keys(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        account: &str,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> VaultKeysOut;
    fn discover(
        &self,
        access: &BookAccess<'_>,
        scan: &mut KProjectScan,
        project_id: &str,
        excluded: Option<&str>,
    ) -> Result<Option<FoundBook>, JobFail>;

    fn mint(
        &self,
        access: &BookAccess<'_>,
        book: &OpenBook,
        mint: &mut MintBook,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<MintOut, JobFail>;

    fn adopt_claimed(
        &self,
        _access: &BookAccess<'_>,
        _book: &OpenBook,
        _rpid: &str,
        _check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<AdoptOut, JobFail> {
        Err(keys_missing().into())
    }

    fn reserve_book(
        &self,
        _access: &BookAccess<'_>,
        _book: &OpenBook,
        _reserved: &mut Option<ReservedBook>,
    ) -> Result<ReservedBook, JobFail> {
        Err(keys_missing().into())
    }

    fn resume_book(
        &self,
        _access: &BookAccess<'_>,
        _target: ResumeTarget<'_>,
        _proof: &mut RecoveryProof,
        _check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<ResumeOut, JobFail> {
        Err(keys_missing().into())
    }
    fn config(&self) -> Config;
    fn polls(&self) -> bool;
}

pub struct HostedDoors {
    secrets: Arc<dyn SecretStore>,
    door: Box<dyn Fn() -> Http + Send + Sync>,
    live: bool,
}

impl HostedDoors {
    pub(super) fn production(secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            secrets,
            door: Box::new(|| Http::new(Timeouts::default())),
            live: true,
        }
    }

    #[cfg(test)]
    pub(crate) fn for_test(
        secrets: Arc<dyn SecretStore>,
        door: Box<dyn Fn() -> Http + Send + Sync>,
    ) -> Self {
        Self {
            secrets,
            door,
            live: false,
        }
    }

    fn account_key(&self, account: &str) -> Option<AccountKey> {
        match self.secrets.get(&account_key_user(account)) {
            Ok(Some(text)) => match decode_account_key(&text) {
                Some(bytes) => Some(AccountKey::from_bytes(bytes)),
                None => {
                    log("sync: the account key in the keychain does not read");
                    None
                }
            },
            Ok(None) => None,
            Err(_) => {
                log("sync: the account key could not be read from the keychain");
                None
            }
        }
    }

    fn project_claim(&self, account: &str, project_id: &str) -> Result<String, IpcError> {
        let key = self.account_key(account).ok_or_else(keys_missing)?;
        let claim_key = kalem_sync_engine::crypto::derive::project_claim_key(&key);
        Ok(kalem_sync_engine::crypto::ids::project_claim(
            &claim_key, project_id,
        ))
    }

    fn seal_book_for(
        &self,
        account: &str,
        book: &OpenBook,
        rpid: &str,
    ) -> Result<store::ProjectSeal, IpcError> {
        let key = self.account_key(account).ok_or_else(keys_missing)?;
        let no_randomness = || IpcError {
            kind: ErrorKind::Internal,
            message: "the system gave no randomness for the book's keys".into(),
        };
        let meta = ProjectMeta {
            pk: ProjectKey::from_bytes(random_array::<32>().map_err(|_| no_randomness())?),
            project_id: book.project_id.clone(),
            title: book.title.clone(),
        };
        let sealed = vault::seal_project(&key, rpid, &meta)
            .map_err(|_| flow_failure(&FlowError::Failed { status: None }))?;
        Ok(store::ProjectSeal {
            bytes: sealed.bytes().to_vec(),
            hash: *sealed.sha256(),
        })
    }

    fn seal_new_book(&self, account: &str, book: &OpenBook) -> Result<ReservedBook, IpcError> {
        let no_randomness = || IpcError {
            kind: ErrorKind::Internal,
            message: "the system gave no randomness for the book's keys".into(),
        };
        let rpid = hosted::random_rpid().ok_or_else(no_randomness)?;
        let seal = self.seal_book_for(account, book, &rpid)?;
        Ok(ReservedBook { rpid, seal })
    }

    fn check_vault_empty(
        access: &BookAccess<'_>,
        rpid: &str,
    ) -> Result<EmptyVaultState, FlowError> {
        let Some(row) = access.list()?.into_iter().find(|row| row.id == rpid) else {
            return Ok(EmptyVaultState::Gone);
        };
        if row.objects == 0
            && row.bytes == 0
            && hosted::prove_empty_vault(access.door, access.gov, access.at(), access.token, rpid)?
        {
            Ok(EmptyVaultState::Empty)
        } else {
            Ok(EmptyVaultState::NonEmpty)
        }
    }

    fn read_claimed_kproject(
        &self,
        access: &BookAccess<'_>,
        book: &OpenBook,
        rpid: &str,
        key: &AccountKey,
    ) -> Result<AdoptOut, JobFail> {
        match hosted::read_kproject(
            access.door,
            access.gov,
            access.at(),
            rpid,
            access.token,
            key,
        )? {
            Some(meta) if meta.project_id == book.project_id => Ok(AdoptOut::Found(FoundBook {
                rpid: rpid.to_owned(),
                title: meta.title,
            })),
            _ => Err(recovery_collision().into()),
        }
    }
}

pub(crate) fn flow_failure(error: &FlowError) -> IpcError {
    let kind = match error {
        FlowError::QuotaVaults | FlowError::UpdateKalem => ErrorKind::Invalid,
        FlowError::Stopped(_) | FlowError::Refused { .. } | FlowError::Transient => ErrorKind::Busy,
        _ => ErrorKind::Io,
    };
    IpcError {
        kind,
        message: format!("Sync did not answer as hoped: {error}"),
    }
}

pub(crate) fn keys_missing() -> IpcError {
    IpcError {
        kind: ErrorKind::Invalid,
        message: "this device does not hold the account's keys: sign in to Sync again".into(),
    }
}

impl Doors for HostedDoors {
    fn checkpoint_key(
        &self,
        binding: &CheckpointBinding,
        expected: Option<blake3::Hash>,
    ) -> Option<CheckpointKey> {
        prepare_checkpoint_key(
            &crate::sync::keys::CheckpointSecrets(self.secrets.as_ref()),
            binding,
            expected,
        )
    }

    fn governor(&self) -> SharedGovernor {
        crate::sync::hosted_governor()
    }

    fn token(&self, account: &str) -> Option<Zeroizing<String>> {
        match self.secrets.get(&token_user(account)) {
            Ok(token) => token,
            Err(_) => {
                log("sync: the device token could not be read from the keychain");
                None
            }
        }
    }

    fn kit_pending(&self, account: &str) -> bool {
        self.secrets
            .get(&recovery_pending_user(account))
            .is_ok_and(|pending| pending.is_some())
            && !self
                .secrets
                .get(&recovery_unconfirmed_user(account))
                .is_ok_and(|marker| marker.is_some())
    }

    fn kit_saved_day(&self, account: &str) -> Option<String> {
        kit_day_of(self.secrets.as_ref(), account)
    }

    fn keychain_ok(&self) -> bool {
        probe_keychain(self.secrets.as_ref())
    }

    fn http(&self) -> Http {
        (self.door)()
    }

    fn live(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        token: &str,
        seed: u64,
        now: Millis,
    ) -> Option<Live> {
        if !self.live {
            return None;
        }
        Some(Live::new(
            door.for_vault(),
            gov.clone(),
            Zeroizing::new(token.to_owned()),
            seed,
            now,
        ))
    }

    fn remote(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> Box<dyn VaultRemote> {
        Box::new(HostedRemote::bind(door, gov, rpid.to_owned(), token, now))
    }

    fn vault_keys(
        &self,
        door: &Http,
        gov: &SharedGovernor,
        account: &str,
        rpid: &str,
        token: &str,
        now: Millis,
    ) -> VaultKeysOut {
        let Some(account_key) = self.account_key(account) else {
            return VaultKeysOut::NoKeys;
        };
        match hosted::read_kproject(door, gov, now, rpid, token, &account_key) {
            Ok(Some(meta)) => VaultKeysOut::Ready(VaultAccess::of(rpid, meta)),
            Ok(None) => {
                log("sync: the vault holds no project key yet; the book waits");
                VaultKeysOut::NoProject
            }
            Err(error) => VaultKeysOut::Flow(error),
        }
    }

    fn discover(
        &self,
        access: &BookAccess<'_>,
        scan: &mut KProjectScan,
        project_id: &str,
        excluded: Option<&str>,
    ) -> Result<Option<FoundBook>, JobFail> {
        let key = self.account_key(access.account).ok_or_else(keys_missing)?;
        let reader = ProjectReader {
            http: access.door,
            gov: access.gov,
            now: access.now,
            token: access.token,
            key: &key,
            cache: Some((access.govs, access.account, access.scope)),
        };
        let found = scan.find(&reader, project_id, excluded)?;
        Ok(found.map(|(rpid, title)| FoundBook {
            rpid,
            title: title.title,
        }))
    }

    fn mint(
        &self,
        access: &BookAccess<'_>,
        book: &OpenBook,
        mint: &mut MintBook,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<MintOut, JobFail> {
        let claim = self.project_claim(access.account, &book.project_id)?;
        loop {
            if mint.reserved.is_none() {
                mint.reserved = Some(self.seal_new_book(access.account, book)?);
            }
            let reserved = mint.reserved.as_ref().expect("seal held for this vault");
            check()?;
            if !mint.created {
                match access.create(&reserved.rpid, Some(&claim))? {
                    hosted::VaultCreateOut::Created(_) => {
                        mint.created = true;
                        check()?;
                    }
                    hosted::VaultCreateOut::IdClash => {
                        match Self::check_vault_empty(access, &reserved.rpid)? {
                            EmptyVaultState::Empty => {
                                mint.created = true;
                                check()?;
                            }
                            EmptyVaultState::NonEmpty => {
                                return Ok(MintOut::ProjectClaimed(reserved.rpid.clone()));
                            }
                            EmptyVaultState::Gone => {
                                if mint.retried {
                                    return Err(FlowError::Clash.into());
                                }
                                mint.retried = true;
                                mint.reserved = None;
                                continue;
                            }
                        }
                    }
                    hosted::VaultCreateOut::ProjectClaimed(vault) => {
                        return Ok(MintOut::ProjectClaimed(vault));
                    }
                }
            }
            match access.seal(&reserved.rpid, &reserved.seal)? {
                KProjectWrite::Created => {
                    check()?;
                    return Ok(MintOut::Created(reserved.rpid.clone()));
                }
                KProjectWrite::Clash(_) => {
                    return Ok(MintOut::ProjectClaimed(reserved.rpid.clone()));
                }
            }
        }
    }

    fn adopt_claimed(
        &self,
        access: &BookAccess<'_>,
        book: &OpenBook,
        rpid: &str,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<AdoptOut, JobFail> {
        check()?;
        let key = self.account_key(access.account).ok_or_else(keys_missing)?;
        match Self::check_vault_empty(access, rpid)? {
            EmptyVaultState::Gone => return Ok(AdoptOut::Gone),
            EmptyVaultState::NonEmpty => {
                return self.read_claimed_kproject(access, book, rpid, &key);
            }
            EmptyVaultState::Empty => {}
        }
        check()?;
        let seal = self.seal_book_for(access.account, book, rpid)?;
        match access.seal(rpid, &seal)? {
            KProjectWrite::Created => {
                check()?;
                Ok(AdoptOut::Adopted(ReservedBook {
                    rpid: rpid.to_owned(),
                    seal,
                }))
            }
            KProjectWrite::Clash(_) => self.read_claimed_kproject(access, book, rpid, &key),
        }
    }

    fn reserve_book(
        &self,
        access: &BookAccess<'_>,
        book: &OpenBook,
        reserved: &mut Option<ReservedBook>,
    ) -> Result<ReservedBook, JobFail> {
        if reserved.is_none() {
            *reserved = Some(self.seal_new_book(access.account, book)?);
        }
        let rows = access.list()?;
        let reserved = reserved.take().expect("prepared before listing");
        if rows.iter().any(|row| row.id == reserved.rpid) {
            return Err(recovery_collision().into());
        }
        Ok(reserved)
    }

    fn resume_book(
        &self,
        access: &BookAccess<'_>,
        target: ResumeTarget<'_>,
        proof: &mut RecoveryProof,
        check: &mut dyn FnMut() -> Result<(), IpcError>,
    ) -> Result<ResumeOut, JobFail> {
        let ResumeTarget {
            rpid,
            seal,
            project_id,
            claim,
        } = target;
        let key = self.account_key(access.account).ok_or_else(keys_missing)?;
        let reserved =
            vault::open_project(&key, rpid, &seal.bytes).map_err(|_| recovery_collision())?;
        if reserved.project_id != project_id {
            return Err(recovery_collision().into());
        }
        loop {
            check()?;
            *proof = match *proof {
                RecoveryProof::Inventory => access
                    .list()?
                    .iter()
                    .find(|row| row.id == rpid)
                    .map_or(RecoveryProof::Create, |row| RecoveryProof::Project {
                        empty_listing: row.objects == 0 && row.bytes == 0,
                    }),
                RecoveryProof::Project { empty_listing } => {
                    match hosted::read_kproject(
                        access.door,
                        access.gov,
                        access.at(),
                        rpid,
                        access.token,
                        &key,
                    )? {
                        Some(saved)
                            if saved.project_id == reserved.project_id
                                && saved.pk.expose() == reserved.pk.expose() =>
                        {
                            RecoveryProof::Done
                        }
                        None if empty_listing => RecoveryProof::EmptyVault,
                        _ => return Err(recovery_collision().into()),
                    }
                }
                RecoveryProof::EmptyVault => {
                    if !hosted::prove_empty_vault(
                        access.door,
                        access.gov,
                        access.at(),
                        access.token,
                        rpid,
                    )? {
                        return Err(recovery_collision().into());
                    }
                    RecoveryProof::Seal
                }
                RecoveryProof::Create => {
                    let header = if claim {
                        Some(self.project_claim(access.account, project_id)?)
                    } else {
                        None
                    };
                    match access.create(rpid, header.as_deref())? {
                        hosted::VaultCreateOut::Created(_) => RecoveryProof::Seal,
                        hosted::VaultCreateOut::ProjectClaimed(vault) => {
                            return Ok(ResumeOut::ProjectClaimed(vault));
                        }
                        hosted::VaultCreateOut::IdClash => {
                            return Err(recovery_collision().into());
                        }
                    }
                }
                RecoveryProof::Seal => match access.seal(rpid, seal)? {
                    KProjectWrite::Created => RecoveryProof::Done,
                    KProjectWrite::Clash(_) => return Err(recovery_collision().into()),
                },
                RecoveryProof::Done => return Ok(ResumeOut::Done),
            };
        }
    }

    fn config(&self) -> Config {
        Config::new(
            kalem_sync_engine::meta::RULE,
            env!("CARGO_PKG_VERSION").to_owned(),
            crate::core::project::syncapply::in_scope,
            id_line_ident,
            BLOB_THRESHOLD,
            None,
        )
    }

    fn polls(&self) -> bool {
        true
    }
}
