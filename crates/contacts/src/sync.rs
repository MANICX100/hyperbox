//! Each sync reads the complete collection before one conditional write at a time.
//! A link survives a rename. No automatic match by display name alone.
use super::*;
use crate::client::{Api, BAD, Remote};
use hyperbox_auth::Secrets;
use std::sync::Arc;

#[derive(Default)]
pub struct Report {
    pub downloaded: usize,
    pub written: usize,
    pub waiting: usize,
    pub review: usize,
}
fn scalar(base: &str, local: &str, remote: &str) -> Option<String> {
    if local == base {
        return Some(remote.into());
    }
    if remote == base || remote == local {
        return Some(local.into());
    }
    None
}
fn set(base: &[String], local: &[String], remote: &[String]) -> Vec<String> {
    // Removals on either side win for old values. Concurrent additions survive.
    let mut values = local
        .iter()
        .filter(|v| !base.contains(v) || remote.contains(v))
        .cloned()
        .collect::<Vec<_>>();
    for v in remote {
        if !base.contains(v) && !values.contains(v) {
            values.push(v.clone());
        }
    }
    values
}
fn merge(base: &Fields, local: &Fields, remote: &Fields) -> Option<Fields> {
    let mut fields = Fields {
        name: scalar(&base.name, &local.name, &remote.name)?,
        note: scalar(&base.note, &local.note, &remote.note)?,
        emails: set(&base.emails, &local.emails, &remote.emails),
        phones: set(&base.phones, &local.phones, &remote.phones),
        groups: set(&base.groups, &local.groups, &remote.groups),
    };
    fields.clean().ok()?;
    Some(fields)
}
fn writable(f: &Fields, google: bool) -> Fields {
    let mut copy = f.clone();
    if google {
        copy.groups.clear();
    }
    copy
}
impl Book {
    fn reconcile(
        &mut self,
        remote: &[Remote],
        google: bool,
    ) -> Result<Vec<(usize, Option<usize>)>> {
        let mut by_id = HashMap::new();
        let mut index = Index::default();
        let mut names = HashSet::new();
        for (i, r) in remote.iter().enumerate() {
            if by_id.insert(&r.key, i).is_some() {
                return Err(BAD);
            }
            index.add(i, &r.person);
            names.insert(r.person.fields.name.to_lowercase());
        }
        let mut claims: Vec<Vec<usize>> = vec![vec![]; remote.len()];
        let mut writes = vec![];
        let local = self.index();
        for (i, p) in self.people.iter_mut().enumerate() {
            p.issue.clear();
            if !p.remote.is_empty() {
                if let Some(&r) = by_id.get(&p.remote) {
                    claims[r].push(i);
                } else if !p.deleted {
                    p.issue = "No longer on the server. Kept offline.".into();
                }
                continue;
            }
            match index.get(p) {
                Ok(Some(r)) => {
                    let server = &remote[r].person;
                    let same_id = p.uids.iter().any(|u| server.uids.contains(u))
                        || p.fields.emails.iter().any(|e| {
                            server
                                .fields
                                .emails
                                .iter()
                                .any(|s| s.eq_ignore_ascii_case(e))
                        });
                    if !same_id && !p.fields.name.eq_ignore_ascii_case(&server.fields.name) {
                        p.issue =
                            "A phone number matches a different person. Check the details.".into();
                    } else {
                        claims[r].push(i);
                    }
                }
                Err(e) => p.issue = e.into(),
                Ok(None) if p.deleted && !p.pending => continue,
                Ok(None) if p.pending => {
                    p.issue = "An upload was interrupted. Check the server before retrying.".into()
                }
                Ok(None)
                    if !p.fields.name.is_empty()
                        && names.contains(&p.fields.name.to_lowercase()) =>
                {
                    p.issue =
                        "Name already on the server. Add a matching email or phone to link.".into()
                }
                Ok(None) if local.get(p).is_err() => {
                    p.issue = "Shared address. Review before uploading.".into()
                }
                Ok(None) => writes.push((i, None)),
            }
        }
        for (r, record) in remote.iter().enumerate() {
            let server = &record.person;
            let matches = &claims[r];
            if matches.len() > 1 {
                for &i in matches {
                    self.people[i].issue =
                        "Several local contacts match this entry. Review the addresses.".into();
                }
                continue;
            }
            let Some(&i) = matches.first() else {
                if !server.issue.is_empty() {
                    continue;
                }
                match local.get(server) {
                    Ok(None) => {}
                    Ok(Some(i)) => {
                        self.people[i].issue =
                            "Another server contact shares these details. Review online.".into();
                        continue;
                    }
                    Err(_) => continue,
                }
                let mut p = server.clone();
                p.remote = record.key.clone();
                p.base = Some(server.fields.clone());
                self.people.push(p);
                continue;
            };
            let p = &mut self.people[i];
            if !server.issue.is_empty() {
                p.issue.clone_from(&server.issue);
                continue;
            }
            if !p.deleted
                && !local
                    .get(server)
                    .is_ok_and(|found| found.is_none_or(|j| j == i))
            {
                p.issue = "Conflicting email or phone. Review the addresses.".into();
                continue;
            }
            let new = &server.fields;
            let before = p.base.as_ref();
            if p.deleted && before.is_some_and(|old| old != new) {
                p.issue =
                    "Changed online since deletion. Restore and review before deleting.".into();
                continue;
            }
            if !p.deleted {
                if let Some(base) = before {
                    let Some(merged) = merge(base, &p.fields, new) else {
                        p.issue =
                            "Changed both here and online. Choose which version to keep.".into();
                        p.conflict = Some(new.clone());
                        continue;
                    };
                    p.fields = merged;
                } else {
                    // With no history, prefer the remote spelling and preserve all unique addresses.
                    let mut fields = new.clone();
                    fields.enrich(&p.fields);
                    if !new.note.is_empty()
                        && !p.fields.note.is_empty()
                        && new.note != p.fields.note
                    {
                        fields.note = format!("{}\n{}", new.note, p.fields.note);
                    }
                    p.fields = fields;
                }
                if !server.photo.is_empty() {
                    p.photo.clone_from(&server.photo);
                }
            }
            p.remote.clone_from(&record.key);
            p.pending = false;
            p.base = Some(new.clone());
            p.conflict = None;
            if p.deleted || writable(&p.fields, google) != *new {
                writes.push((i, Some(r)));
            }
        }
        writes.retain(|(i, _)| self.people[*i].issue.is_empty());
        Ok(writes)
    }
    pub fn resolve(&mut self, id: &str, server: bool) -> Result<()> {
        let p = self.people.iter_mut().find(|p| p.id == id).ok_or(INVALID)?;
        if let Some(other) = p.conflict.take() {
            if server {
                p.fields = other.clone();
            }
            p.base = Some(other);
        } else if p.pending {
            p.pending = false;
        } else {
            return Err(INVALID);
        }
        p.issue.clear();
        Ok(())
    }
    pub async fn sync(
        &mut self,
        db: &mut Database,
        secrets: Arc<dyn Secrets>,
        upload: bool,
    ) -> Result<Report> {
        let api = Api::connect(&self.info, secrets).await?;
        self.run(db, &api, upload).await
    }
    pub(crate) async fn run(
        &mut self,
        db: &mut Database,
        api: &Api,
        upload: bool,
    ) -> Result<Report> {
        let remote = api.list().await?;
        let google = api.link.provider == Provider::Google;
        let writes = self.reconcile(&remote, google)?;
        db.save(self)?;
        let mut result = Report {
            downloaded: remote.len(),
            written: 0,
            waiting: writes.len(),
            review: self.people.iter().filter(|p| !p.issue.is_empty()).count(),
        };
        if !upload {
            return Ok(result);
        }
        let mut removed = HashSet::new();
        let count = self.people.len();
        for (i, old) in writes {
            let p = &mut self.people[i];
            if old.is_none() {
                p.pending = true;
                db.save_one(self.info.id, p)?;
            }
            let id = api.write(p, old.map(|i| &remote[i])).await?;
            if p.deleted {
                removed.insert(p.id.clone());
            } else {
                if id.is_empty() {
                    return Err(BAD);
                }
                p.remote = id;
                p.base = Some(writable(&p.fields, google));
                p.pending = false;
                db.save_one(self.info.id, p)?;
            }
            result.written += 1;
            result.waiting -= 1;
        }
        let keys = remote.iter().map(|r| &r.key).collect::<HashSet<_>>();
        self.people.retain(|p| {
            !removed.contains(&p.id) && (!p.deleted || p.pending || keys.contains(&p.remote))
        });
        if self.people.len() != count {
            db.save(self)?;
        }
        Ok(result)
    }
}
