use super::client::{Api, Auth};
use super::*;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};
use zeroize::Zeroizing;

struct Temp(PathBuf);
impl Temp {
    fn open() -> (Self, Database, Book) {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let db = Database::open(&dir).unwrap();
        let b = db.create("Offline").unwrap();
        let book = db.load(b.id).unwrap();
        (Self(dir), db, book)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const CARD: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Zoë Example\r\nUID:alpha\r\nitem1.EMAIL;TYPE=HOME:zoe@example.org\r\nTEL:+44 123 456 789\r\nCATEGORIES:Music,Travel\r\nNOTE:First\\nSe\r\n cond\r\nEND:VCARD\r\n";

#[test]
fn folded_google_and_proton_round_trip_and_stay_offline() {
    let (dir, db, mut book) = Temp::open();
    let input = format!(
        "\u{feff}{CARD}BEGIN:VCARD\nVERSION:4.0\nFN:Zoë Example\nEMAIL:ZOE@example.org\nEMAIL:other@example.org\nEND:VCARD\n"
    );
    let stats = book.import(input.as_bytes()).unwrap();
    assert_eq!((stats.added, stats.merged), (1, 1));
    assert_eq!(book.people[0].fields.emails.len(), 2);
    assert_eq!(book.people[0].fields.note, "First\nSecond");
    assert_eq!(book.people[0].fields.groups, ["Music", "Travel"]);
    db.save(&book).unwrap();
    let mut restored = db.load(book.info.id).unwrap();
    assert!(restored.info.connection.is_none());
    assert!(!restored.info.linked);
    assert_eq!(Database::suggestions(&dir.0).len(), 2);
    let exported = restored.export();
    assert_eq!(restored.import(exported.as_bytes()).unwrap().merged, 1);
    assert_eq!(restored.export(), exported);
    let other = db.create("Different account").unwrap();
    assert!(db.load(other.id).unwrap().people.is_empty());
    let id = restored.people[0].id.clone();
    restored.remove(&id).unwrap();
    db.save(&restored).unwrap();
    assert!(Database::suggestions(&dir.0).is_empty());
}
#[test]
fn do_not_merge_names_or_shared_household_numbers() {
    let (_dir, _db, mut b) = Temp::open();
    let stats = b
        .import(
            format!(
                "{CARD}BEGIN:VCARD\nVERSION:3.0\nFN:Other Person\nTEL:+44123456789\nEND:VCARD\n"
            )
            .as_bytes(),
        )
        .unwrap();
    assert_eq!(stats.skipped, 1);
    assert_eq!(b.people.len(), 1);
    assert!(b.import(b"no vCard").is_err());
    assert!(b.import(&[0xff, 0xfe]).is_err());
    assert!(
        b.edit(
            "",
            Fields {
                emails: vec!["bad@example.org\nTo: injected".into()],
                ..Default::default()
            }
        )
        .is_err()
    );
}
#[test]
fn repeated_uid_updates_aliases_and_rejects_cross_person_matches() {
    let (_dir, _db, mut b) = Temp::open();
    b.import(CARD.as_bytes()).unwrap();
    b.import(CARD.replace("zoe@", "alice@").as_bytes()).unwrap();
    assert_eq!(b.people.len(), 1);
    assert_eq!(b.people[0].fields.emails.len(), 2);
    b.edit(
        "",
        Fields {
            emails: vec!["fred@example.org".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        b.import(CARD.replace("zoe@", "fred@").as_bytes())
            .unwrap()
            .skipped,
        1
    );
}
fn api(server: &MockServer, provider: Provider) -> Api {
    let url = server.uri();
    let link:Connection=serde_json::from_value(json!({"provider":provider,"username":"user","server":"https://example.org/","collection":format!("{url}/book/"),"client_id":""})).unwrap();
    let secret = Zeroizing::new("fake-token".to_string());
    let mut api = Api::new(
        &link,
        if provider.uses_browser() {
            Auth::Bearer(secret)
        } else {
            Auth::Password(secret)
        },
    )
    .unwrap();
    api.base = format!("{url}/").parse().unwrap();
    api
}
fn google(name: &str) -> Value {
    json!({"resourceName":"people/c1","etag":"root","metadata":{"sources":[{"type":"CONTACT","etag":"v1","id":"c1"}]},
        "names":[{"displayName":name}],"emailAddresses":[{"value":"ZOE@example.org","type":"work"}]})
}
async fn list(server: &MockServer, connections: Vec<Value>) {
    Mock::given(method("GET"))
        .and(path("/people/me/connections"))
        .and(header("authorization", "Bearer fake-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"connections":connections})))
        .mount(server)
        .await;
}

#[tokio::test]
async fn import_then_sign_in_links_instead_of_creating_and_patches_only_changed_fields() {
    let (_dir, mut db, mut b) = Temp::open();
    b.import(CARD.as_bytes()).unwrap();
    let server = MockServer::builder().start().await;
    let api = api(&server, Provider::Google);
    list(&server, vec![google("Zoë Example")]).await;
    let report = b.run(&mut db, &api, false).await.unwrap();
    assert_eq!(report.waiting, 1);
    assert_eq!(b.people.len(), 1);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    Mock::given(method("PATCH"))
        .and(path("/v1/people/c1:updateContact"))
        .respond_with(ResponseTemplate::new(200).set_body_json(google("Zoë Example")))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(b.run(&mut db, &api, true).await.unwrap().written, 1);
    let requests = server.received_requests().await.unwrap();
    let patch = requests.last().unwrap();
    let mask = patch
        .url
        .query_pairs()
        .find(|(key, _)| key == "updatePersonFields")
        .unwrap()
        .1;
    // The full app enables serde_json/preserve_order. The API accepts either order.
    assert_eq!(
        mask.split(',').collect::<HashSet<_>>(),
        HashSet::from(["biographies", "phoneNumbers"])
    );
    let body: Value = patch.body_json().unwrap();
    assert_eq!(body["metadata"]["sources"][0]["etag"], "v1");
    assert_eq!(body["phoneNumbers"][0]["value"], "+44 123 456 789");
    assert!(body.get("emailAddresses").is_none());
    assert!(requests.iter().all(|r| r.method.as_str() != "POST"));
}
#[tokio::test]
async fn overlapping_edits_require_review_and_remote_rename_survives() {
    let (_dir, mut db, mut b) = Temp::open();
    let s = MockServer::builder().start().await;
    let api = api(&s, Provider::Google);
    list(&s, vec![google("Before")]).await;
    b.run(&mut db, &api, false).await.unwrap();
    let p = &mut b.people[0];
    let id = p.id.clone();
    p.fields.name = "Here".into();
    s.reset().await;
    list(&s, vec![google("There")]).await;
    let result = b.run(&mut db, &api, true).await.unwrap();
    assert_eq!((result.review, result.written), (1, 0));
    b.resolve(&id, true).unwrap();
    assert_eq!(b.people[0].fields.name, "There");
    assert_eq!(b.run(&mut db, &api, true).await.unwrap().written, 0);
}
#[tokio::test]
async fn interrupted_create_never_reposts_after_restart() {
    let (_dir, mut db, mut b) = Temp::open();
    b.import(CARD.as_bytes()).unwrap();
    let s = MockServer::builder().start().await;
    let api = api(&s, Provider::Google);
    list(&s, vec![]).await;
    Mock::given(method("POST"))
        .and(path("/v1/people:createContact"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&s)
        .await;
    assert!(b.run(&mut db, &api, true).await.is_err());
    let mut recovered = db.load(b.info.id).unwrap();
    assert_eq!(recovered.run(&mut db, &api, true).await.unwrap().review, 1);
    s.reset().await;
    list(&s, vec![google("Zoë Example")]).await;
    recovered.run(&mut db, &api, false).await.unwrap();
    assert_eq!(recovered.people.len(), 1);
    assert!(!recovered.people[0].pending);
}
#[tokio::test]
async fn graph_paging_and_conditional_update() {
    let (_dir, mut db, mut b) = Temp::open();
    let s = MockServer::builder().start().await;
    let api = api(&s, Provider::Microsoft);
    Mock::given(method("GET"))
        .and(path("/"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"value":[],"@odata.nextLink":format!("{}/two",s.uri())})),
        )
        .mount(&s)
        .await;
    Mock::given(method("GET")).and(path("/two")).respond_with(ResponseTemplate::new(200).set_body_json(json!({"value":[{"id":"a","@odata.etag":"v2","displayName":"Z","emailAddresses":[{"address":"zoe@example.org"}]}]}))).mount(&s).await;
    b.run(&mut db, &api, false).await.unwrap();
    b.people[0].fields.note = "added".into();
    Mock::given(method("PATCH"))
        .and(header("if-match", "v2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id":"a"})))
        .expect(1)
        .mount(&s)
        .await;
    assert_eq!(b.run(&mut db, &api, true).await.unwrap().written, 1);
}
#[tokio::test]
async fn carddav_discovers_collection_and_preserves_unrelated_properties() {
    let (_dir, mut db, mut b) = Temp::open();
    let s = MockServer::builder().start().await;
    let api = api(&s, Provider::Carddav);
    let start =
        r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav"><d:response>"#;
    let end = "</d:response></d:multistatus>";
    Mock::given(method("PROPFIND")).respond_with(ResponseTemplate::new(207).set_body_string(format!("{start}<d:href>/book/</d:href><d:propstat><d:prop><d:resourcetype><c:addressbook/></d:resourcetype></d:prop></d:propstat>{end}"))).mount(&s).await;
    assert_eq!(api.discover().await.unwrap().path(), "/book/");
    let card = CARD.replace("END:VCARD", "X-KEEP:custom\r\nEND:VCARD");
    let xml = format!(
        "{start}<d:href>/book/one.vcf</d:href><d:propstat><d:prop><d:getetag>v1</d:getetag><c:address-data>{card}</c:address-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>{end}"
    );
    Mock::given(method("REPORT"))
        .respond_with(ResponseTemplate::new(207).set_body_string(xml))
        .mount(&s)
        .await;
    b.run(&mut db, &api, false).await.unwrap();
    b.people[0].fields.note = "Modified".into();
    Mock::given(method("PUT"))
        .and(header("if-match", "v1"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    b.run(&mut db, &api, true).await.unwrap();
    let requests = s.received_requests().await.unwrap();
    let body = std::str::from_utf8(&requests.last().unwrap().body).unwrap();
    assert!(body.contains("X-KEEP:custom") && body.contains("NOTE:Modified"));
}
#[tokio::test]
async fn redirect_cannot_send_credentials_to_another_host() {
    let s = MockServer::builder().start().await;
    for provider in [
        Provider::Google,
        Provider::Microsoft,
        Provider::Apple,
        Provider::Yahoo,
        Provider::Fastmail,
        Provider::Carddav,
    ] {
        let api = api(&s, provider);
        assert!(!api.allowed(&"https://example.invalid/".parse().unwrap()));
        assert!(!api.allowed(&"http://contacts.icloud.com/".parse().unwrap()));
    }
}
#[test]
fn oauth_profiles_do_not_change_mail_permissions() {
    use hyperbox_auth::*;
    assert_eq!(
        GOOGLE_CONTACTS.resources[0].scopes,
        ["https://www.googleapis.com/auth/contacts"]
    );
    assert_eq!(
        MICROSOFT_CONTACTS.resources[0].scopes,
        ["https://graph.microsoft.com/Contacts.ReadWrite"]
    );
    for p in [&GOOGLE, &MICROSOFT] {
        assert!(
            p.resources
                .iter()
                .flat_map(|r| r.scopes)
                .all(|s| !s.to_lowercase().contains("contact"))
        );
    }
}

#[test]
fn unkeyed_reimports_are_idempotent_and_do_not_merge_different_notes() {
    let (_dir, db, mut book) = Temp::open();
    let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Sam\r\nNOTE:first\r\nEND:VCARD\r\n";
    assert_eq!(book.import(card.as_bytes()).unwrap().added, 1);
    db.save(&book).unwrap();
    let before = db.0.total_changes();
    assert_eq!(book.import(card.as_bytes()).unwrap().skipped, 1);
    db.save(&book).unwrap();
    assert_eq!(db.0.total_changes(), before);
    assert_eq!(
        book.import(card.replace("first", "second").as_bytes())
            .unwrap()
            .added,
        1
    );
}

#[tokio::test]
async fn duplicate_server_matches_block_uploads_and_do_not_clone_the_local_person() {
    let (_dir, mut db, mut book) = Temp::open();
    book.import(CARD.as_bytes()).unwrap();
    let server = MockServer::builder().start().await;
    let api = api(&server, Provider::Google);
    let mut second = google("Other");
    second["resourceName"] = json!("people/c2");
    list(&server, vec![google("Example"), second]).await;
    let result = book.run(&mut db, &api, true).await.unwrap();
    assert_eq!(
        (result.review, result.written, book.people.len()),
        (1, 0, 1)
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn delete_is_local_until_sync_and_server_edits_block_it() {
    let (_dir, mut db, mut book) = Temp::open();
    let s = MockServer::builder().start().await;
    let api = api(&s, Provider::Google);
    list(&s, vec![google("Sam")]).await;
    book.run(&mut db, &api, false).await.unwrap();
    let id = book.people[0].id.clone();
    book.remove(&id).unwrap();
    assert_eq!(book.run(&mut db, &api, false).await.unwrap().waiting, 1);
    assert!(book.export().is_empty());
    s.reset().await;
    list(&s, vec![google("Changed")]).await;
    assert_eq!(book.run(&mut db, &api, true).await.unwrap().review, 1);
    assert!(book.people[0].deleted);
    assert_eq!(s.received_requests().await.unwrap().len(), 1);
}

#[test]
#[ignore = "bulk import and resource audit"]
fn bulk_import_and_repeat() {
    use std::fmt::Write;
    use std::time::Instant;
    let (dir, db, mut book) = Temp::open();
    let mut cards = String::new();
    for i in 0..10_000 {
        write!(&mut cards, "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Example {i}\r\nEMAIL:user{i}@example.org\r\nEND:VCARD\r\n").unwrap();
    }
    for trial in 0..11 {
        let start = Instant::now();
        let report = book.import(cards.as_bytes()).unwrap();
        assert_eq!(report.added, if trial == 0 { 10_000 } else { 0 });
        db.save(&book).unwrap();
        book = db.load(book.info.id).unwrap();
        assert_eq!(Database::suggestions(&dir.0).len(), 10_000);
        assert_eq!(book.people.len(), 10_000);
        eprintln!("cycle {trial}: {:?}", start.elapsed());
    }
}

#[tokio::test]
async fn contacts_oauth_loopback_and_refresh_use_only_the_selected_resource() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use hyperbox_auth::{
        Endpoints, GOOGLE_CONTACTS, MICROSOFT_CONTACTS, OAuth, OAuthClient, Tokens,
    };
    use hyperbox_core::contract::source::TokenSource;
    use reqwest::Url;
    use wiremock::matchers::body_string_contains;
    let email = "reader@example.org";
    let id = "00000000-0000-0000-0000-00000000c11e";
    for (profile, secret) in [
        (&GOOGLE_CONTACTS, Some("fixture".into())),
        (&MICROSOFT_CONTACTS, None),
    ] {
        let server = MockServer::builder().start().await;
        let base = Url::parse(&server.uri()).unwrap();
        let endpoints = Endpoints {
            authorize: "https://consent.example.org/authorize".parse().unwrap(),
            token: base.join("token").unwrap(),
            userinfo: base.join("userinfo").unwrap(),
            revoke: None,
        };
        let oauth = OAuth::new(OAuthClient::new(profile, id, secret).unwrap(), endpoints).unwrap();
        let sign = oauth.sign_in().await.unwrap();
        let consent = Url::parse(sign.url()).unwrap();
        let q: HashMap<_, _> = consent.query_pairs().into_owned().collect();
        let scope = profile.resources[0].scopes[0];
        assert_eq!(
            q["scope"],
            format!("{} {scope}", profile.identity_scopes.join(" "))
        );
        assert_eq!(q["code_challenge_method"], "S256");
        let claims = json!({"aud":id, "iss":"https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0", "email":email});
        let token = format!(
            "eyJhbGciOiJSUzI1NiJ9.{}.c2ln",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        Mock::given(method("POST")).and(body_string_contains("grant_type=authorization_code"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token":"initial", "expires_in":3600, "refresh_token":"fixture", "token_type":"Bearer",
                "scope":q["scope"],"id_token":token
            }))).expect(1).mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/userinfo"))
            .and(header("authorization", "Bearer initial"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"email":email,"email_verified":true})),
            )
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(body_string_contains("grant_type=refresh_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token":"renewed","expires_in":3600,"token_type":"Bearer","scope":scope
            })))
            .expect(1)
            .mount(&server)
            .await;
        let redirect = format!("{}/?state={}&code=fixture", q["redirect_uri"], q["state"]);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let (grant, page) = tokio::join!(sign.finish(), client.get(redirect).send());
        assert!(page.unwrap().status().is_success());
        let grant = grant.unwrap();
        assert_eq!(oauth.verified_email(&grant).await.unwrap(), email);
        let tokens = Tokens::new(oauth, grant.refresh_token().into());
        assert_eq!(tokens.access_token().await.unwrap(), "renewed");
    }
}
