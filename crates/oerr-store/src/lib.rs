//! oerr-store: SQLite-Persistenz (Warteschlange, Einstellungen, Download-Verlauf, Such-/URL-Historie).
//!
//! WAL-Modus und eine Transaktion je Speichervorgang sorgen dafür, dass ein Strom- oder
//! Programmabbruch höchstens den letzten Zwischenstand kostet.

mod recover;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{NaiveDateTime, Utc};
use oerr_core::MediaItem;
use oerr_downloader::{Job, JobStore};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

pub use recover::{Opened, back_up, open_or_recover};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Datenbank: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Daten: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Datei: {0}")]
    Io(#[from] std::io::Error),
    #[error("Datenbank beschädigt: {0}")]
    Corrupt(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS jobs (
    id       INTEGER PRIMARY KEY,
    position INTEGER NOT NULL,
    data     TEXT    NOT NULL
);
CREATE TABLE IF NOT EXISTS unreadable_jobs (
    id   INTEGER PRIMARY KEY,
    data TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS history (
    item_id     TEXT PRIMARY KEY,
    title       TEXT NOT NULL,
    file        TEXT NOT NULL,
    finished_at TEXT NOT NULL,
    topic       TEXT NOT NULL DEFAULT '',
    sender      TEXT NOT NULL DEFAULT '',
    page_url    TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS recent (
    kind  TEXT NOT NULL,
    value TEXT NOT NULL,
    used_at TEXT NOT NULL,
    PRIMARY KEY (kind, value)
);
";

/// Ein abgeschlossener Download im Verlauf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub item_id: String,
    pub title: String,
    pub file: String,
    /// Unixzeit in ms.
    pub finished_at: i64,
    /// Erst seit 0.8.0 vermerkt, sonst leer; ebenso Sender und Seitenadresse.
    pub topic: String,
    pub sender: String,
    pub page_url: String,
}

/// Spalten, die Datenbanken aus Versionen vor 0.8.0 noch fehlen.
fn add_history_columns(conn: &Connection) -> Result<()> {
    for column in ["topic", "sender", "page_url"] {
        let known: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('history') WHERE name = ?1)",
            [column],
            |r| r.get(0),
        )?;
        if !known {
            conn.execute_batch(&format!(
                "ALTER TABLE history ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"
            ))?;
        }
    }
    Ok(())
}

/// Zugriff auf die Datenbank (thread-sicher).
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Öffnet (bzw. erstellt) die Datenbank.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?)
    }

    /// Datenbank im Speicher (für Tests).
    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(SCHEMA)?;
        add_history_columns(&conn)?;
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Speichert die komplette Warteschlange (ersetzt den bisherigen Stand).
    pub fn save_jobs(&self, jobs: &[Job]) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM jobs", [])?;
        {
            let mut stmt =
                tx.prepare("INSERT INTO jobs (id, position, data) VALUES (?1, ?2, ?3)")?;
            for (pos, job) in jobs.iter().enumerate() {
                stmt.execute(params![
                    job.id as i64,
                    pos as i64,
                    serde_json::to_string(job)?
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Aktualisiert einen Eintrag. Unbekannte (schon entfernte) werden nicht angelegt.
    pub fn update_job(&self, job: &Job) -> Result<()> {
        self.conn()
            .prepare_cached("UPDATE jobs SET data = ?2 WHERE id = ?1")?
            .execute(params![job.id as i64, serde_json::to_string(job)?])?;
        Ok(())
    }

    /// Lädt die Warteschlange in gespeicherter Reihenfolge. Unlesbare Einträge bleiben in einer
    /// eigenen Tabelle erhalten; ihre Zahl kommt mit zurück. Kann eine spätere Version sie wieder
    /// lesen, stehen sie am Ende der Liste.
    pub fn load_jobs(&self) -> Result<(Vec<Job>, usize)> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let rows = |sql: &str| -> Result<Vec<(i64, String)>> {
            let mut stmt = tx.prepare(sql)?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<std::result::Result<_, _>>()?)
        };
        let mut jobs: Vec<Job> = Vec::new();
        let mut unreadable = Vec::new();
        for (id, data) in rows("SELECT id, data FROM jobs ORDER BY position")? {
            match serde_json::from_str(&data) {
                Ok(job) => jobs.push(job),
                Err(e) => {
                    tracing::warn!("Gespeicherter Eintrag {id} unlesbar, aufgehoben: {e}");
                    unreadable.push((id, data));
                }
            }
        }
        let mut next = jobs.iter().map(|j| j.id + 1).max().unwrap_or(1);
        for (id, data) in rows("SELECT id, data FROM unreadable_jobs ORDER BY id")? {
            if let Ok(mut job) = serde_json::from_str::<Job>(&data) {
                job.id = next;
                next += 1;
                tx.execute("DELETE FROM unreadable_jobs WHERE id = ?1", [id])?;
                tx.execute("DELETE FROM jobs WHERE id = ?1", [job.id as i64])?;
                tx.execute(
                    "INSERT INTO jobs (id, position, data) VALUES (?1, ?1 + 1000000, ?2)",
                    params![job.id as i64, serde_json::to_string(&job)?],
                )?;
                jobs.push(job);
            }
        }
        recover::set_aside(&tx, &unreadable)?;
        tx.commit()?;
        Ok((jobs, unreadable.len()))
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(match raw {
            Some(s) => serde_json::from_str(&s).ok(),
            None => None,
        })
    }

    /// Wie [`Store::setting`], aber ein unlesbares Feld kostet nur sich selbst. Liefert auch die
    /// Namen dieser Felder; der ursprüngliche Stand bleibt dann unter `<key>.unlesbar` erhalten.
    pub fn setting_lenient<T>(&self, key: &str) -> Result<(Option<T>, Vec<String>)>
    where
        T: Default + Serialize + DeserializeOwned,
    {
        let raw: Option<String> = self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(raw) = raw else {
            return Ok((None, vec![]));
        };
        let stored = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
        let (value, lost) = recover::lenient(stored);
        if !lost.is_empty() {
            tracing::warn!("Einstellungen unlesbar, Standard gilt: {}", lost.join(", "));
            self.conn().execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![format!("{key}.unlesbar"), raw],
            )?;
        }
        Ok((Some(value), lost))
    }

    /// Merkt einen abgeschlossenen Download.
    pub fn record_download(&self, item: &MediaItem, file: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO history (item_id, title, file, finished_at, topic, sender, page_url)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(item_id) DO UPDATE SET title = excluded.title, file = excluded.file,
             finished_at = excluded.finished_at, topic = excluded.topic,
             sender = excluded.sender, page_url = excluded.page_url",
            params![
                item.id,
                item.title,
                file,
                Utc::now().naive_utc().to_string(),
                item.topic,
                item.sender,
                item.page_url
            ],
        )?;
        Ok(())
    }

    /// Alle bereits heruntergeladenen Sendungen: ID → Speicherort beim Download.
    pub fn downloaded_files(&self) -> Result<HashMap<String, PathBuf>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT item_id, file FROM history")?;
        let files = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?.into())))?
            .collect::<std::result::Result<_, _>>()?;
        Ok(files)
    }

    /// Alle abgeschlossenen Downloads, neueste zuerst.
    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT item_id, title, file, finished_at, topic, sender, page_url
             FROM history ORDER BY finished_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let ts: String = r.get(3)?;
            Ok(HistoryEntry {
                item_id: r.get(0)?,
                title: r.get(1)?,
                file: r.get(2)?,
                finished_at: NaiveDateTime::parse_from_str(&ts, "%Y-%m-%d %H:%M:%S%.f")
                    .map_or(0, |t| t.and_utc().timestamp_millis()),
                topic: r.get(4)?,
                sender: r.get(5)?,
                page_url: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn forget_download(&self, item_id: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM history WHERE item_id = ?1", [item_id])?;
        Ok(())
    }

    /// Merkt eine Suche oder URL (`kind` = `query` | `url`), höchstens `keep` je Art.
    pub fn remember(&self, kind: &str, value: &str, keep: usize) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO recent (kind, value, used_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(kind, value) DO UPDATE SET used_at = excluded.used_at",
            params![kind, value, Utc::now().naive_utc().to_string()],
        )?;
        conn.execute(
            "DELETE FROM recent WHERE kind = ?1 AND value NOT IN
             (SELECT value FROM recent WHERE kind = ?1 ORDER BY used_at DESC LIMIT ?2)",
            params![kind, keep as i64],
        )?;
        Ok(())
    }

    pub fn recent(&self, kind: &str) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt =
            conn.prepare("SELECT value FROM recent WHERE kind = ?1 ORDER BY used_at DESC")?;
        let values = stmt
            .query_map([kind], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        Ok(values)
    }
}

