//! Gemeinsame Grenzen aller Downloads: Datenrate und freier Speicherplatz.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::time::Instant;

use crate::error::Result;

/// So viel bleibt auf dem Datenträger immer frei.
pub(crate) const RESERVE: u64 = 200 * 1024 * 1024;

/// Obergrenze der Datenrate für alle Downloads zusammen.
#[derive(Default)]
pub struct Limiter(Mutex<LimitState>);

#[derive(Default)]
struct LimitState {
    /// Bytes/s, `None` = unbegrenzt.
    rate: Option<u64>,
    /// Anteile von ffmpeg und yt-dlp, die sich selbst bremsen.
    reserved: u64,
    /// Ab dann darf der nächste Abschnitt kommen.
    next: Option<Instant>,
}

impl Limiter {
    fn lock(&self) -> MutexGuard<'_, LimitState> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set_rate(&self, rate: Option<u64>) {
        self.lock().rate = rate.filter(|r| *r > 0);
    }

    /// Wartet, bis `bytes` weitere Bytes ins Limit passen. Wer viel holt, wartet entsprechend
    /// länger; so teilen sich mehrere Downloads die Rate von selbst.
    pub async fn take(&self, bytes: usize) {
        let until = {
            let mut s = self.lock();
            let Some(rate) = s.rate else { return };
            // Für den Rest bleibt immer etwas übrig, auch wenn alles vergeben ist.
            let left = rate.saturating_sub(s.reserved).max(rate / 10).max(1);
            let start = s.next.unwrap_or_else(Instant::now).max(Instant::now());
            s.next = Some(start + Duration::from_secs_f64(bytes as f64 / left as f64));
            start
        };
        tokio::time::sleep_until(until).await;
    }

    /// Fester Anteil für ein fremdes Programm, bei `parallel` gleichzeitigen Downloads.
    pub fn reserve(self: &Arc<Self>, parallel: usize) -> Option<Share> {
        let mut s = self.lock();
        let rate = (s.rate? / parallel.max(1) as u64).max(1);
        s.reserved += rate;
        Some(Share {
            limiter: self.clone(),
            rate,
        })
    }
}

/// Vergebener Anteil; wird beim Verwerfen wieder frei.
pub struct Share {
    limiter: Arc<Limiter>,
    /// Bytes/s.
    pub rate: u64,
}

impl Drop for Share {
    fn drop(&mut self) {
        let mut s = self.limiter.lock();
        s.reserved = s.reserved.saturating_sub(self.rate);
    }
}

/// Prüft, ob eine Datei dieser Größe noch Platz hat.
pub type SpaceFn = Arc<dyn Fn(u64) -> Result<()> + Send + Sync>;

/// Was ein einzelner Download beachten muss.
#[derive(Clone)]
pub struct Budget {
    pub limiter: Arc<Limiter>,
    pub space: SpaceFn,
    /// Zahl der Downloads, die sich die Rate teilen; bestimmt den Anteil fremder Programme.
    pub parallel: usize,
}

impl Budget {
    /// Fester Anteil für ein Programm, das sich selbst bremst.
    pub fn share(&self) -> Option<Share> {
        self.limiter.reserve(self.parallel)
    }
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            limiter: Arc::default(),
            space: Arc::new(|_| Ok(())),
            parallel: 1,
        }
    }
}

/// Freier Platz dort, wo `path` liegt oder angelegt würde.
pub fn free_space(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.exists())?;
    fs4::available_space(existing).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn shares_the_rate() {
        let l = Arc::new(Limiter::default());
        let start = Instant::now();
        l.take(1_000_000_000).await;
        assert!(start.elapsed() < Duration::from_millis(50), "unbegrenzt");

        l.set_rate(Some(1_000_000));
        let load = async |n: usize| {
            for _ in 0..n {
                l.take(10_000).await;
            }
        };
        tokio::join!(load(20), load(20));
        let took = start.elapsed().as_secs_f64();
        assert!((0.35..0.8).contains(&took), "400 kB bei 1 MB/s: {took} s");

        let share = l.reserve(4).unwrap();
        assert_eq!((share.rate, l.lock().reserved), (250_000, 250_000));
        drop(share);
        assert_eq!(l.lock().reserved, 0);
        l.set_rate(Some(0));
        assert!(l.reserve(1).is_none());
    }

    #[test]
    fn finds_free_space_for_new_folders() {
        let dir = std::env::temp_dir().join("oerr-gibt-es-nicht/a/b.mp4");
        assert!(free_space(&dir).unwrap() > 0);
    }
}
