use std::collections::HashSet;

use serde_json::Value as JsonValue;

use super::codex::{edit_entry_lines, name_aliases};
use super::{Inner, Project, clean_title, frontmatter};
use crate::core::codex::{self, family_line, kind_of_path, read_family};
use crate::core::model::{
    Alias, CodexEntry, CodexKind, FamilyCreated, FamilyLink, FamilyPlan, FamilyRelation,
    FamilyRole, FamilySide, GeneratedName, NamePartKind, NodeKind,
};
use crate::core::names::family::{family_parts, links};
use crate::core::{Error, Result, log};

pub const MAX_MEMBERS: usize = 30;

impl Project {
    pub fn family_create(&mut self, plan: &FamilyPlan) -> Result<FamilyCreated> {
        self.run(false, |g| {
            let ids = g.family_create(plan)?;
            g.sync_codex(false);
            Ok(FamilyCreated {
                ids,
                entries: g.codex.entries.clone(),
            })
        })
    }

    pub fn codex_family_link(
        &mut self,
        from_id: &str,
        relation: FamilyRelation,
        of_id: &str,
    ) -> Result<Vec<CodexEntry>> {
        self.run(false, |g| {
            g.codex_family_link(from_id, relation, of_id)?;
            g.sync_codex(false);
            Ok(g.codex.entries.clone())
        })
    }

    pub fn codex_family_unlink(
        &mut self,
        a_id: &str,
        b_id: &str,
        relation: Option<FamilyRelation>,
    ) -> Result<Vec<CodexEntry>> {
        self.run(false, |g| {
            g.codex_family_unlink(a_id, b_id, relation)?;
            g.sync_codex(false);
            Ok(g.codex.entries.clone())
        })
    }
}

fn check(plan: &FamilyPlan) -> Result<()> {
    let bad = |m: &str| Err(Error::Invalid(m.to_string()));
    if plan.members.is_empty() {
        return bad("a family needs a member");
    }
    if plan.members.len() > MAX_MEMBERS {
        return bad("a family has at most 30 members");
    }
    let names = std::iter::once(&plan.person.name).chain(plan.members.iter().map(|m| &m.name));
    for n in names {
        clean_title(&n.display)?;
    }
    let count = |f: &dyn Fn(&crate::core::model::FamilyMember) -> bool| {
        plan.members.iter().filter(|m| f(m)).count()
    };
    for role in [FamilyRole::Father, FamilyRole::Mother, FamilyRole::Spouse] {
        if count(&|m| m.role == role) > 1 {
            return bad("one father, mother and spouse at most");
        }
    }
    if count(&|m| m.role == FamilyRole::Grandparent && m.side.is_none()) > 0 {
        return bad("a grandparent needs a side");
    }
    for side in [FamilySide::Paternal, FamilySide::Maternal] {
        if count(&|m| m.role == FamilyRole::Grandparent && m.side == Some(side)) > 2 {
            return bad("two grandparents a side at most");
        }
    }
    Ok(())
}

pub fn plan_aliases(plan: &FamilyPlan, i: usize, title: &str) -> Vec<Alias> {
    let names: Vec<&GeneratedName> = std::iter::once(&plan.person.name)
        .chain(plan.members.iter().map(|m| &m.name))
        .collect();
    let n = names[i];
    let shared: HashSet<&str> = names
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .flat_map(|(_, o)| family_parts(o).into_iter().map(|p| p.text.trim()))
        .collect();
    let own_family: HashSet<&str> = family_parts(n).iter().map(|p| p.text.trim()).collect();
    let patronyms: HashSet<&str> = n
        .parts
        .iter()
        .filter(|p| p.kind == NamePartKind::Patronym)
        .map(|p| p.text.trim())
        .collect();
    name_aliases(n, title)
        .into_iter()
        .filter(|a| {
            let t = a.text.as_str();
            !patronyms.contains(t) && !(own_family.contains(t) && shared.contains(t))
        })
        .collect()
}

impl Inner {
    fn family_create(&mut self, plan: &FamilyPlan) -> Result<Vec<String>> {
        check(plan)?;
        let existing = match &plan.person.entry {
            None => None,
            Some(id) => {
                let node = self.store.get(id)?;
                let live = node.kind() == NodeKind::Doc && !node.in_trash;
                if !live || kind_of_path(&node.path) != Some(CodexKind::Character) {
                    return Err(Error::Invalid(format!("{id} is not a character entry")));
                }
                Some(id.clone())
            }
        };
        let mut taken: HashSet<String> = HashSet::new();
        let mut fresh = || {
            let id = super::ids::new_id(|s| self.store.nodes.contains_key(s) || taken.contains(s));
            taken.insert(id.clone());
            id
        };
        let mut ids: Vec<String> = Vec::new();
        ids.push(existing.clone().unwrap_or_else(&mut fresh));
        for _ in &plan.members {
            ids.push(fresh());
        }
        let all = links(plan, &ids);
        let names = std::iter::once(&plan.person.name).chain(plan.members.iter().map(|m| &m.name));
        for (i, name) in names.enumerate() {
            if i == 0 && existing.is_some() {
                continue;
            }
            let title = clean_title(&name.display)?;
            let aliases = plan_aliases(plan, i, &title);
            self.codex_create(
                crate::core::codex::kinds::KindRef::Builtin(CodexKind::Character),
                &title,
                &aliases,
                None,
                Some(name),
                &all[i],
                Some(&ids[i]),
            )?;
        }
        if let Some(id) = &existing {
            self.add_links(id, &all[0])?;
        }
        Ok(ids)
    }

