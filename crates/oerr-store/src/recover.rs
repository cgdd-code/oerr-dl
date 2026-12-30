//! Sicherungen der Datenbank, Wiederherstellung nach Beschädigung und nachsichtiges Lesen gespeicherter Werte.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use rusqlite::{Connection, ErrorCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Result, Store, StoreError};

/// So viele Sicherungen bleiben erhalten, höchstens eine je Tag.
const KEEP: usize = 3;
const BACKUP_EVERY: Duration = Duration::from_secs(20 * 3600);

/// Was beim Öffnen mit der Datenbank geschah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    Intact,
    /// Die Datenbank war beschädigt und liegt jetzt unter `damaged`. `restored` sagt, ob es eine
    /// brauchbare Sicherung gab.
    Recovered {
        damaged: PathBuf,
        restored: bool,
    },
}

/// Öffnet die Datenbank. Eine beschädigte wird beiseitegelegt und durch die neueste lesbare
/// Sicherung oder eine leere ersetzt. Andere Fehler (Rechte, voller Datenträger) bleiben Fehler:
/// Dann ist die Datei vermutlich in Ordnung.
pub fn open_or_recover(path: &Path) -> Result<(Store, Opened)> {
    let first = match open_checked(path) {
        Ok(store) => return Ok((store, Opened::Intact)),
        Err(e) if is_corrupt(&e) => e,
        Err(e) => return Err(e),
    };
    tracing::error!("Datenbank beschädigt: {first}");
    let damaged = free_name(path)?;
    std::fs::rename(path, &damaged)?;
    for suffix in ["-wal", "-shm"] {
        let side = with_suffix(path, suffix);
        if side.exists() {
            std::fs::rename(&side, with_suffix(&damaged, suffix))?;
        }
    }
    for backup in backups(path) {
        std::fs::copy(&backup, path)?;
        match open_checked(path) {
            Ok(store) => {
                tracing::warn!("Sicherung {backup:?} wiederhergestellt");
                return Ok((
                    store,
                    Opened::Recovered {
                        damaged,
                        restored: true,
                    },
                ));
            }
            Err(e) => tracing::warn!("Sicherung {backup:?} unbrauchbar: {e}"),
        }
        for file in [
            path.to_path_buf(),
            with_suffix(path, "-wal"),
            with_suffix(path, "-shm"),
        ] {
            if file.exists() {
                std::fs::remove_file(file)?;
            }
        }
    }
    let store = open_checked(path)?;
    Ok((
        store,
        Opened::Recovered {
            damaged,
            restored: false,
        },
    ))
}

fn open_checked(path: &Path) -> Result<Store> {
    let store = Store::open(path)?;
    let state: String = store
        .conn()
        .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if state != "ok" {
        return Err(StoreError::Corrupt(state));
    }
    Ok(store)
}

fn is_corrupt(e: &StoreError) -> bool {
    match e {
        StoreError::Corrupt(_) => true,
        StoreError::Db(e) => matches!(
            e.sqlite_error_code(),
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        ),
        _ => false,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn free_name(path: &Path) -> Result<PathBuf> {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    (1..100)
        .map(|n| path.with_extension(format!("defekt-{stamp}-{n}.db")))
        .find(|p| !p.exists())
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::AlreadyExists).into())
}

/// Sicherungen neben der Datenbank, neueste zuerst.
fn backups(path: &Path) -> Vec<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let prefix = format!("{stem}.sicherung-");
    let mut found: Vec<PathBuf> = std::fs::read_dir(path.parent().unwrap_or(Path::new(".")))
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with(&prefix) && name.ends_with(".db")
        })
        .collect();
    // Der Zeitstempel im Namen sortiert sich selbst.
    found.sort_unstable_by(|a, b| b.cmp(a));
    found
}

