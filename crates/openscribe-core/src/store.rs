use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::model::{Feedback, Guide, Library, MediaName, Sop};

pub type Result<T> = std::result::Result<T, String>;

const SCHEMA_VERSION: i32 = 1;

pub struct Store {
    conn: Connection,
    media: PathBuf,
    _lock: std::fs::File,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Store {
    /// Opens (or creates) the library in `dir`: `library.db` and `media/`.
    pub fn open(dir: &Path) -> Result<Store> {
        std::fs::create_dir_all(dir.join("media")).map_err(err)?;
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("library.lock"))
            .map_err(err)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(
                    "OpenScribe is already open with this library. Switch to that window instead."
                        .into(),
                );
            }
            Err(std::fs::TryLockError::Error(e)) => {
                return Err(format!("Couldn't lock the library: {e}"));
            }
        }
        let conn = Connection::open(dir.join("library.db")).map_err(err)?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(err)?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(err)?;
        let store = Store {
            conn,
            media: dir.join("media"),
            _lock: lock,
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let version: i32 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(err)?;
        if version > SCHEMA_VERSION {
            return Err(format!(
                "library was written by a newer OpenScribe (schema {version})"
            ));
        }
        if version < 1 {
            self.conn
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS guides (id TEXT PRIMARY KEY, title TEXT NOT NULL, updated INTEGER NOT NULL, doc TEXT NOT NULL);
                     CREATE TABLE IF NOT EXISTS sops (id TEXT PRIMARY KEY, title TEXT NOT NULL, updated INTEGER NOT NULL, doc TEXT NOT NULL);
                     CREATE TABLE IF NOT EXISTS feedback (id TEXT PRIMARY KEY, created INTEGER NOT NULL, doc TEXT NOT NULL);
                     CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                     PRAGMA user_version = 1;",
                )
                .map_err(err)?;
        }
        Ok(())
    }

    pub fn media_dir(&self) -> &Path {
        &self.media
    }

    pub fn load(&self) -> Result<Library> {
        Ok(Library {
            guides: self.docs("SELECT doc FROM guides ORDER BY updated DESC")?,
            sops: self.docs("SELECT doc FROM sops ORDER BY updated DESC")?,
            feedback: self.docs("SELECT doc FROM feedback ORDER BY created DESC")?,
        })
    }

    fn docs<T: DeserializeOwned>(&self, sql: &str) -> Result<Vec<T>> {
        let mut stmt = self.conn.prepare(sql).map_err(err)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
        let mut out = Vec::new();
        for row in rows {
            let doc = row.map_err(err)?;
            match serde_json::from_str(&doc) {
                Ok(v) => out.push(v),
                Err(e) => eprintln!("openscribe: skipping unreadable document: {e}"),
            }
        }
        Ok(out)
    }

    fn json<T: Serialize>(v: &T) -> Result<String> {
        serde_json::to_string(v).map_err(err)
    }

    pub fn save_guide(&self, g: &Guide) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO guides (id, title, updated, doc) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET title = excluded.title, updated = excluded.updated, doc = excluded.doc",
                params![g.id, g.title, g.updated, Self::json(g)?],
            )
            .map(drop)
            .map_err(err)
    }

    pub fn delete_guide(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM guides WHERE id = ?1", [id])
            .map(drop)
            .map_err(err)
    }

    pub fn save_sop(&self, s: &Sop) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO sops (id, title, updated, doc) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET title = excluded.title, updated = excluded.updated, doc = excluded.doc",
                params![s.id, s.title, s.updated, Self::json(s)?],
            )
            .map(drop)
            .map_err(err)
    }

    pub fn delete_sop(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM sops WHERE id = ?1", [id])
            .map(drop)
            .map_err(err)
    }

    pub fn save_feedback(&self, f: &Feedback) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO feedback (id, created, doc) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET doc = excluded.doc",
                params![f.id, f.created, Self::json(f)?],
            )
            .map(drop)
            .map_err(err)
    }

    pub fn delete_feedback(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM feedback WHERE id = ?1", [id])
            .map(drop)
            .map_err(err)
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(drop)
            .map_err(err)
    }

    pub fn sweep_media(&self, lib: &Library) -> Result<usize> {
        let used: std::collections::HashSet<&str> = lib
            .guides
            .iter()
            .flat_map(|g| g.steps.iter().filter_map(|s| s.image.as_deref()))
            .collect();
        let mut removed = 0;
        for entry in std::fs::read_dir(&self.media).map_err(err)? {
            let entry = entry.map_err(err)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !used.contains(name.as_str()) && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

/// Writes `bytes` into `media` under a name derived from their content, and returns that name.
pub fn put_media(media: &Path, bytes: &[u8], ext: &str) -> Result<MediaName> {
    let name = MediaName::try_from(format!("{}.{ext}", content_hash(bytes)))?;
    let path = media.join(&name);
    if !path.exists() {
        let tmp = media.join(format!(".{}.tmp", &*name));
        std::fs::write(&tmp, bytes).map_err(err)?;
        std::fs::rename(&tmp, &path).map_err(err)?;
    }
    Ok(name)
}

fn content_hash(bytes: &[u8]) -> String {
    let fnv = |seed: u64| {
        bytes.iter().fold(seed, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
        })
    };
    format!(
        "{:016x}{:016x}",
        fnv(0xcbf2_9ce4_8422_2325),
        fnv(0x6c62_272e_07bb_0142)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut g = Guide::new("Invite a teammate");
        let mut step = Step::new(StepKind::Action, "Click **Invite**");
        step.image = Some(put_media(store.media_dir(), b"png-bytes", "png").unwrap());
        step.click = Some((0.5, 0.25));
        step.redactions.push(Rect {
            x: 0.1,
            y: 0.1,
            w: 0.2,
            h: 0.1,
        });
        g.steps.push(step);
        store.save_guide(&g).unwrap();
        g.title = "Invite teammates".into();
        store.save_guide(&g).unwrap();
        let mut sop = crate::sop::from_template(
            crate::sop::Template::Standard,
            "Onboarding",
            &[g.id.clone()],
        );
        sop.owner = "Ops".into();
        store.save_sop(&sop).unwrap();
        let fb = crate::feedback::new(FeedbackKind::Idea, "Dark mode", "Please", "Home", None);
        store.save_feedback(&fb).unwrap();
        store.set_setting("port", "7457").unwrap();
        drop(store);

        let store = Store::open(dir.path()).unwrap();
        let lib = store.load().unwrap();
        assert_eq!(lib.guides, vec![g.clone()]);
        assert_eq!(lib.sops, vec![sop]);
        assert_eq!(lib.feedback, vec![fb.clone()]);
        assert_eq!(store.setting("port").as_deref(), Some("7457"));
        assert_eq!(store.setting("missing"), None);

        store.delete_feedback(&fb.id).unwrap();
        assert!(store.load().unwrap().feedback.is_empty());
        let orphan = put_media(store.media_dir(), b"orphan", "jpg").unwrap();
        assert_eq!(store.sweep_media(&lib).unwrap(), 1);
        assert!(!store.media_dir().join(&orphan).exists());
        assert!(
            store
                .media_dir()
                .join(g.steps[0].image.as_deref().unwrap())
                .exists()
        );
        store.delete_guide(&g.id).unwrap();
        assert!(store.load().unwrap().guides.is_empty());
    }

    #[test]
    fn media_names() {
        let dir = tempfile::tempdir().unwrap();
        let a = put_media(dir.path(), b"same", "png").unwrap();
        let b = put_media(dir.path(), b"same", "png").unwrap();
        assert_eq!(a, b);
        assert!(MediaName::try_from(String::from(a.clone())).is_ok());
        assert!(MediaName::try_from("../../etc/passwd".to_string()).is_err());
        assert!(MediaName::try_from("0123.png".to_string()).is_err());
        assert!(MediaName::try_from(a.replace(".png", ".exe")).is_err());
        assert!(put_media(dir.path(), b"same", "exe").is_err());
        let evil = r#"{"id":"s","kind":"action","text":"","image":"../../secret.png","click":null,"target":null,"redactions":[],"url":null}"#;
        assert!(serde_json::from_str::<Step>(evil).is_err());
    }

    #[test]
    fn one_app_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let first = Store::open(dir.path()).unwrap();
        assert!(Store::open(dir.path()).is_err_and(|e| e.contains("already open")));
        drop(first);
        assert!(Store::open(dir.path()).is_ok());
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        drop(Store::open(dir.path()).unwrap());
        let conn = Connection::open(dir.path().join("library.db")).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        assert!(Store::open(dir.path()).err().unwrap().contains("newer"));
    }
}