    fn add_links(&mut self, id: &str, new: &[FamilyLink]) -> Result<()> {
        let path = self.store.get(id)?.path.clone();
        let bytes = self.disk.read(&path)?;
        let (s, front) = frontmatter::parse(&bytes).map_err(|m| self.disk.format_err(&path, m))?;
        let mut warn = Vec::new();
        let old = read_family(front.extra.get("family"), &path, &mut warn);
        let add: Vec<FamilyLink> = new.iter().filter(|l| !old.contains(l)).cloned().collect();
        if add.is_empty() {
            return Ok(());
        }
        let want: Vec<FamilyLink> = old.iter().chain(&add).cloned().collect();
        let yaml = String::from_utf8_lossy(s.yaml);
        let old_line = yaml.lines().find(|l| {
            l.strip_prefix("family:")
                .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t']))
        });
        let line = match old_line.and_then(|l| appended(l, &add)) {
            Some(l) => l,
            None => family_line(&want).unwrap_or_default(),
        };
        let intended = |out: &Vec<u8>| {
            frontmatter::parse(out).is_ok_and(|(_, f)| {
                let mut f2 = f.clone();
                let mut f1 = front.clone();
                f1.extra.remove("family");
                f2.extra.remove("family");
                read_family(f.extra.get("family"), &path, &mut Vec::new()) == want && f1 == f2
            })
        };
        let out = edit_entry_lines(&bytes, &[("family", Some(line.clone()))])
            .or_else(|| replace_entry(&bytes, "family", &line))
            .filter(intended)
            .unwrap_or_else(|| {
                log(&format!("{path}: frontmatter re-serialised"));
                let mut f = front.clone();
                let v = serde_json::to_value(&want).unwrap_or(JsonValue::Null);
                f.extra.insert("family".into(), v);
                let title = path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&path)
                    .trim_end_matches(".md")
                    .to_string();
                [
                    codex::entry_block(&f, CodexKind::Character, &title),
                    s.body.to_vec(),
                ]
                .concat()
            });
        self.disk.write(&path, &out)?;
        self.refresh(id)?;
        Ok(())
    }

    fn require_live_character(&self, id: &str) -> Result<String> {
        let node = self.store.get(id)?;
        let live = node.kind() == NodeKind::Doc && !node.in_trash;
        if !live || kind_of_path(&node.path) != Some(CodexKind::Character) {
            return Err(Error::Invalid(format!("{id} is not a character entry")));
        }
        Ok(node.path.clone())
    }

    fn codex_family_link(
        &mut self,
        from_id: &str,
        relation: FamilyRelation,
        of_id: &str,
    ) -> Result<()> {
        if from_id == of_id {
            return Err(Error::Invalid(
                "a character cannot be their own relative".into(),
            ));
        }
        self.require_live_character(from_id)?;
        let of_path = self.require_live_character(of_id)?;
        if relation.is_symmetric() {
            let of_bytes = self.disk.read(&of_path)?;
            if let Ok((_, front)) = frontmatter::parse(&of_bytes) {
                let existing = read_family(front.extra.get("family"), &of_path, &mut Vec::new());
                if existing
                    .iter()
                    .any(|l| l.relation == relation && l.of == from_id)
                {
                    return Ok(());
                }
            }
        }
        self.add_links(
            from_id,
            &[FamilyLink {
                relation,
                of: of_id.to_string(),
            }],
        )
    }

    fn codex_family_unlink(
        &mut self,
        a_id: &str,
        b_id: &str,
        relation: Option<FamilyRelation>,
    ) -> Result<()> {
        self.require_live_character(a_id)?;
        let remove = |link: &FamilyLink, target: &str| -> bool {
            if link.of != target {
                return false;
            }
            match relation {
                None => true,
                Some(r) => link.relation == r || r.inverses().contains(&link.relation),
            }
        };
        self.filter_links(a_id, |l| !remove(l, b_id))?;
        if self.require_live_character(b_id).is_ok() {
            self.filter_links(b_id, |l| !remove(l, a_id))?;
        }
        Ok(())
    }

    fn filter_links(&mut self, id: &str, mut keep: impl FnMut(&FamilyLink) -> bool) -> Result<()> {
        let path = self.store.get(id)?.path.clone();
        let bytes = self.disk.read(&path)?;
        let (s, front) = frontmatter::parse(&bytes).map_err(|m| self.disk.format_err(&path, m))?;
        let old = read_family(front.extra.get("family"), &path, &mut Vec::new());
        let want: Vec<FamilyLink> = old.iter().filter(|l| keep(l)).cloned().collect();
        if want.len() == old.len() {
            return Ok(());
        }
        let line = family_line(&want);
        let intended = |out: &Vec<u8>| {
            frontmatter::parse(out).is_ok_and(|(_, f)| {
                let mut f2 = f.clone();
                let mut f1 = front.clone();
                f1.extra.remove("family");
                f2.extra.remove("family");
                read_family(f.extra.get("family"), &path, &mut Vec::new()) == want && f1 == f2
            })
        };
        let out = edit_entry_lines(&bytes, &[("family", line.clone())])
            .or_else(|| match &line {
                Some(l) => replace_entry(&bytes, "family", l),
                None => remove_entry(&bytes, "family"),
            })
            .filter(intended)
            .unwrap_or_else(|| {
                log(&format!("{path}: frontmatter re-serialised"));
                let mut f = front.clone();
                if want.is_empty() {
                    f.extra.remove("family");
                } else {
                    let v = serde_json::to_value(&want).unwrap_or(JsonValue::Null);
                    f.extra.insert("family".into(), v);
                }
                let title = path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&path)
                    .trim_end_matches(".md")
                    .to_string();
                [
                    codex::entry_block(&f, CodexKind::Character, &title),
                    s.body.to_vec(),
                ]
                .concat()
            });
        self.disk.write(&path, &out)?;
        self.refresh(id)?;
        Ok(())
    }
}

