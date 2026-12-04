use super::*;
use crate::sync::worker::{DiscoveryScope, Govs};

#[derive(Clone)]
pub(in crate::sync) struct ProjectTitle {
    pub project_id: String,
    pub title: String,
}

pub(in crate::sync) enum ProjectLookup {
    Found(ProjectTitle),
    Missing,
    Unreadable(FlowError),
}

#[derive(Default)]
pub struct KProjectScan {
    rows: Option<Vec<VaultRow>>,
    index: usize,
    unreadable: Option<FlowError>,
}

pub(in crate::sync) struct ProjectReader<'a> {
    pub http: &'a Http,
    pub gov: &'a SharedGovernor,
    pub now: Millis,
    pub token: &'a str,
    pub key: &'a AccountKey,
    pub cache: Option<(&'a Govs, &'a str, DiscoveryScope)>,
}

impl KProjectScan {
    pub(in crate::sync) fn list(
        &mut self,
        reader: &ProjectReader<'_>,
    ) -> Result<Option<&[VaultRow]>, FlowError> {
        if self.rows.is_some() {
            return Ok(None);
        }
        reader.check_scope()?;
        self.rows = Some(vaults_list(
            reader.http,
            reader.gov,
            reader.now,
            reader.token,
        )?);
        reader.check_scope()?;
        Ok(self.rows.as_deref())
    }

    pub(in crate::sync) fn find(
        &mut self,
        reader: &ProjectReader<'_>,
        project_id: &str,
        excluded: Option<&str>,
    ) -> Result<Option<(String, ProjectTitle)>, FlowError> {
        self.list(reader)?;
        while let Some((rpid, result)) = self.next(reader, excluded)? {
            match result {
                ProjectLookup::Found(title) if title.project_id == project_id => {
                    return Ok(Some((rpid, title)));
                }
                ProjectLookup::Unreadable(error) => {
                    self.unreadable.get_or_insert(error);
                }
                ProjectLookup::Found(_) | ProjectLookup::Missing => {}
            }
        }
        self.unreadable.map_or(Ok(None), Err)
    }

    pub(in crate::sync) fn next(
        &mut self,
        reader: &ProjectReader<'_>,
        excluded: Option<&str>,
    ) -> Result<Option<(String, ProjectLookup)>, FlowError> {
        while let Some(row) = self.rows.as_ref().and_then(|rows| rows.get(self.index)) {
            if excluded == Some(row.id.as_str()) {
                self.index += 1;
                continue;
            }
            let result = reader.lookup(&row.id)?;
            self.index += 1;
            return Ok(Some((row.id.clone(), result)));
        }
        Ok(None)
    }
}

impl ProjectReader<'_> {
    fn check_scope(&self) -> Result<(), FlowError> {
        if self
            .cache
            .is_some_and(|(govs, account, scope)| govs.discovery_scope(account) != Some(scope))
        {
            return Err(FlowError::Cancelled);
        }
        Ok(())
    }

    fn lookup(&self, rpid: &str) -> Result<ProjectLookup, FlowError> {
        self.check_scope()?;
        if let Some((govs, account, scope)) = self.cache
            && let Some(title) = govs.project_title(account, scope, rpid)
        {
            return Ok(ProjectLookup::Found(title));
        }
        let at = self.http.completion(self.now);
        let result = read_kproject(self.http, self.gov, at, rpid, self.token, self.key);
        self.check_scope()?;
        match result {
            Ok(Some(meta)) => {
                let title = ProjectTitle {
                    project_id: meta.project_id,
                    title: meta.title,
                };
                if let Some((govs, account, scope)) = self.cache {
                    govs.remember_project(account, scope, rpid, &title);
                }
                Ok(ProjectLookup::Found(title))
            }
            Ok(None) => Ok(ProjectLookup::Missing),
            Err(
                error @ (FlowError::Refused { .. }
                | FlowError::Stopped(_)
                | FlowError::Cancelled
                | FlowError::Network
                | FlowError::Timeout
                | FlowError::Transient
                | FlowError::Failed {
                    status: None | Some(500..=599),
                }),
            ) => Err(error),
            Err(error) => Ok(ProjectLookup::Unreadable(error)),
        }
    }
}
