//! Fertige Dateien an ihren Platz bringen, ohne vorhandene zu überschreiben.

use std::collections::HashSet;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Vergleichsschlüssel eines Ziels: ohne Endung (umcodierte Dateien heißen gleich, enden aber auf
/// `.mkv`) und ohne Groß-/Kleinschreibung (macOS und Windows unterscheiden sie nicht).
pub fn path_key(target: &Path) -> String {
    target.with_extension("").to_string_lossy().to_lowercase()
}

/// Liefert die Schlüssel der Ziele aller anderen Einträge (beim Umbenennen frisch abgefragt).
pub(crate) type TakenFn = Arc<dyn Fn() -> HashSet<String> + Send + Sync>;

/// Erster freier Name „Titel (2)“, „Titel (3)“, …
pub(crate) fn free_target(target: &Path, taken: &HashSet<String>) -> PathBuf {
    let stem = target.file_stem().unwrap_or_default().to_string_lossy();
    let ext = target.extension().unwrap_or_default().to_string_lossy();
    (2u32..)
        .map(|n| target.with_file_name(format!("{stem} ({n}).{ext}")))
        .find(|p| {
            !taken.contains(&path_key(p))
                && !["mp4", "mkv"].iter().any(|e| p.with_extension(e).exists())
        })
        .expect("unendlicher Iterator")
}

/// Benennt `part` in `target` um. Liegt dort schon eine Datei, bekommt die neue eine Nummer.
pub(crate) fn place(part: &Path, target: &Path, taken: &TakenFn) -> io::Result<PathBuf> {
    let mut candidate = target.to_path_buf();
    loop {
        // Den Namen erst belegen: `rename` würde eine vorhandene Datei stillschweigend ersetzen.
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate);
        match created {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                // Leere Dateien sind Reste eines Absturzes an genau dieser Stelle.
                let empty =
                    std::fs::metadata(&candidate).is_ok_and(|m| m.is_file() && m.len() == 0);
                if !empty {
                    candidate = free_target(target, &taken());
                    continue;
                }
            }
            Err(e) => return Err(e),
        }
        if let Err(e) = std::fs::rename(part, &candidate) {
            let _ = std::fs::remove_file(&candidate);
            return Err(e);
        }
        return Ok(candidate);
    }
}
