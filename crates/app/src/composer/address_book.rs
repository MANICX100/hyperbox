//! One serialized worker for the profile's address books. SQLite, file I/O,
//! network and parsing stay off the GUI and mail workers.
use super::qobject;
use crate::service::service;
use cxx_qt::CxxQtThread;
use cxx_qt_lib::QString;
use hyperbox_contacts::{self as books, Credentials, Database, Fields, Provider, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{Notify, mpsc};
use zeroize::Zeroizing;

const READ: &str = "Choose a readable local file within the size limit.";
const OFFLINE: &str = "Contact sync needs an online profile with a system keyring.";
const BUSY: &str = "Contacts are busy. Try again shortly.";
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Request {
    action: String,
    book: i64,
    id: String,
    label: String,
    file: String,
    username: String,
    server: String,
    client: String,
    provider: Option<Provider>,
    fields: Fields,
    query: String,
    offset: usize,
    enabled: bool,
    #[serde(skip)]
    password: Zeroizing<String>,
}
pub(super) fn request(
    tx: Option<&mpsc::Sender<Request>>,
    text: String,
    password: String,
) -> Result<()> {
    let password = Zeroizing::new(password);
    let mut req: Request = serde_json::from_str(&text).map_err(|_| "Check the contact details.")?;
    req.password = password;
    tx.ok_or("Use your normal profile to manage contacts.")?
        .try_send(req)
        .map_err(|_| BUSY)
}
fn read(file: &str, limit: usize) -> Result<Vec<u8>> {
    let path = crate::file_url::local_path(file);
    let meta = path.metadata().map_err(|_| READ)?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(READ);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| READ)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| READ)?;
    if bytes.len() > limit {
        return Err(READ);
    }
    Ok(bytes)
}
fn export(file: &str, text: &str) -> Result<()> {
    let path = crate::file_url::local_path(file);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options
        .open(&path)
        .map_err(|_| "Choose a new file name for the export.")?;
    if out
        .write_all(text.as_bytes())
        .and_then(|()| out.sync_all())
        .is_err()
    {
        drop(out);
        let _ = std::fs::remove_file(path);
        return Err("Could not save the address book.");
    }
    Ok(())
}
fn send(qt: &CxxQtThread<qobject::Composer>, value: Value) {
    let msg = value.to_string();
    let _ = qt.queue(move |composer| composer.contact_result(QString::from(msg.as_str())));
}
fn view(
    db: &Database,
    book: &books::Book,
    query: &str,
    offset: usize,
    message: String,
) -> Result<Value> {
    let query = query.trim().to_lowercase();
    let mut found = book
        .people
        .iter()
        .filter(|p| p.fields.matches(&query))
        .collect::<Vec<_>>();
    found.sort_by_cached_key(|p| (p.issue.is_empty(), p.fields.label().to_lowercase()));
    let start = offset.min(found.len().saturating_sub(1)) / 20 * 20;
    let rows:Vec<Value>=found.iter().skip(start).take(20).map(|p|json!({
        "id":p.id,"fields":p.fields,"label":p.fields.label(),"photo":p.photo,"issue":p.issue,
        "deleted":p.deleted,"conflict":p.conflict,"pending":p.pending,"remote":p.linked()
    })).collect();
    Ok(
        json!({"books":db.books()?,"book":book.info,"total":book.people.len(),"offset":start,
        "matches":found.len(),"rows":rows,"message":message}),
    )
}
async fn operate(home: &Path, req: Request, qt: &CxxQtThread<qobject::Composer>) -> Result<Value> {
    let mut db = Database::open(home)?;
    let books = db.books()?;
    let id = if req.action == "new" {
        db.create(&req.label)?.id
    } else if req.book != 0 {
        req.book
    } else if let Some(b) = books.first() {
        b.id
    } else {
        db.create("Personal")?.id
    };
    let mut book = db.load(id)?;
    let mut msg = String::new();
    match req.action.as_str() {
        "new" | "load" => {}
        "import" => {
            let result = book.import(&read(&req.file, books::LIMIT)?)?;
            db.save(&book)?;
            msg = format!(
                "{} added, {} matched, {} skipped.",
                result.added, result.merged, result.skipped
            );
        }
        "export" => {
            export(&req.file, &book.export())?;
            msg = "Saved contacts as vCard.".into();
        }
        "edit" | "remove" | "resolve" => {
            match req.action.as_str() {
                "edit" => book.edit(&req.id, req.fields)?,
                "remove" => book.remove(&req.id)?,
                _ => book.resolve(&req.id, req.enabled)?,
            }
            db.save(&book)?;
            msg = "Saved locally.".into();
        }
        "connect" => {
            let provider = req.provider.ok_or(OFFLINE)?;
            let config = if provider == Provider::Google && !req.client.is_empty() {
                String::from_utf8(read(&req.client, 16 * 1024)?).map_err(|_| READ)?
            } else if provider == Provider::Microsoft {
                req.client
            } else {
                String::new()
            };
            let login = Credentials {
                provider,
                username: req.username,
                server: req.server,
                password: req.password,
                config: Zeroizing::new(config),
            };
            let secrets = service().contacts_keyring().ok_or(OFFLINE)?;
            let link = books::authorize(&book.info, login, secrets, |url| {
                send(qt, json!({"browser":url}))
            })
            .await?;
            book.info.connection = Some(link);
            book.info.linked = true;
            book.info.auto = false;
            db.save_info(&book.info)?;
            msg = "Connected. Download and review before uploading any changes.".into();
        }
        "disconnect" => {
            book.info.auto = false;
            book.info.linked = false;
            db.save_info(&book.info)?;
            books::disconnect(id, &*service().contacts_keyring().ok_or(OFFLINE)?).await?;
            msg = "Disconnected. The local contacts are still available.".into();
        }
        "auto" => {
            if !book.info.linked {
                return Err(OFFLINE);
            }
            book.info.auto = req.enabled;
            db.save_info(&book.info)?;
        }
        "download" | "sync" => {
            let upload = req.action == "sync";
            let report = book
                .sync(
                    &mut db,
                    service().contacts_keyring().ok_or(OFFLINE)?,
                    upload,
                )
                .await?;
            msg = format!(
                "{} on server, {} uploaded, {} waiting, {} to review.",
                report.downloaded, report.written, report.waiting, report.review
            );
        }
        _ => return Err("Unknown contact action."),
    }
    view(&db, &book, &req.query, req.offset, msg)
}

