use super::*;
use hyperbox_auth::{
    GOOGLE_CONTACTS, MICROSOFT_CONTACTS, OAuth, OAuthClient, SecretKind, Secrets, Tokens,
};
use hyperbox_core::contract::{model::AccountId, source::TokenSource};
use reqwest::{Client, Method, RequestBuilder, Response, Url};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use zeroize::Zeroizing;

pub(crate) const NETWORK: &str = "Contact service unavailable. Check the connection and try again.";
pub(crate) const BAD: &str = "Incomplete contact data from the service. Sync stopped.";
pub(crate) const DENIED: &str =
    "Access denied. Check the account, app password or contacts permission.";
const KEY: &str = "Unlock the system keyring and reconnect this address book.";
const CONFIG: &str = "Choose a Google desktop client JSON or enter a Microsoft application ID. Enable the contacts API for that client.";
const FIELDS: &str = "names,emailAddresses,phoneNumbers,biographies,metadata";
const GRAPH: &str = "id,displayName,givenName,surname,emailAddresses,businessPhones,homePhones,mobilePhone,personalNotes,categories,changeKey";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Google,
    Microsoft,
    Apple,
    Yahoo,
    Fastmail,
    Carddav,
}
impl Provider {
    fn endpoint(self, custom: &str) -> Result<Url> {
        let base = match self {
            Self::Google => "https://people.googleapis.com/v1/",
            Self::Microsoft => "https://graph.microsoft.com/v1.0/me/contacts",
            Self::Apple => "https://contacts.icloud.com/",
            Self::Yahoo => "https://carddav.address.yahoo.com/",
            Self::Fastmail => "https://carddav.fastmail.com/",
            Self::Carddav => custom.trim(),
        };
        let invalid = "Enter an HTTPS CardDAV URL without a username, password, query or fragment.";
        let url = Url::parse(base).map_err(|_| invalid)?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid);
        }
        Ok(url)
    }
    fn oauth(self, config: &str) -> Result<OAuth> {
        let profile = if self == Self::Google {
            &GOOGLE_CONTACTS
        } else {
            &MICROSOFT_CONTACTS
        };
        let client = if config.is_empty() {
            OAuthClient::from_config_for(profile).map_err(|_| CONFIG)?
        } else if self == Self::Google {
            hyperbox_auth::read_google_client(config.as_bytes())
                .map_err(|_| CONFIG)?
                .contacts_client()
                .map_err(|_| CONFIG)?
        } else {
            uuid::Uuid::parse_str(config.trim()).map_err(|_| CONFIG)?;
            OAuthClient::new(profile, config.trim(), None).map_err(|_| CONFIG)?
        };
        OAuth::new(client, profile.endpoints()).map_err(|_| CONFIG)
    }
    pub fn uses_browser(self) -> bool {
        matches!(self, Self::Google | Self::Microsoft)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Connection {
    pub provider: Provider,
    pub username: String,
    pub server: String,
    #[serde(default)]
    pub collection: String,
    client_id: String,
}
pub struct Credentials {
    pub provider: Provider,
    pub username: String,
    pub server: String,
    pub password: Zeroizing<String>,
    pub config: Zeroizing<String>,
}
pub async fn authorize(
    info: &Summary,
    login: Credentials,
    secrets: Arc<dyn Secrets>,
    open: impl FnOnce(String) + Send,
) -> Result<Connection> {
    let Credentials {
        provider,
        username,
        server,
        password,
        config,
    } = login;
    let server = provider.endpoint(&server)?.to_string();
    let mut link = Connection {
        provider,
        username: username.trim().into(),
        server,
        collection: String::new(),
        client_id: String::new(),
    };
    let id = AccountId(info.id);
    let secret = if provider.uses_browser() {
        let oauth = provider.oauth(&config)?;
        let sign = oauth.sign_in().await.map_err(|_| CONFIG)?;
        open(sign.url().to_owned());
        let grant = tokio::time::timeout(Duration::from_secs(300), sign.finish())
            .await
            .map_err(|_| "Sign-in expired. Try again.")?
            .map_err(|_| DENIED)?;
        link.username = oauth.verified_email(&grant).await.map_err(|_| DENIED)?;
        link.client_id = oauth.client_id().to_owned();
        Zeroizing::new(grant.refresh_token().to_owned())
    } else {
        if link.username.is_empty() || link.username.contains(':') || password.is_empty() {
            return Err("Enter your username and app password.");
        }
        password
    };
    if let Some(old) = &info.connection {
        if old.provider != provider
            || old.server != link.server
            || !link.username.eq_ignore_ascii_case(&old.username)
        {
            return Err("This address book belongs to another account. Create a separate book.");
        }
        link.collection.clone_from(&old.collection);
    }
    if !provider.uses_browser() {
        let api = Api::new(&link, Auth::Password(secret.clone()))?;
        let url = api.discover().await?;
        if !link.collection.is_empty() && url.as_str() != link.collection {
            return Err("The remote address book changed. Check the server address.");
        }
        link.collection = url.to_string();
    }
    if provider.uses_browser() {
        // Save just the desktop client settings in the keyring. Never replace mail settings.
        secrets
            .store(
                id,
                SecretKind::ContactsClient,
                if config.is_empty() { "-" } else { &config },
            )
            .await
            .map_err(|_| KEY)?;
    }
    secrets
        .store(id, SecretKind::Contacts, &secret)
        .await
        .map_err(|_| KEY)?;
    Ok(link)
}
pub async fn disconnect(id: i64, secrets: &dyn Secrets) -> Result<()> {
    for kind in [SecretKind::Contacts, SecretKind::ContactsClient] {
        secrets.delete(AccountId(id), kind).await.map_err(|_| KEY)?;
    }
    Ok(())
}

pub(crate) enum Auth {
    Password(Zeroizing<String>),
    Bearer(Zeroizing<String>),
}
pub(crate) struct Api {
    pub http: Client,
    pub link: Connection,
    pub base: Url,
    auth: Auth,
}
pub(crate) struct Remote {
    pub key: String,
    pub etag: String,
    pub person: Person,
    pub raw: Value,
}
impl Api {
    pub(crate) fn new(link: &Connection, auth: Auth) -> Result<Self> {
        let base = link.provider.endpoint(&link.server)?;
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(45))
            .user_agent("Hyperbox")
            .build()
            .map_err(|_| NETWORK)?;
        Ok(Self {
            http,
            link: link.clone(),
            base,
            auth,
        })
    }
    pub async fn connect(info: &Summary, secrets: Arc<dyn Secrets>) -> Result<Self> {
        let link = info.connection.as_ref().ok_or(KEY)?;
        if !info.linked {
            return Err(KEY);
        }
        let id = AccountId(info.id);
        let read = |kind| secrets.load(id, kind);
        let token = Zeroizing::new(
            read(SecretKind::Contacts)
                .await
                .map_err(|_| KEY)?
                .ok_or(KEY)?,
        );
        let auth = if link.provider.uses_browser() {
            let config = Zeroizing::new(
                read(SecretKind::ContactsClient)
                    .await
                    .map_err(|_| KEY)?
                    .ok_or(KEY)?,
            );
            let oauth = link
                .provider
                .oauth(if *config == "-" { "" } else { &config })?;
            if oauth.client_id() != link.client_id {
                return Err(KEY);
            }
            let tokens =
                Tokens::new(oauth, token.to_string()).saving(secrets, id, SecretKind::Contacts);
            Auth::Bearer(Zeroizing::new(
                tokens.access_token().await.map_err(|_| DENIED)?,
            ))
        } else {
            Auth::Password(token)
        };
        Self::new(link, auth)
    }
    pub fn allowed(&self, url: &Url) -> bool {
        if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return false;
        }
        if self.base.origin() == url.origin() {
            return true;
        }
        if url.scheme() != "https" || url.port().is_some() {
            return false;
        }
        let host = url.host_str().unwrap_or_default();
        match self.link.provider {
            Provider::Apple => {
                host.ends_with("-contacts.icloud.com") || host == "contacts.icloud.com"
            }
            Provider::Yahoo => host.ends_with(".address.yahoo.com"),
            Provider::Fastmail => host == "carddav.fastmail.com",
            _ => false,
        }
    }
    pub fn request(&self, method: Method, url: Url) -> Result<RequestBuilder> {
        if !self.allowed(&url) {
            return Err("The contact server redirected outside the trusted service.");
        }
        let req = self.http.request(method, url);
        Ok(match &self.auth {
            Auth::Password(p) => req.basic_auth(&self.link.username, Some(p.as_str())),
            Auth::Bearer(t) => req.bearer_auth(t.as_str()),
        })
    }
    pub async fn list(&self) -> Result<Vec<Remote>> {
        if !self.link.provider.uses_browser() {
            return self.dav_list().await;
        }
        let google = self.link.provider == Provider::Google;
        let mut output = vec![];
        let mut next: Option<String> = None;
        let mut seen = HashSet::new();
        let mut budget = LIMIT;
        loop {
            let mut req = self.request(
                Method::GET,
                if google {
                    self.base.join("people/me/connections").map_err(|_| BAD)?
                } else {
                    self.base.clone()
                },
            )?;
            if google {
                req = req.query(&[
                    ("personFields", FIELDS),
                    ("sources", "READ_SOURCE_TYPE_CONTACT"),
                    ("pageSize", "1000"),
                ]);
                if let Some(token) = next.as_deref() {
                    req = req.query(&[("pageToken", token)]);
                }
            } else if let Some(url) = next.as_deref() {
                req = self.request(Method::GET, Url::parse(url).map_err(|_| BAD)?)?;
            } else {
                req = req.query(&[("$select", GRAPH), ("$top", "200")]);
            }
            let body = response(req).await?;
            budget = budget.checked_sub(body.len()).ok_or(BAD)?;
            let data: Value = serde_json::from_slice(&body).map_err(|_| BAD)?;
            let rows = if google { "connections" } else { "value" };
            if let Some(list) = data[rows].as_array() {
                for item in list {
                    output.push(decode(item.clone(), google)?);
                }
            } else if !google || !data.is_object() || data.get(rows).is_some() {
                return Err(BAD);
            }
            let field = if google {
                "nextPageToken"
            } else {
                "@odata.nextLink"
            };
            let Some(token) = data[field].as_str().filter(|v| !v.is_empty()) else {
                break;
            };
            if !seen.insert(token.to_owned()) || seen.len() > 1000 {
                return Err(BAD);
            }
            next = Some(token.to_owned());
        }
        Ok(output)
    }
    pub async fn write(&self, p: &Person, old: Option<&Remote>) -> Result<String> {
        if !self.link.provider.uses_browser() {
            return self.dav_write(p, old).await;
        }
        let google = self.link.provider == Provider::Google;
        let mut url = self.base.clone();
        if google {
            let path = if let Some(r) = old {
                format!(
                    "{}:{}",
                    r.key,
                    if p.deleted {
                        "deleteContact"
                    } else {
                        "updateContact"
                    }
                )
            } else {
                "people:createContact".into()
            };
            url.set_path(&format!("/v1/{path}"));
        } else if let Some(r) = old {
            url.path_segments_mut().map_err(|_| BAD)?.push(&r.key);
        }
        let method = if p.deleted {
            Method::DELETE
        } else if old.is_some() {
            Method::PATCH
        } else {
            Method::POST
        };
        let mut req = self.request(method, url)?;
        if let Some(r) = old {
            if r.etag.is_empty() {
                return Err("This contact has no version. Refresh before writing.");
            }
            if !google {
                req = req.header("If-Match", &r.etag);
            }
        }
        if p.deleted {
            response(req).await?;
            return Ok(String::new());
        }
        let (body, mask) = payload(&p.fields, old, google)?;
        if mask.is_empty() {
            return Ok(p.remote.clone());
        }
        if google {
            req = req.query(&[("personFields", FIELDS)]);
            if old.is_some() {
                req = req.query(&[("updatePersonFields", mask)]);
            }
        }
        let bytes = response(req.json(&body)).await?;
        let data: Value = serde_json::from_slice(&bytes).map_err(|_| BAD)?;
        key(&data, google)
    }
}
pub(crate) async fn response(req: RequestBuilder) -> Result<Vec<u8>> {
    read(req.send().await.map_err(|_| NETWORK)?).await
}
pub(crate) async fn read(mut resp: Response) -> Result<Vec<u8>> {
    match resp.status().as_u16() {
        200..=299 => {}
        401 | 403 => return Err(DENIED),
        409 | 412 => return Err("A contact changed on the server. Sync again to review changes."),
        429 => return Err("The contacts service is busy. Try again later."),
        _ => return Err("The provider rejected the request. Check permissions or refresh."),
    }
    let mut buf = vec![];
    while let Some(chunk) = resp.chunk().await.map_err(|_| NETWORK)? {
        if buf.len() + chunk.len() > LIMIT {
            return Err(BAD);
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}
fn key(v: &Value, google: bool) -> Result<String> {
    let value = v[if google { "resourceName" } else { "id" }]
        .as_str()
        .ok_or(BAD)?;
    let id = if google {
        value.strip_prefix("people/").ok_or(BAD)?
    } else {
        value
    };
    if id.is_empty()
        || id == "."
        || id == ".."
        || (google
            && !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    {
        return Err(BAD);
    }
    Ok(value.to_owned())
}
fn source(v: &Value) -> Option<&Value> {
    v["metadata"]["sources"]
        .as_array()?
        .iter()
        .find(|s| s["type"] == "CONTACT")
}
fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().to_owned()
}
fn values(v: &Value, field: &str) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            if field.is_empty() {
                string(i)
            } else {
                string(&i[field])
            }
        })
        .filter(|v| !v.is_empty())
        .collect()
}
fn decode(raw: Value, google: bool) -> Result<Remote> {
    let mut person = Person::new();
    let f = &mut person.fields;
    let etag = if google {
        f.name = string(&raw["names"][0]["displayName"]);
        f.emails = values(&raw["emailAddresses"], "value");
        f.phones = values(&raw["phoneNumbers"], "value");
        f.note = string(&raw["biographies"][0]["value"]);
        string(&source(&raw).ok_or(BAD)?["etag"])
    } else {
        f.name = string(&raw["displayName"]);
        f.emails = values(&raw["emailAddresses"], "address");
        f.phones = values(&raw["businessPhones"], "");
        f.phones.extend(values(&raw["homePhones"], ""));
        f.phones.push(string(&raw["mobilePhone"]));
        f.note = string(&raw["personalNotes"]);
        f.groups = values(&raw["categories"], "");
        string(&raw["@odata.etag"])
    };
    // A provider may have contacts with only a postal address. Keep them out of writes.
    if f.clean().is_err() {
        person.issue = "Unsupported fields. Edit this contact on the server.".into();
    }
    Ok(Remote {
        key: key(&raw, google)?,
        etag,
        person,
        raw,
    })
}

