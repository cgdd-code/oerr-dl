//! Freigabezeiten für jugendgeschützte Sendungen: ab 16 von 22 bis 6 Uhr, ab 18 von 23 bis 6 Uhr
//! deutscher Zeit. Maßgeblich bleibt die Meldung des Senders; die Zeiten sagen nur, wann sich
//! ein Versuch lohnt.

use chrono::{DateTime, Duration, TimeZone, Timelike, Utc};
use chrono_tz::Europe::Berlin;

/// Ab diesem Alter sperren die Mediatheken tagsüber.
pub const MIN_AGE: u32 = 16;
const END_HOUR: u32 = 6;

fn start_hour(age: u32) -> u32 {
    if age >= 18 { 23 } else { 22 }
}

/// Liegt der Zeitpunkt in der Freigabezeit?
pub fn is_open(age: u32, now: DateTime<Utc>) -> bool {
    let hour = now.with_timezone(&Berlin).hour();
    hour >= start_hour(age) || hour < END_HOUR
}

/// Nächster Zeitpunkt in der Freigabezeit (`now`, wenn sie schon läuft).
pub fn release(age: u32, now: DateTime<Utc>) -> DateTime<Utc> {
    if is_open(age, now) {
        return now;
    }
    // Außerhalb der Freigabezeit liegt der Beginn immer am selben Tag. 22 und 23 Uhr gibt es auch
    // bei der Zeitumstellung genau einmal.
    let local = now.with_timezone(&Berlin).date_naive();
    local
        .and_hms_opt(start_hour(age), 0, 0)
        .and_then(|t| Berlin.from_local_datetime(&t).single())
        .map_or(now + Duration::hours(1), |t| t.with_timezone(&Utc))
}

/// Wie [`release`], mit Unixzeit in Millisekunden.
pub fn release_ms(age: u32, now: u64) -> u64 {
    i64::try_from(now)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
        .and_then(|t| u64::try_from(release(age, t).timestamp_millis()).ok())
        .unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn waits_until_evening() {
        // Winter: UTC+1.
        assert_eq!(
            release(16, at("2026-12-29T10:00:00Z")),
            at("2026-12-29T21:00:00Z")
        );
        assert_eq!(
            release(18, at("2026-12-29T21:30:00Z")),
            at("2026-12-29T22:00:00Z")
        );
        // Sommer: UTC+2.
        assert_eq!(
            release(16, at("2026-07-01T10:00:00Z")),
            at("2026-07-01T20:00:00Z")
        );
        // Tag der Zeitumstellung.
        assert_eq!(
            release(16, at("2026-03-29T05:00:00Z")),
            at("2026-03-29T20:00:00Z")
        );
        assert_eq!(
            release(16, at("2026-10-25T06:00:00Z")),
            at("2026-10-25T21:00:00Z")
        );
    }

    #[test]
    fn open_at_night() {
        for t in ["2026-12-29T21:00:00Z", "2026-12-30T04:59:00Z"] {
            assert_eq!(release(16, at(t)), at(t));
        }
        assert!(!is_open(16, at("2026-12-30T05:00:00Z")), "6 Uhr");
        assert!(!is_open(18, at("2026-12-29T21:00:00Z")), "22 Uhr");
        assert_eq!(release_ms(16, 1_798_538_400_000) % 3_600_000, 0);
    }
}
