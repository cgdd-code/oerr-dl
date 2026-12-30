//! Zeitfenster fürs Laden: außerhalb pausieren die Downloads oder laufen langsamer.
//! Gilt nach der Uhr des Rechners. Umcodierungen laufen unabhängig davon.

use chrono::{DateTime, Duration, Local, NaiveTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

/// Tägliches Zeitfenster in Minuten seit Mitternacht; darf über Mitternacht gehen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub from: u32,
    pub to: u32,
    /// Bytes/s außerhalb des Fensters; `None` lädt dann gar nicht.
    pub outside_rate: Option<u64>,
}

const DAY: u32 = 24 * 60;

impl Schedule {
    /// Liegt die Uhrzeit im Fenster? Gleiche Zeiten bedeuten den ganzen Tag.
    fn contains(&self, minute: u32) -> bool {
        let (from, to) = (self.from % DAY, self.to % DAY);
        if from <= to {
            from == to || (from..to).contains(&minute)
        } else {
            minute >= from || minute < to
        }
    }

    pub fn is_open(&self, now: DateTime<Local>) -> bool {
        self.contains(now.hour() * 60 + now.minute())
    }

    /// Nächster Beginn des Fensters als Unixzeit in ms.
    pub fn opens_at(&self, now: DateTime<Local>) -> u64 {
        next(now, self.from)
    }
}

/// Nächster Zeitpunkt mit dieser Uhrzeit. Gibt es sie wegen der Zeitumstellung nicht, eine Stunde
/// später.
fn next(now: DateTime<Local>, minute: u32) -> u64 {
    let minute = minute % DAY;
    let time = NaiveTime::from_hms_opt(minute / 60, minute % 60, 0).unwrap_or_default();
    let at = |days| {
        let t = (now.date_naive() + Duration::days(days)).and_time(time);
        let found = Local.from_local_datetime(&t).earliest();
        found.or_else(|| {
            Local
                .from_local_datetime(&(t + Duration::hours(1)))
                .earliest()
        })
    };
    let found = [at(0), at(1)].into_iter().flatten().find(|t| *t > now);
    found.map_or(0, |t| u64::try_from(t.timestamp_millis()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(from: u32, to: u32) -> Schedule {
        Schedule {
            from: from * 60,
            to: to * 60,
            outside_rate: None,
        }
    }

    #[test]
    fn may_span_midnight() {
        let night = window(22, 6);
        for (hour, open) in [(21, false), (22, true), (0, true), (5, true), (6, false)] {
            assert_eq!(night.contains(hour * 60), open, "{hour} Uhr");
        }
        let day = window(8, 12);
        assert!(day.contains(8 * 60) && !day.contains(12 * 60) && !day.contains(0));
        assert!(window(5, 5).contains(0), "gleiche Zeiten: immer");
    }

    #[test]
    fn opens_today_or_tomorrow() {
        let at = |h| Local.with_ymd_and_hms(2026, 12, 29, h, 30, 0).unwrap();
        let day = |d| {
            let t = Local.with_ymd_and_hms(2026, 12, d, 22, 0, 0).unwrap();
            t.timestamp_millis() as u64
        };
        assert_eq!(window(22, 6).opens_at(at(10)), day(29));
        assert_eq!(window(22, 6).opens_at(at(23)), day(30));
    }
}