impl JobStore for Store {
    fn save(&self, jobs: &[Job]) {
        if let Err(e) = self.save_jobs(jobs) {
            tracing::error!("Warteschlange nicht gespeichert: {e}");
        }
    }

    fn update(&self, job: &Job) {
        if let Err(e) = self.update_job(job) {
            tracing::error!("Eintrag {} nicht gespeichert: {e}", job.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oerr_core::{
        EpisodeInfo, MediaItem, Provider, Quality, StreamFormat, Variant, VariantKind,
    };
    use oerr_downloader::{JobSpec, JobState};

    fn job(id: u64, state: JobState) -> Job {
        let mut job = Job::new(
            id,
            JobSpec {
                item: MediaItem {
                    id: format!("zdf:{id}"),
                    provider: Provider::Zdf,
                    sender: "ZDF".into(),
                    topic: "Serie".into(),
                    title: "Titel".into(),
                    episode_title: None,
                    is_series: true,
                    episode: EpisodeInfo::default(),
                    description: String::new(),
                    page_url: String::new(),
                    broadcast: None,
                    duration_secs: Some(60),
                    available_until: None,
                    variants: vec![],
                    subtitles: vec![],
                    is_trailer: false,
                    meta: Default::default(),
                    restriction: None,
                },
                variant: Variant {
                    language: "deu".into(),
                    kind: VariantKind::Normal,
                    quality: Quality::Hd,
                    height: Some(720),
                    url: "https://x/v.mp4".into(),
                    format: StreamFormat::Mp4,
                },
                target: format!("/tmp/{id}.mp4").into(),
                subtitle: None,
                max_height: None,
                convert: None,
                want_subtitle: false,
                new_dirs: vec![],
            },
        );
        job.state = state;
        job
    }

    #[test]
    fn jobs_roundtrip_in_order() {
        let s = Store::in_memory().unwrap();
        let jobs = vec![
            job(3, JobState::Queued),
            job(
                1,
                JobState::Failed {
                    error: oerr_downloader::DownloadError::Http(404),
                },
            ),
            job(2, JobState::Completed),
        ];
        s.save_jobs(&jobs).unwrap();
        assert_eq!(s.load_jobs().unwrap(), (jobs.clone(), 0));
        s.save_jobs(&jobs[..1]).unwrap();
        assert_eq!(s.load_jobs().unwrap().0.len(), 1);
    }

    #[test]
    fn unreadable_jobs_are_kept_and_come_back() {
        let s = Store::in_memory().unwrap();
        s.save_jobs(&[job(1, JobState::Queued), job(2, JobState::Queued)])
            .unwrap();
        let good = serde_json::to_string(&job(1, JobState::Paused)).unwrap();
        s.conn()
            .execute("UPDATE jobs SET data = '{\"id\":1}' WHERE id = 1", [])
            .unwrap();
        let (jobs, lost) = s.load_jobs().unwrap();
        assert_eq!((jobs.len(), lost), (1, 1));
        // Das übliche Speichern ersetzt die ganze Liste.
        s.save_jobs(&jobs).unwrap();
        assert_eq!(s.load_jobs().unwrap().1, 0, "nur einmal melden");
        // Eine spätere Version kann den Eintrag wieder lesen.
        s.conn()
            .execute("UPDATE unreadable_jobs SET data = ?1", [good])
            .unwrap();
        for _ in 0..2 {
            let (jobs, _) = s.load_jobs().unwrap();
            let ids: Vec<_> = jobs.iter().map(|j| j.id).collect();
            assert_eq!(ids, [2, 3]);
            assert_eq!(jobs[1].spec.item.id, "zdf:1");
        }
    }

    #[test]
    fn settings_and_history() {
        let s = Store::in_memory().unwrap();
        assert_eq!(s.setting::<u32>("parallel").unwrap(), None);
        s.set_setting("parallel", &4u32).unwrap();
        s.set_setting("parallel", &5u32).unwrap();
        assert_eq!(s.setting::<u32>("parallel").unwrap(), Some(5));

        let item = job(1, JobState::Queued).spec.item;
        s.record_download(&item, "/v/a.mp4").unwrap();
        s.record_download(&item, "/v/a2.mp4").unwrap();
        let files = s.downloaded_files().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files["zdf:1"], PathBuf::from("/v/a2.mp4"));
        let entry = s.history().unwrap().remove(0);
        assert_eq!((&*entry.file, &*entry.topic), ("/v/a2.mp4", "Serie"));
        let age = Utc::now().timestamp_millis() - entry.finished_at;
        assert!((0..60_000).contains(&age), "{age}");
        s.forget_download("zdf:1").unwrap();
        assert!(s.downloaded_files().unwrap().is_empty());
    }

    #[test]
    fn history_from_older_versions_is_kept() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE history (item_id TEXT PRIMARY KEY, title TEXT NOT NULL,
             file TEXT NOT NULL, finished_at TEXT NOT NULL);
             INSERT INTO history VALUES ('a', 'Alt', '/v/a.mp4', '2026-01-02 03:04:05.123456');",
        )
        .unwrap();
        let s = Store::init(conn).unwrap();
        let old = s.history().unwrap().remove(0);
        assert_eq!((&*old.title, &*old.page_url), ("Alt", ""));
        assert_eq!(old.finished_at, 1_767_323_045_123);
        s.record_download(&job(1, JobState::Queued).spec.item, "/v/b.mp4")
            .unwrap();
        assert_eq!(s.history().unwrap().len(), 2);
    }

    #[test]
    fn recent_values_are_capped() {
        let s = Store::in_memory().unwrap();
        for q in ["a", "b", "c", "b"] {
            s.remember("query", q, 2).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(s.recent("query").unwrap(), vec!["b", "c"]);
        assert!(s.recent("url").unwrap().is_empty());
    }

    #[test]
    fn file_database_survives_reopen() {
        let path = std::env::temp_dir().join(format!("oerr-store-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let s = Store::open(&path).unwrap();
            s.save_jobs(&[job(7, JobState::Running)]).unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.load_jobs().unwrap().0[0].id, 7);
        let _ = std::fs::remove_file(&path);
    }
}
