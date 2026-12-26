//! Separate offline address books. No provider receives an address from the mail history.
mod card;
mod client;
mod dav;
mod store;
mod sync;

pub use client::{Connection, Credentials, Provider, authorize, disconnect};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
pub use store::{Database, Photos, Summary};

pub type Result<T> = std::result::Result<T, &'static str>;
pub const LIMIT: usize = 64 * 1024 * 1024;
const INVALID: &str = "Check the contact details or choose a valid vCard file.";

#[derive(Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub name: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub groups: Vec<String>,
    pub note: String,
}

fn phone(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).collect()
}
fn unique(values: &mut Vec<String>, key: impl Fn(&str) -> String) {
    let mut seen = HashSet::new();
    values.retain_mut(|v| {
        *v = v.trim().to_owned();
        !v.is_empty() && seen.insert(key(v))
    });
}
impl Fields {
    fn clean(&mut self) -> Result<()> {
        self.name = self.name.trim().to_owned();
        unique(&mut self.emails, str::to_lowercase);
        unique(&mut self.phones, phone);
        unique(&mut self.groups, str::to_lowercase);
        if self.name.contains(['\r', '\n', '\0'])
            || self.emails.iter().any(|e| !hyperbox_mime::is_address(e))
            || self
                .phones
                .iter()
                .chain(&self.groups)
                .any(|v| v.contains(['\r', '\n', '\0']))
            || (self.emails.is_empty() && self.phones.is_empty() && self.name.is_empty())
        {
            return Err(INVALID);
        }
        Ok(())
    }
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            self.emails
                .first()
                .or_else(|| self.phones.first())
                .map_or("", String::as_str)
        } else {
            &self.name
        }
    }
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || std::iter::once(&self.name)
                .chain(&self.emails)
                .chain(&self.phones)
                .chain(&self.groups)
                .any(|v| v.to_lowercase().contains(query))
    }
    fn keys(&self) -> impl Iterator<Item = String> + '_ {
        self.emails
            .iter()
            .map(|e| format!("mail:{}", e.trim().to_lowercase()))
            .chain(
                self.phones
                    .iter()
                    .map(|p| phone(p))
                    .filter(|p| p.len() >= 7)
                    .map(|p| format!("tel:{p}")),
            )
    }
    fn enrich(&mut self, other: &Self) {
        if self.name.is_empty() {
            self.name.clone_from(&other.name);
        }
        if self.note.is_empty() {
            self.note.clone_from(&other.note);
        }
        self.emails.extend(other.emails.iter().cloned());
        self.phones.extend(other.phones.iter().cloned());
        self.groups.extend(other.groups.iter().cloned());
        unique(&mut self.emails, str::to_lowercase);
        unique(&mut self.phones, phone);
        unique(&mut self.groups, str::to_lowercase);
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub id: String,
    pub fields: Fields,
    pub photo: String,
    uids: Vec<String>,
    remote: String,
    base: Option<Fields>,
    pub issue: String,
    pub deleted: bool,
    // Persist before a POST. If the response is lost a full read must resolve it.
    pub pending: bool,
    pub conflict: Option<Fields>,
}
impl Person {
    pub fn linked(&self) -> bool {
        !self.remote.is_empty()
    }
    pub fn new() -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            ..Default::default()
        }
    }
    fn keys(&self) -> impl Iterator<Item = String> + '_ {
        self.fields
            .keys()
            .chain(self.uids.iter().map(|v| format!("uid:{v}")))
    }
}
#[derive(Default)]
struct Index(HashMap<String, HashSet<usize>>);
impl Index {
    fn add(&mut self, pos: usize, p: &Person) {
        for key in p.keys() {
            self.0.entry(key).or_default().insert(pos);
        }
    }
    fn get(&self, p: &Person) -> Result<Option<usize>> {
        let mut found = None;
        for id in p.keys().filter_map(|k| self.0.get(&k)).flatten() {
            if found.replace(*id).is_some_and(|i| i != *id) {
                return Err("Multiple contacts share these details. Review the matches.");
            }
        }
        Ok(found)
    }
}
pub struct Book {
    pub info: Summary,
    pub people: Vec<Person>,
}
#[derive(Default, PartialEq, Debug)]
pub struct Imported {
    pub added: usize,
    pub merged: usize,
    pub skipped: usize,
}
impl Book {
    fn index(&self) -> Index {
        let mut index = Index::default();
        for (i, p) in self.people.iter().enumerate() {
            index.add(i, p)
        }
        index
    }
    pub fn import(&mut self, bytes: &[u8]) -> Result<Imported> {
        let mut report = Imported::default();
        let mut index = self.index();
        // Contacts with no stable identifier can only match an identical card.
        let mut unkeyed = HashSet::new();
        for p in &self.people {
            if p.keys().next().is_none() {
                unkeyed.insert((p.fields.clone(), p.photo.clone()));
            }
        }
        for item in card::parse(bytes)? {
            let Some(incoming) = item else {
                report.skipped += 1;
                continue;
            };
            if incoming.keys().next().is_none()
                && !unkeyed.insert((incoming.fields.clone(), incoming.photo.clone()))
            {
                report.skipped += 1;
                continue;
            }
            match index.get(&incoming) {
                Ok(Some(i)) => {
                    let existing = &mut self.people[i];
                    if existing.deleted
                        || (!existing.fields.name.is_empty()
                            && !incoming.fields.name.is_empty()
                            && existing.fields.name.to_lowercase()
                                != incoming.fields.name.to_lowercase()
                            && !existing.fields.emails.iter().any(|v| {
                                incoming
                                    .fields
                                    .emails
                                    .iter()
                                    .any(|e| v.eq_ignore_ascii_case(e))
                            })
                            && !existing.uids.iter().any(|v| incoming.uids.contains(v)))
                    {
                        report.skipped += 1;
                        continue;
                    }
                    existing.fields.enrich(&incoming.fields);
                    if existing.photo.is_empty() {
                        existing.photo = incoming.photo;
                    }
                    for uid in incoming.uids {
                        if !existing.uids.contains(&uid) {
                            existing.uids.push(uid);
                        }
                    }
                    index.add(i, existing);
                    report.merged += 1;
                }
                Ok(None) => {
                    index.add(self.people.len(), &incoming);
                    self.people.push(incoming);
                    report.added += 1;
                }
                Err(_) => report.skipped += 1,
            }
        }
        if report.added + report.merged + report.skipped == 0 {
            return Err(INVALID);
        }
        Ok(report)
    }
    pub fn export(&self) -> String {
        self.people
            .iter()
            .filter(|p| !p.deleted)
            .map(|p| card::render(p, None))
            .collect()
    }
    pub fn edit(&mut self, id: &str, mut fields: Fields) -> Result<()> {
        fields.clean()?;
        let mut person = Person::new();
        person.fields = fields;
        if let Some(i) = self.index().get(&person)?
            && self.people[i].id != id
        {
            return Err(
                "This email or phone is already in this address book. Edit that contact instead.",
            );
        }
        if id.is_empty() {
            self.people.push(person);
        } else {
            let existing = self.people.iter_mut().find(|p| p.id == id).ok_or(INVALID)?;
            existing.fields = person.fields;
            existing.deleted = false;
            existing.issue.clear();
        }
        Ok(())
    }
    pub fn remove(&mut self, id: &str) -> Result<()> {
        let i = self.people.iter().position(|p| p.id == id).ok_or(INVALID)?;
        if self.people[i].remote.is_empty() && !self.people[i].pending {
            self.people.remove(i);
        } else {
            self.people[i].deleted = true;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests;
