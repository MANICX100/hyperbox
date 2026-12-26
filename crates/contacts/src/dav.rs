//! CardDAV discovery and conditional writes (RFC 6352, RFC 6764).
use super::{Result, card};
use crate::client::{Api, BAD, NETWORK, Remote, read};
use reqwest::{Method, Url, header::LOCATION};
use roxmltree::{Document, Node};
use serde_json::Value;

const DAV: &str = "DAV:";
const CARD: &str = "urn:ietf:params:xml:ns:carddav";
const PROP: &str = r#"<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav"><d:prop><d:current-user-principal/><d:resourcetype/><c:addressbook-home-set/></d:prop></d:propfind>"#;
const QUERY: &str = r#"<c:addressbook-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav"><d:prop><d:getetag/><c:address-data/></d:prop><c:filter/></c:addressbook-query>"#;
fn child<'a>(node: Node<'a, 'a>, tag: (&str, &str)) -> Option<&'a str> {
    node.children()
        .find(|n| n.has_tag_name(tag))?
        .text()
        .map(str::trim)
}
fn document(s: &str) -> Result<Document<'_>> {
    let doc = Document::parse_with_options(
        s,
        roxmltree::ParsingOptions {
            nodes_limit: 1_000_000,
            ..Default::default()
        },
    )
    .map_err(|_| BAD)?;
    if !doc.root_element().has_tag_name((DAV, "multistatus")) {
        return Err(BAD);
    }
    Ok(doc)
}
impl Api {
    async fn xml(
        &self,
        mut url: Url,
        method: &str,
        depth: u8,
        text: &str,
    ) -> Result<(Url, String)> {
        for _ in 0..5 {
            let req = self
                .request(
                    Method::from_bytes(method.as_bytes()).map_err(|_| BAD)?,
                    url.clone(),
                )?
                .header("Depth", depth.to_string())
                .header("Content-Type", "application/xml; charset=utf-8")
                .body(text.to_owned());
            let resp = req.send().await.map_err(|_| NETWORK)?;
            if resp.status().is_redirection() {
                url = url
                    .join(
                        resp.headers()
                            .get(LOCATION)
                            .ok_or(BAD)?
                            .to_str()
                            .map_err(|_| BAD)?,
                    )
                    .map_err(|_| BAD)?;
                continue;
            }
            return Ok((url, String::from_utf8(read(resp).await?).map_err(|_| BAD)?));
        }
        Err("Too many CardDAV redirects.")
    }
    pub(super) async fn discover(&self) -> Result<Url> {
        let mut url = self.base.clone();
        if url.path() == "/" {
            url.set_path("/.well-known/carddav");
        }
        let mut depth = 0;
        for _ in 0..5 {
            let (base, text) = match self.xml(url.clone(), "PROPFIND", depth, PROP).await {
                Ok(page) => page,
                Err(_) if url.path() == "/.well-known/carddav" => {
                    self.xml(self.base.clone(), "PROPFIND", 0, PROP).await?
                }
                Err(e) => return Err(e),
            };
            let doc = document(&text)?;
            let mut books = vec![];
            for r in doc
                .descendants()
                .filter(|n| n.has_tag_name((DAV, "response")))
            {
                if r.descendants()
                    .any(|n| n.has_tag_name((CARD, "addressbook")))
                {
                    let mut book = base
                        .join(child(r, (DAV, "href")).ok_or(BAD)?)
                        .map_err(|_| BAD)?;
                    if !self.allowed(&book) || book.query().is_some() {
                        return Err(BAD);
                    }
                    if !book.path().ends_with('/') {
                        book.path_segments_mut().map_err(|_| BAD)?.push("");
                    }
                    books.push(book);
                }
            }
            if let Some(book) = books.first() {
                if books.len() > 1 {
                    return Err(
                        "Multiple books found. Choose CardDAV and enter the exact address book collection URL.",
                    );
                }
                return Ok(book.clone());
            }
            let link = |tag: (&str, &str)| {
                doc.descendants()
                    .filter(|n| n.has_tag_name(tag))
                    .find_map(|n| child(n, (DAV, "href")))
            };
            if let Some(home) = link((CARD, "addressbook-home-set")) {
                url = base.join(home).map_err(|_| BAD)?;
                depth = 1;
            } else if depth == 0
                && let Some(principal) = link((DAV, "current-user-principal"))
            {
                url = base.join(principal).map_err(|_| BAD)?;
            } else {
                break;
            }
        }
        Err("No address book found. Enter the full CardDAV collection URL.")
    }
    fn collection(&self) -> Result<Url> {
        let url = Url::parse(&self.link.collection).map_err(|_| BAD)?;
        if !self.allowed(&url) || !url.path().ends_with('/') {
            return Err(BAD);
        }
        Ok(url)
    }
    pub(super) async fn dav_list(&self) -> Result<Vec<Remote>> {
        let collection = self.collection()?;
        let (base, text) = self.xml(collection.clone(), "REPORT", 1, QUERY).await?;
        if base != collection {
            return Err("Collection moved. Reconnect to check the new address.");
        }
        let doc = document(&text)?;
        let mut out = vec![];
        for r in doc
            .descendants()
            .filter(|n| n.has_tag_name((DAV, "response")))
        {
            let url = base
                .join(child(r, (DAV, "href")).ok_or(BAD)?)
                .map_err(|_| BAD)?;
            if !self.allowed(&url)
                || !url.as_str().starts_with(collection.as_str())
                || url == collection
            {
                return Err(BAD);
            }
            let prop = r
                .children()
                .filter(|n| n.has_tag_name((DAV, "propstat")))
                .find(|n| {
                    child(*n, (DAV, "status"))
                        .is_some_and(|s| s.split_whitespace().nth(1) == Some("200"))
                })
                .and_then(|n| n.children().find(|n| n.has_tag_name((DAV, "prop"))))
                .ok_or(BAD)?;
            let etag = child(prop, (DAV, "getetag")).ok_or(BAD)?.to_owned();
            let raw = child(prop, (CARD, "address-data")).ok_or(BAD)?;
            let mut cards = card::parse(raw.as_bytes())?;
            if cards.len() != 1 {
                return Err(BAD);
            }
            let Some(person) = cards.pop().flatten() else {
                continue;
            };
            out.push(Remote {
                key: url.to_string(),
                etag,
                person,
                raw: Value::String(raw.to_owned()),
            });
        }
        Ok(out)
    }
    pub(super) async fn dav_write(
        &self,
        p: &super::Person,
        old: Option<&Remote>,
    ) -> Result<String> {
        let base = self.collection()?;
        let key = if let Some(r) = old {
            r.key.to_owned()
        } else {
            format!("{base}{}.vcf", p.id)
        };
        if !key.starts_with(base.as_str()) {
            return Err(BAD);
        }
        let mut req = self.request(
            if p.deleted {
                Method::DELETE
            } else {
                Method::PUT
            },
            Url::parse(&key).map_err(|_| BAD)?,
        )?;
        if let Some(r) = old {
            if r.etag.is_empty() || r.etag == "*" {
                return Err(BAD);
            }
            req = req.header("If-Match", &r.etag);
        } else {
            req = req.header("If-None-Match", "*");
        }
        if !p.deleted {
            let original = old.and_then(|r| Some((r.raw.as_str()?, &r.person.fields)));
            req = req
                .header("Content-Type", "text/vcard; charset=utf-8")
                .body(card::render(p, original));
        }
        super::client::response(req).await?;
        Ok(key)
    }
}