fn payload(f: &Fields, old: Option<&Remote>, google: bool) -> Result<(Value, String)> {
    let blank = Fields::default();
    let before = old.map_or(&blank, |p| &p.person.fields);
    let mut body = json!({});
    let raw = old.map_or(&Value::Null, |p| &p.raw);
    if before.name != f.name {
        if google {
            body["names"] = if f.name.is_empty() {
                json!([])
            } else {
                json!([{"unstructuredName":f.name}])
            };
        } else {
            body["displayName"] = json!(f.label());
            if old.is_none() && !f.name.is_empty() {
                body["givenName"] = json!(f.name);
            }
        }
    }
    for (field, current, prior) in [
        ("emailAddresses", &f.emails, &before.emails),
        ("phoneNumbers", &f.phones, &before.phones),
    ] {
        if current == prior {
            continue;
        }
        let email = field == "emailAddresses";
        if !google && !email {
            // Keep existing mobile and home classifications. Put new numbers in businessPhones.
            let mut left = current.clone();
            for key in ["mobilePhone", "homePhones", "businessPhones"] {
                let existing = if key == "mobilePhone" {
                    vec![string(&raw[key])]
                } else {
                    values(&raw[key], "")
                };
                let mut kept = Vec::new();
                for number in existing {
                    if let Some(i) = left.iter().position(|v| v == &number) {
                        kept.push(left.remove(i));
                    }
                }
                if key == "businessPhones" {
                    kept.append(&mut left);
                }
                body[key] = if key == "mobilePhone" {
                    json!(kept.first())
                } else {
                    json!(kept)
                };
            }
            continue;
        }
        let key = if google { "value" } else { "address" };
        let mut items = vec![];
        for item in current {
            let mut entry = json!({key:item});
            if let Some(prior) = raw[field]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| string(&v[key]).eq_ignore_ascii_case(item))
            {
                for k in ["type", "displayName", "name"] {
                    if let Some(v) = prior.get(k) {
                        entry[k] = v.clone();
                    }
                }
            }
            items.push(entry);
        }
        body[field] = Value::Array(items);
    }
    if f.note != before.note {
        if google {
            body["biographies"] = if f.note.is_empty() {
                json!([])
            } else {
                json!([{"value":f.note,"contentType":"TEXT_PLAIN"}])
            };
        } else {
            body["personalNotes"] = json!(f.note);
        }
    }
    if !google && before.groups != f.groups {
        body["categories"] = json!(f.groups);
    }
    let mask = body
        .as_object()
        .ok_or(BAD)?
        .keys()
        .cloned()
        .collect::<Vec<_>>()
        .join(",");
    if google && old.is_some() {
        body["metadata"] = json!({"sources":[source(raw).ok_or(BAD)?]});
        body["etag"] = raw["etag"].clone();
    }
    Ok((body, mask))
}
