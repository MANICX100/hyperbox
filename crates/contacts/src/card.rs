use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use calcard::{
    Entry, Parser,
    vcard::{VCard, VCardProperty as Prop, VCardValue},
};

fn contact(card: VCard) -> Option<Person> {
    let mut p = Person::new();
    let all = |prop: Prop| -> Vec<String> {
        card.properties(&prop)
            .flat_map(|e| &e.values)
            .filter_map(|v| v.as_text())
            .map(|v| v.trim().to_string())
            .collect()
    };
    let first = |prop| all(prop).into_iter().next().unwrap_or_default();
    p.fields.name = first(Prop::Fn);
    if p.fields.name.is_empty() {
        let name = all(Prop::N);
        p.fields.name = [3, 1, 2, 0, 4]
            .into_iter()
            .filter_map(|i| name.get(i))
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
    }
    if p.fields.name.is_empty() {
        p.fields.name = first(Prop::Org);
    }
    p.fields.emails = all(Prop::Email)
        .into_iter()
        .map(|v| v.trim_start_matches("mailto:").to_owned())
        .collect();
    p.fields.emails.retain(|v| hyperbox_mime::is_address(v));
    p.fields.phones = all(Prop::Tel)
        .into_iter()
        .map(|v| v.trim_start_matches("tel:").to_owned())
        .collect();
    p.fields.groups = all(Prop::Categories);
    p.fields.note = first(Prop::Note);
    p.uids = all(Prop::Uid)
        .into_iter()
        .filter(|v| !v.is_empty() && !v.contains(['\n', '\r', '\0']))
        .collect();
    p.fields.clean().ok()?;
    if let Some(value) = card.property(&Prop::Photo).and_then(|e| e.values.first()) {
        // Decode only embedded photos. A file must never initiate network requests.
        let bytes = match value {
            VCardValue::Binary(data) => Some(data.data.clone()),
            VCardValue::Text(s) if s.len() < 6_000_000 => {
                let text = s.split_once(";base64,").map_or(s.as_str(), |(_, v)| v);
                STANDARD.decode(text).ok()
            }
            _ => None,
        };
        if let Some(png) = bytes
            .as_deref()
            .and_then(hyperbox_avatars::account_thumbnail)
        {
            p.photo = STANDARD.encode(png);
        }
    }
    Some(p)
}
pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Option<Person>>> {
    if bytes.len() > LIMIT {
        return Err("Choose a vCard file smaller than 64 MiB.");
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| INVALID)?
        .trim_start_matches('\u{feff}');
    let mut parser = Parser::new(text);
    let mut result = Vec::new();
    for _ in 0..=text.len() {
        match parser.entry() {
            Entry::VCard(v) => result.push(contact(v)),
            Entry::Eof => return Ok(result),
            Entry::InvalidLine(_) => continue,
            _ => return Err(INVALID),
        }
        if result.len() > 100_000 {
            return Err("Split this file into fewer than 100,000 contacts.");
        }
    }
    Err(INVALID)
}
fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\r', "")
        .replace('\n', "\\n")
        .replace(';', "\\;")
        .replace(',', "\\,")
}
fn line(out: &mut String, mut value: &str) {
    while value.len() > 74 {
        let mut n = 74;
        while !value.is_char_boundary(n) {
            n -= 1;
        }
        out.push_str(&value[..n]);
        out.push_str("\r\n ");
        value = &value[n..];
    }
    out.push_str(value);
    out.push_str("\r\n");
}

/// Keep unrelated server properties, field parameters and original-resolution photos.
pub(super) fn render(p: &Person, original: Option<(&str, &Fields)>) -> String {
    let fields = &p.fields;
    let mut out = String::new();
    let mut old = None;
    if let Some((source, base)) = original {
        old = Some(base);
        let mut skip = false;
        for raw in source.lines() {
            if !raw.starts_with([' ', '\t']) {
                let tag = raw
                    .split([';', ':'])
                    .next()
                    .unwrap_or("")
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_uppercase();
                skip = match tag.as_str() {
                    "END" => true,
                    "FN" | "N" => base.name != fields.name,
                    "EMAIL" => base.emails != fields.emails,
                    "TEL" => base.phones != fields.phones,
                    "NOTE" => base.note != fields.note,
                    "CATEGORIES" => base.groups != fields.groups,
                    _ => false,
                };
            }
            if !skip {
                out.push_str(raw);
                out.push_str("\r\n");
            }
        }
    } else {
        out.push_str("BEGIN:VCARD\r\nVERSION:3.0\r\n");
        let uid = p.uids.first().unwrap_or(&p.id);
        line(&mut out, &format!("UID:{}", escape(uid)));
        if !p.photo.is_empty() {
            line(&mut out, &format!("PHOTO;ENCODING=b;TYPE=PNG:{}", p.photo));
        }
    }
    if old.is_none_or(|b| b.name != fields.name) {
        let name = escape(fields.label());
        line(&mut out, &format!("FN:{name}"));
        line(&mut out, &format!("N:;{name};;;"));
    }
    if old.is_none_or(|b| b.emails != fields.emails) {
        for email in &fields.emails {
            line(&mut out, &format!("EMAIL:{}", escape(email)));
        }
    }
    if old.is_none_or(|b| b.phones != fields.phones) {
        for tel in &fields.phones {
            line(&mut out, &format!("TEL:{}", escape(tel)));
        }
    }
    if !fields.note.is_empty() && old.is_none_or(|b| b.note != fields.note) {
        line(&mut out, &format!("NOTE:{}", escape(&fields.note)));
    }
    if !fields.groups.is_empty() && old.is_none_or(|b| b.groups != fields.groups) {
        let groups = fields
            .groups
            .iter()
            .map(|v| escape(v))
            .collect::<Vec<_>>()
            .join(",");
        line(&mut out, &format!("CATEGORIES:{groups}"));
    }
    out.push_str("END:VCARD\r\n");
    out
}
