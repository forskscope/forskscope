//! F258: local-timestamp formatting, shared by every caller that needs
//! it — `jiff` in place of `chrono` (unmaintained, `RUSTSEC-2026-0543`,
//! no fixed version). `forskscope-commands`'s CLI report header and
//! `forskscope-ui`'s exported report both want the exact same "date,
//! time, UTC offset" format (RFC-092 §3 item 1); `listing.rs`, in this
//! crate, wants a file's modified time with no offset shown. Both live
//! here — the lowest crate every caller of either already depends on —
//! as one function per format, each taking the time zone as a parameter
//! so a test can pass a fixed one instead of the system's.

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// `"<date> <time> <±HH:MM>"`, e.g. `"2026-10-19 12:00 +09:00"` — the
/// CLI report's "Generated" line and the app's own exported report's
/// "generated at" line (RFC-092 §3 item 1) share this exact format.
pub fn format_local_with_offset(instant: Timestamp, zone: &TimeZone) -> String {
    instant
        .to_zoned_datetime(zone.clone())
        .strftime("%Y-%m-%d %H:%M %:z")
        .to_string()
}

/// `"<date> <time>"`, no offset shown — a file's modified time in a
/// directory listing. F258: this one shows no offset, unlike the format
/// above; changing that is out of this migration's scope.
pub fn format_local_no_offset(instant: Timestamp, zone: &TimeZone) -> String {
    instant
        .to_zoned_datetime(zone.clone())
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Fixed instants, one in January and one in July (daylight saving
    // time), recorded against `chrono` 0.4.45 before this migration
    // (`.git-exclude/review-request/232-evidence/01-chrono-baseline.log`,
    // not committed) — these are that same matrix, now asserted against
    // `jiff`.
    const JAN: Timestamp = Timestamp::constant(1_768_447_800, 0); // 2026-01-15T03:30:00Z
    const JUL: Timestamp = Timestamp::constant(1_784_086_200, 0); // 2026-07-15T03:30:00Z

    fn tz(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    #[test]
    fn with_offset_matches_the_chrono_baseline_in_every_recorded_zone() {
        assert_eq!(
            format_local_with_offset(JAN, &tz("Asia/Tokyo")),
            "2026-01-15 12:30 +09:00"
        );
        assert_eq!(
            format_local_with_offset(JUL, &tz("Asia/Tokyo")),
            "2026-07-15 12:30 +09:00"
        );
        assert_eq!(
            format_local_with_offset(JAN, &tz("America/New_York")),
            "2026-01-14 22:30 -05:00"
        );
        assert_eq!(
            format_local_with_offset(JUL, &tz("America/New_York")),
            "2026-07-14 23:30 -04:00"
        );
        assert_eq!(
            format_local_with_offset(JAN, &tz("Europe/London")),
            "2026-01-15 03:30 +00:00"
        );
        assert_eq!(
            format_local_with_offset(JUL, &tz("Europe/London")),
            "2026-07-15 04:30 +01:00"
        );
    }

    #[test]
    fn no_offset_matches_the_chrono_baseline_in_every_recorded_zone() {
        assert_eq!(
            format_local_no_offset(JAN, &tz("Asia/Tokyo")),
            "2026-01-15 12:30:00"
        );
        assert_eq!(
            format_local_no_offset(JUL, &tz("Asia/Tokyo")),
            "2026-07-15 12:30:00"
        );
        assert_eq!(
            format_local_no_offset(JAN, &tz("America/New_York")),
            "2026-01-14 22:30:00"
        );
        assert_eq!(
            format_local_no_offset(JUL, &tz("America/New_York")),
            "2026-07-14 23:30:00"
        );
        assert_eq!(
            format_local_no_offset(JAN, &tz("Europe/London")),
            "2026-01-15 03:30:00"
        );
        assert_eq!(
            format_local_no_offset(JUL, &tz("Europe/London")),
            "2026-07-15 04:30:00"
        );
    }

    #[test]
    fn the_system_zone_resolves_a_tz_override_to_the_right_offset() {
        // The same resolution path `TimeZone::system()` uses
        // (`tz::system::get`), parameterised so this test doesn't need to
        // mutate the real process environment.
        let tz = TimeZone::try_system_with_tz_env(Some(b"Asia/Tokyo")).unwrap();
        assert_eq!(tz.to_offset(JAN).seconds(), 9 * 3600);
    }

    #[test]
    fn the_system_zone_resolves_on_this_machine() {
        // Not a fixed-zone assertion (CI's own zone, unlike the test
        // above, isn't known ahead of time) — only that resolution
        // itself succeeds, i.e. doesn't silently land on `Etc/Unknown`.
        let zone =
            TimeZone::try_system().expect("this machine's own system time zone must resolve");
        assert_ne!(
            zone.to_offset(JAN).seconds(),
            0,
            "a zero offset here could be a genuine UTC system, or it could be \
             TimeZone::unknown()'s own silent UTC fallback - try_system() \
             returning Ok at all is this test's real assertion; see this \
             module's own doc comment on TimeZone::system()'s fallback for \
             what to do if that ever needs to be told apart"
        );
    }

    #[test]
    fn falsify_utc_does_not_pass_for_tokyo() {
        let wrong = format_local_with_offset(JAN, &TimeZone::UTC);
        assert_ne!(wrong, "2026-01-15 12:30 +09:00");
        assert_eq!(wrong, "2026-01-15 03:30 +00:00");
    }
}
