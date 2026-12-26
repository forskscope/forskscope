//! RFC-105 §5: `cargo xtask store-key-expiry` — fails once the
//! `microsoft-store` environment's Entra client secret
//! (`AZURE_AD_APPLICATION_SECRET`) is within 30 days of the date
//! `packaging/windows/store-credential-expiry.txt` records, in UTC.
//! `store-check.sh`'s own `expiry-warning` gives the earlier, softer
//! notice, from 60 days before — this is the hard gate.
//!
//! The date this compares "now" against is a function argument (`now`
//! below), not read from the clock inside this module, so a test can
//! inject one without waiting for a real date or faking the system
//! clock. The CLI entry point (`run_cli`) is the only place that reads
//! the real clock, and it does so as a day count since the Unix epoch —
//! UTC by construction, `TZ` plays no part in it — never as a calendar
//! date through a timezone-aware API. Tested under both `TZ=UTC` and
//! this machine's own zone (`testing.md`) to prove that choice actually
//! holds and does not quietly depend on `TZ` after all.

use std::fs;
use std::path::Path;
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

const EXPIRY_RELATIVE_PATH: &str = "packaging/windows/store-credential-expiry.txt";
const WARN_WINDOW_DAYS: i64 = 30;

/// Howard Hinnant's `days_from_civil` (public domain): the day count since
/// 1970-01-01 for a proleptic-Gregorian calendar date. No external crate
/// needed for one date subtraction (F140's dependency-conservatism).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (month + 9) % 12; // [0, 11]
    let doy = (153 * mp + 2) / 5 + day - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146097 + doe - 719468
}

fn parse_date(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.split('-').collect();
    let [y, m, d] = parts.as_slice() else {
        return None;
    };
    if y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

fn read_expiry_date(root: &Path) -> (std::path::PathBuf, String, i64) {
    let path = root.join(EXPIRY_RELATIVE_PATH);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let dates: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| {
            l.len() == 10
                && l.as_bytes()[4] == b'-'
                && l.as_bytes()[7] == b'-'
                && l.chars().all(|c| c.is_ascii_digit() || c == '-')
        })
        .collect();
    if dates.len() != 1 {
        eprintln!(
            "::error::{} has {} bare YYYY-MM-DD date line(s), not one",
            path.display(),
            dates.len()
        );
        process::exit(1);
    }
    let raw = dates[0].to_string();
    let Some(days) = parse_date(&raw) else {
        eprintln!(
            "::error::{} has '{raw}', which is not a valid calendar date",
            path.display()
        );
        process::exit(1);
    };
    (path, raw, days)
}

/// The pure check: `expiry`/`now` are both day counts since 1970-01-01,
/// UTC. `Ok` holds the success message, `Err` the failure message —
/// neither prints or exits, so a test can assert on the boundary itself
/// instead of only on `run`'s side effects.
fn check(raw: &str, path: &Path, expiry: i64, now: i64) -> Result<String, String> {
    let days_left = expiry - now;
    if days_left < WARN_WINDOW_DAYS {
        Err(format!(
            "the microsoft-store credential (AZURE_AD_APPLICATION_SECRET) expires {raw}, {days_left} day(s) from now (UTC) — within the {WARN_WINDOW_DAYS}-day window in {}. The owner adds a new key in Partner Center, sets the secret, and updates the date in a commit of its own",
            path.display()
        ))
    } else {
        Ok(format!(
            "store-key-expiry: {raw} is {days_left} day(s) away — outside the {WARN_WINDOW_DAYS}-day window"
        ))
    }
}

/// `now`: the day count since 1970-01-01, UTC, for "today".
pub fn run(root: &Path, now: i64) {
    let (path, raw, expiry) = read_expiry_date(root);
    match check(&raw, &path, expiry, now) {
        Ok(msg) => println!("{msg}"),
        Err(msg) => {
            eprintln!("::error::{msg}");
            process::exit(1);
        }
    }
}

fn today_utc_days() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is before the Unix epoch")
        .as_secs();
    (secs / 86_400) as i64
}

pub fn run_cli(root: &Path, now_override: Option<&str>) {
    let now = match now_override {
        Some(s) => parse_date(s).unwrap_or_else(|| {
            eprintln!("::error::'{s}' is not a valid YYYY-MM-DD date");
            process::exit(1);
        }),
        None => today_utc_days(),
    };
    run(root, now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_from_civil_matches_known_epoch_offsets() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1970, 1, 2), 1);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(2026, 12, 26), 20_813);
        assert_eq!(days_from_civil(2028, 12, 26), 21_544);
    }

    #[test]
    fn parse_date_rejects_malformed_input() {
        assert_eq!(
            parse_date("2026-12-26"),
            Some(days_from_civil(2026, 12, 26))
        );
        assert!(parse_date("2026-13-01").is_none());
        assert!(parse_date("2026-12-32").is_none());
        assert!(parse_date("26-12-26").is_none());
        assert!(parse_date("2026/12/26").is_none());
        assert!(parse_date("not-a-date").is_none());
    }

    fn with_expiry_file(contents: &str, f: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!(
            "store-key-expiry-test-{}-{}",
            process::id(),
            contents.len()
        ));
        let full = dir.join("packaging/windows");
        fs::create_dir_all(&full).unwrap();
        fs::write(full.join("store-credential-expiry.txt"), contents).unwrap();
        f(&dir);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn well_outside_the_window_passes() {
        with_expiry_file("2028-12-26\n", |root| {
            // 2026-12-26, far more than 30 days before 2028-12-26
            run(root, days_from_civil(2026, 12, 26));
        });
    }

    #[test]
    fn boundary_is_strictly_less_than_thirty_days() {
        let expiry = days_from_civil(2028, 12, 26);
        let p = Path::new("packaging/windows/store-credential-expiry.txt");
        assert!(check("2028-12-26", p, expiry, expiry - 29).is_err()); // 29 days left: fails
        assert!(check("2028-12-26", p, expiry, expiry - 30).is_ok()); // 30 days left: passes
        assert!(check("2028-12-26", p, expiry, expiry - 31).is_ok()); // 31 days left: passes
    }

    #[test]
    fn a_date_already_past_fails_the_window_check() {
        let expiry = days_from_civil(2020, 1, 1);
        let now = days_from_civil(2026, 12, 26);
        let p = Path::new("packaging/windows/store-credential-expiry.txt");
        let err = check("2020-01-01", p, expiry, now).unwrap_err();
        assert!(err.contains("expires 2020-01-01"));
    }

    #[test]
    fn the_message_names_the_fix() {
        let expiry = days_from_civil(2028, 12, 26);
        let p = Path::new("packaging/windows/store-credential-expiry.txt");
        let err = check("2028-12-26", p, expiry, expiry - 1).unwrap_err();
        assert!(err.contains("Partner Center"));
        assert!(err.contains("AZURE_AD_APPLICATION_SECRET"));
    }
}