fn remove_entry(file: &[u8], key: &str) -> Option<Vec<u8>> {
    let s = frontmatter::split_doc(file);
    let yaml = std::str::from_utf8(s.yaml).ok()?;
    if !s.has_frontmatter {
        return None;
    }
    let bom = if file.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let start = bom + 3 + s.newline.len();
    let lines: Vec<&str> = yaml.split_inclusive('\n').collect();
    let i = match super::format::top_level_line(&lines, key)? {
        Ok(i) => i,
        Err(()) => return None,
    };
    let end = super::format::entry_end(&lines, i);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out.splice(i..end, std::iter::empty::<String>());
    let mut bytes = file[..start].to_vec();
    bytes.extend_from_slice(out.concat().as_bytes());
    bytes.extend_from_slice(&file[start + s.yaml.len()..]);
    Some(bytes)
}

fn replace_entry(file: &[u8], key: &str, line: &str) -> Option<Vec<u8>> {
    let s = frontmatter::split_doc(file);
    let yaml = std::str::from_utf8(s.yaml).ok()?;
    if !s.has_frontmatter {
        return None;
    }
    let bom = if file.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let start = bom + 3 + s.newline.len();
    let lines: Vec<&str> = yaml.split_inclusive('\n').collect();
    let i = match super::format::top_level_line(&lines, key)? {
        Ok(i) => i,
        Err(()) => return None,
    };
    let end = super::format::entry_end(&lines, i);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out.splice(i..end, [format!("{line}{}", s.newline)]);
    let mut bytes = file[..start].to_vec();
    bytes.extend_from_slice(out.concat().as_bytes());
    bytes.extend_from_slice(&file[start + s.yaml.len()..]);
    Some(bytes)
}

fn appended(line: &str, add: &[FamilyLink]) -> Option<String> {
    let value = line.strip_prefix("family:")?;
    let comment = super::format::trailing_comment(value);
    let body = value[..value.len() - comment.len()].trim_end();
    let inner = body.trim_start().strip_prefix('[')?.strip_suffix(']')?;
    let items = family_line(add)?;
    let items = items.strip_prefix("family: [")?.strip_suffix(']')?;
    let head = &body[..body.len() - 1];
    let sep = if inner.trim().is_empty() { "" } else { ", " };
    let head = if inner.trim().is_empty() {
        head.trim_end().to_string()
    } else {
        head.to_string()
    };
    Some(format!("family:{head}{sep}{items}]{comment}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::FamilyRelation;

    fn link(r: FamilyRelation, of: &str) -> FamilyLink {
        FamilyLink {
            relation: r,
            of: of.into(),
        }
    }

    #[test]
    fn appending_keeps_the_line_as_written() {
        let add = [link(FamilyRelation::Child, "b0000001")];
        assert_eq!(
            appended("family: [{relation: spouse,of: a0000001}] # mine", &add).as_deref(),
            Some(
                "family: [{relation: spouse,of: a0000001}, { relation: child, of: b0000001 }] # mine"
            )
        );
        assert_eq!(
            appended("family: []", &add).as_deref(),
            Some("family: [{ relation: child, of: b0000001 }]")
        );
        assert_eq!(appended("family:", &add), None);
    }
}
