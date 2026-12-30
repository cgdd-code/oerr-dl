//! Fortschrittsmeldungen mit Drosselung und Ratenberechnung.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Fortschritt eines Downloads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Bereits geschriebene Bytes (inkl. fortgesetzter Teile).
    pub downloaded: u64,
    /// Gesamtgröße, falls bekannt.
    pub total: Option<u64>,
    /// Anteil 0.0–1.0, falls bestimmbar (bei HLS aus der Laufzeit).
    pub fraction: Option<f64>,
    /// Gleitende Datenrate in Bytes/s.
    pub bytes_per_sec: f64,
}

impl Progress {
    /// Geschätzte Restzeit in Sekunden.
    pub fn eta_secs(&self) -> Option<u64> {
        if self.bytes_per_sec <= 1.0 {
            return None;
        }
        let total = self.total.or_else(|| {
            self.fraction
                .filter(|f| *f > 0.01)
                .map(|f| (self.downloaded as f64 / f) as u64)
        })?;
        Some((total.saturating_sub(self.downloaded) as f64 / self.bytes_per_sec) as u64)
    }
}

pub type ProgressFn = Arc<dyn Fn(Progress) + Send + Sync>;

/// Drosselt Meldungen (Standard 250 ms) und berechnet eine geglättete Rate.
pub struct Reporter {
    callback: ProgressFn,
    interval: Duration,
    last_emit: Option<Instant>,
    last_bytes: u64,
    last_time: Instant,
    rate: f64,
}

impl Reporter {
    pub fn new(callback: ProgressFn) -> Self {
        Reporter {
            callback,
            interval: Duration::from_millis(250),
            last_emit: None,
            last_bytes: 0,
            last_time: Instant::now(),
            rate: 0.0,
        }
    }

    /// Meldet Fortschritt; `force` umgeht die Drosselung (z. B. am Ende).
    pub fn report(&mut self, mut p: Progress, force: bool) {
        let now = Instant::now();
        let due = self
            .last_emit
            .is_none_or(|t| now.duration_since(t) >= self.interval);
        if !due && !force {
            return;
        }
        let dt = now.duration_since(self.last_time).as_secs_f64();
        if dt > 0.0 && p.downloaded >= self.last_bytes && self.last_emit.is_some() {
            let current = (p.downloaded - self.last_bytes) as f64 / dt;
            self.rate = if self.rate == 0.0 {
                current
            } else {
                self.rate * 0.7 + current * 0.3
            };
        }
        self.last_bytes = p.downloaded;
        self.last_time = now;
        self.last_emit = Some(now);
        p.bytes_per_sec = self.rate;
        (self.callback)(p);
    }
}