pub(super) async fn run(
    home: PathBuf,
    qt: CxxQtThread<qobject::Composer>,
    mut rx: mpsc::Receiver<Request>,
    changed: Arc<Notify>,
    cancel: Arc<Notify>,
) {
    let mut timer = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(30),
        Duration::from_secs(1800),
    );
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let req = tokio::select! {
            req=rx.recv()=>match req{None=>return,Some(req)=>req},
            _=timer.tick()=>{
                if service().desktop_enabled() && home.join("contacts.sqlite").is_file(){
                    let ids=tokio::task::block_in_place(||Database::open(&home).and_then(|db|db.books())).unwrap_or_default();
                    for info in ids.into_iter().filter(|b|b.auto&&b.linked){
                        let req=Request{book:info.id,action:"sync".into(),..Default::default()};
                        let result=execute(&home,req,&qt,&cancel).await;
                        changed.notify_one();
                        send(&qt,json!({"background":info.id,"error":result.err()}));
                    }
                }
                continue;
            }
        };
        let write = !matches!(
            req.action.as_str(),
            "load" | "export" | "new" | "connect" | "disconnect" | "auto"
        );
        let result = execute(&home, req, &qt, &cancel).await;
        if write {
            changed.notify_one();
        }
        send(&qt, result.unwrap_or_else(|error| json!({"error":error})));
    }
}
async fn execute(
    home: &Path,
    req: Request,
    qt: &CxxQtThread<qobject::Composer>,
    cancel: &Arc<Notify>,
) -> Result<Value> {
    let home = home.to_owned();
    let qt = qt.clone();
    let cancel = Arc::clone(cancel);
    let runtime = tokio::runtime::Handle::current();
    // Dropping this future at shutdown must also wake a blocking worker in OAuth or HTTP.
    let (guard, shutdown) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::task::spawn_blocking(move || {
        runtime.block_on(async {
            tokio::select! {
                biased;
                _ = shutdown => Err("Contact operation stopped."),
                () = cancel.notified() => Err("Contact operation cancelled. Refresh to see saved changes."),
                result = operate(&home, req, &qt) => result,
            }
        })
    });
    let result = task.await.map_err(|_| "Contact operation stopped.")?;
    drop(guard);
    result
}
