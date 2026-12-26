use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use hyperbox_avatars::{BookAddress, ContactPhotos, DesktopContacts};
use rusqlite::{Connection as Db, OptionalExtension, params};
use std::path::{Path, PathBuf};

const DB: &str = "The local contacts database could not be read or saved.";
const FILE: &str = "contacts.sqlite";
#[derive(Clone, Serialize, Deserialize)]
pub struct Summary {
    pub id: i64,
    pub label: String,
    pub connection: Option<Connection>,
    pub auto: bool,
    pub linked: bool,
}
pub struct Database(pub(super) Db);
impl Database {
    pub fn open(home: &Path) -> Result<Self> {
        let path = home.join(FILE);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(&path)
                .map_err(|_| DB)?;
        }
        let db = Db::open(path).map_err(|_| DB)?;
        db.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS books(id INTEGER PRIMARY KEY, data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS people(book INTEGER REFERENCES books(id), id TEXT, data TEXT NOT NULL, PRIMARY KEY(book,id));
            CREATE TABLE IF NOT EXISTS addresses(book INTEGER, id TEXT, name TEXT, email TEXT,
                FOREIGN KEY(book,id) REFERENCES people(book,id) ON DELETE CASCADE);
            CREATE INDEX IF NOT EXISTS by_contact ON addresses(book,id);
            CREATE INDEX IF NOT EXISTS by_email ON addresses(email);").map_err(|_|DB)?;
        Ok(Self(db))
    }
    pub fn books(&self) -> Result<Vec<Summary>> {
        let mut stmt = self
            .0
            .prepare("SELECT data FROM books ORDER BY id")
            .map_err(|_| DB)?;
        stmt.query_map([], |r| r.get::<_, String>(0))
            .map_err(|_| DB)?
            .map(|v| serde_json::from_str(&v.map_err(|_| DB)?).map_err(|_| DB))
            .collect()
    }
    pub fn create(&self, label: &str) -> Result<Summary> {
        let label = label.trim();
        if label.is_empty() || label.len() > 160 {
            return Err("Give the address book a short name.");
        }
        // Keep the keyring key distinct even after the database has been replaced.
        let id = (uuid::Uuid::new_v4().as_u128() as i64) & ((1 << 52) - 1);
        let book = Summary {
            id,
            label: label.into(),
            connection: None,
            auto: false,
            linked: false,
        };
        self.save_info(&book)?;
        Ok(book)
    }
    pub fn save_info(&self, book: &Summary) -> Result<()> {
        self.0
            .execute(
                "INSERT INTO books VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
                params![book.id, serde_json::to_string(book).map_err(|_| DB)?],
            )
            .map_err(|_| DB)?;
        Ok(())
    }
    pub fn load(&self, id: i64) -> Result<Book> {
        let info = self.books()?.into_iter().find(|b| b.id == id).ok_or(DB)?;
        let mut stmt = self
            .0
            .prepare("SELECT data FROM people WHERE book=?1 ORDER BY rowid")
            .map_err(|_| DB)?;
        let people = stmt
            .query_map([id], |r| r.get::<_, String>(0))
            .map_err(|_| DB)?
            .map(|v| serde_json::from_str(&v.map_err(|_| DB)?).map_err(|_| DB))
            .collect::<Result<_>>()?;
        Ok(Book { info, people })
    }
    pub fn save(&self, book: &Book) -> Result<()> {
        let tx = self.0.unchecked_transaction().map_err(|_| DB)?;
        // Leave unchanged contacts (including large thumbnails) and their indexes alone.
        let ids: HashSet<_> = book.people.iter().map(|p| p.id.as_str()).collect();
        let removed = {
            let mut stmt = tx
                .prepare("SELECT id FROM people WHERE book=?1")
                .map_err(|_| DB)?;
            stmt.query_map([book.info.id], |r| r.get::<_, String>(0))
                .map_err(|_| DB)?
                .filter(|id| id.as_ref().is_ok_and(|v| !ids.contains(v.as_str())) || id.is_err())
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| DB)?
        };
        for id in removed {
            tx.prepare_cached("DELETE FROM people WHERE book=?1 AND id=?2")
                .map_err(|_| DB)?
                .execute(params![book.info.id, id])
                .map_err(|_| DB)?;
        }
        for p in &book.people {
            self.save_one(book.info.id, p)?;
        }
        tx.commit().map_err(|_| DB)
    }
    pub(crate) fn save_one(&self, id: i64, p: &Person) -> Result<()> {
        let own = self
            .0
            .is_autocommit()
            .then(|| self.0.unchecked_transaction())
            .transpose()
            .map_err(|_| DB)?;
        let changed = self.0
            .prepare_cached("INSERT INTO people VALUES(?1,?2,?3)
                ON CONFLICT(book,id) DO UPDATE SET data=excluded.data WHERE people.data<>excluded.data")
            .map_err(|_| DB)?
            .execute(params![id, p.id, serde_json::to_string(p).map_err(|_| DB)?])
            .map_err(|_| DB)?;
        if changed > 0 {
            self.0
                .prepare_cached("DELETE FROM addresses WHERE book=?1 AND id=?2")
                .map_err(|_| DB)?
                .execute(params![id, p.id])
                .map_err(|_| DB)?;
        }
        if changed > 0 && !p.deleted {
            let mut add = self
                .0
                .prepare_cached("INSERT INTO addresses VALUES(?1,?2,?3,?4)")
                .map_err(|_| DB)?;
            for email in &p.fields.emails {
                add.execute(params![id, p.id, p.fields.name, email.to_lowercase()])
                    .map_err(|_| DB)?;
            }
        }
        if let Some(tx) = own {
            tx.commit().map_err(|_| DB)?;
        }
        Ok(())
    }
    fn read(home: &Path) -> Option<Db> {
        let path = home.join(FILE);
        if !path.is_file() {
            return None;
        }
        Db::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
    }
    pub fn suggestions(home: &Path) -> Vec<BookAddress> {
        let Some(db) = Self::read(home) else {
            return vec![];
        };
        let Ok(mut stmt) = db.prepare("SELECT name,email FROM addresses") else {
            return vec![];
        };
        let Ok(rows) = stmt.query_map([], |r| {
            Ok(BookAddress {
                name: r.get(0)?,
                email: r.get(1)?,
            })
        }) else {
            return vec![];
        };
        rows.flatten().collect()
    }
}
pub struct Photos(pub PathBuf);
impl ContactPhotos for Photos {
    fn photo(&self, account: &str, email: &str) -> std::io::Result<Option<Vec<u8>>> {
        if let Some(db)=Database::read(&self.0)
            && let Ok(Some(photo))=db.query_row("SELECT json_extract(p.data,'$.photo') FROM addresses a JOIN people p USING(book,id) WHERE a.email=?1 LIMIT 1",[email.to_lowercase()],|r|r.get::<_,String>(0)).optional()
            && !photo.is_empty()
            && let Ok(data)=STANDARD.decode(photo) {return Ok(Some(data));}
        DesktopContacts.photo(account, email)
    }
}