/// Legt eine Sicherung an, wenn die letzte älter als ein Tag ist, und löscht überzählige.
pub fn back_up(store: &Store, path: &Path) -> Result<()> {
    let existing = backups(path);
    let recent = existing.first().is_some_and(|p| {
        let age = std::fs::metadata(p).and_then(|m| m.modified());
        age.is_ok_and(|t| t.elapsed().is_ok_and(|age| age < BACKUP_EVERY))
    });
    if recent {
        return Ok(());
    }
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let target = path.with_extension(format!("sicherung-{stamp}.db"));
    // Erst unter anderem Namen schreiben: Eine halbe Datei darf nie als Sicherung gelten.
    let part = path.with_extension("sicherung.part");
    let _ = std::fs::remove_file(&part);
    store
        .conn()
        .execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
    std::fs::rename(&part, &target)?;
    for old in backups(path).into_iter().skip(KEEP) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// Liest `stored` Feld für Feld über die Standardwerte. Liefert auch die Namen der Felder, die
/// nicht mehr passten und deshalb auf dem Standard stehen.
pub(crate) fn lenient<T>(stored: Value) -> (T, Vec<String>)
where
    T: Default + Serialize + DeserializeOwned,
{
    if let Ok(value) = serde_json::from_value(stored.clone()) {
        return (value, vec![]);
    }
    let mut lost = Vec::new();
    let mut root = serde_json::to_value(T::default()).unwrap_or_default();
    merge::<T>(&mut root, "", stored, &mut lost);
    (serde_json::from_value(root).unwrap_or_default(), lost)
}

/// Setzt `value` an der Stelle `at` (JSON-Zeiger) ein; passt es nicht als Ganzes, dann je Feld.
fn merge<T: DeserializeOwned>(root: &mut Value, at: &str, value: Value, lost: &mut Vec<String>) {
    let Some(slot) = root.pointer_mut(at) else {
        return; // Dieses Feld gibt es nicht mehr.
    };
    let before = std::mem::replace(slot, value.clone());
    if serde_json::from_value::<T>(root.clone()).is_ok() {
        return;
    }
    let fields = match (&before, value) {
        (Value::Object(_), Value::Object(fields)) => Some(fields),
        _ => None,
    };
    if let Some(slot) = root.pointer_mut(at) {
        *slot = before;
    }
    match fields {
        Some(fields) => {
            for (key, value) in fields {
                let key = key.replace('~', "~0").replace('/', "~1");
                merge::<T>(root, &format!("{at}/{key}"), value, lost);
            }
        }
        None => lost.push(at.trim_start_matches('/').replace('/', ".")),
    }
}

/// Verschiebt unlesbare Einträge der Warteschlange, damit das nächste Speichern sie nicht löscht.
pub(crate) fn set_aside(conn: &Connection, rows: &[(i64, String)]) -> Result<()> {
    for (id, data) in rows {
        conn.execute("INSERT INTO unreadable_jobs (data) VALUES (?1)", [data])?;
        conn.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use serde_json::json;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oerr-recover-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn damaged_database_is_replaced_by_the_backup() {
        let d = dir("restore");
        let db = d.join("oerr-dl.db");
        {
            let (s, opened) = open_or_recover(&db).unwrap();
            assert_eq!(opened, Opened::Intact);
            s.set_setting("x", &1).unwrap();
            back_up(&s, &db).unwrap();
            s.set_setting("x", &2).unwrap();
            back_up(&s, &db).unwrap();
            assert_eq!(backups(&db).len(), 1, "höchstens eine je Tag");
        }
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(with_suffix(&db, suffix));
        }
        std::fs::write(&db, vec![7u8; 8192]).unwrap();
        // Die neueste Sicherung ist ebenfalls kaputt, die ältere gilt.
        std::fs::write(d.join("oerr-dl.sicherung-29990101-000000.db"), b"Unsinn").unwrap();
        let (s, opened) = open_or_recover(&db).unwrap();
        let Opened::Recovered { damaged, restored } = opened else {
            panic!("nicht erkannt")
        };
        assert!(restored);
        assert_eq!(std::fs::read(damaged).unwrap(), vec![7u8; 8192]);
        assert_eq!(s.setting::<i32>("x").unwrap(), Some(1));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn without_backup_the_database_starts_empty() {
        let d = dir("empty");
        let db = d.join("oerr-dl.db");
        std::fs::write(&db, b"das ist keine Datenbank, sondern Text").unwrap();
        let (s, opened) = open_or_recover(&db).unwrap();
        assert!(matches!(
            opened,
            Opened::Recovered {
                restored: false,
                ..
            }
        ));
        s.set_setting("x", &1).unwrap();
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_folder_in_the_way_is_an_error_not_damage() {
        let d = dir("folder");
        assert!(open_or_recover(&d).is_err());
        assert!(d.is_dir(), "nichts verschoben");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_three_backups_are_kept() {
        let d = dir("keep");
        let db = d.join("oerr-dl.db");
        let s = Store::open(&db).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(48 * 3600);
        for n in 1..=4 {
            let p = d.join(format!("oerr-dl.sicherung-2020010{n}-000000.db"));
            std::fs::File::create(&p)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        back_up(&s, &db).unwrap();
        let kept = backups(&db);
        assert_eq!(kept.len(), KEEP);
        assert!(kept[2].to_string_lossy().contains("20200103"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Inner {
        a: u32,
        b: String,
    }

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    struct Outer {
        inner: Inner,
        list: Vec<u32>,
        name: Option<String>,
    }

    #[test]
    fn unreadable_fields_do_not_reset_the_others() {
        let stored = json!({
            "inner": { "a": "kaputt", "b": "bleibt" },
            "list": [1, 2], "name": "bleibt auch", "früher": true,
        });
        let (value, lost) = lenient::<Outer>(stored);
        assert_eq!(value.inner.b, "bleibt");
        assert_eq!(value.list, [1, 2]);
        assert_eq!(value.name.as_deref(), Some("bleibt auch"));
        assert_eq!(lost, ["inner.a"]);

        // Ein später dazugekommenes Pflichtfeld in einem inneren Typ.
        let (value, lost) = lenient::<Outer>(json!({ "inner": { "b": "x" }, "list": [3] }));
        assert_eq!((value.inner.b.as_str(), value.list), ("x", vec![3]));
        assert!(lost.is_empty());
        assert_eq!(lenient::<Outer>(json!("Unsinn")).0, Outer::default());
    }
}
