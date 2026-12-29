//! Dates of the Gregorian calendar in UTC, counted from 1970-01-01, and elapsed time in
//! words. No system tells the time zone in the same way, so the screen shows "3 h ago"
//! instead of an hour that could be wrong.
use crate::i18n::{message, tr};

fn now() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

/// The time since `seconds` (from 1970), or the date after a month.
pub fn ago(seconds: u64) -> String {
    elapsed(now().saturating_sub(seconds)).unwrap_or_else(|| date(seconds / 86400))
}

fn elapsed(seconds: u64) -> Option<String> {
    let (n, text) = match seconds {
        0..60 => return Some(tr("Just now").into()),
        60..3600 => (seconds / 60, "{n} min ago"),
        3600..86400 => (seconds / 3600, "{n} h ago"),
        86400..172_800 => return Some(tr("Yesterday").into()),
        172_800..2_592_000 => (seconds / 86400, "{n} days ago"),
        _ => return None,
    };
    Some(message(tr(text), "n", &n.to_string()))
}

pub fn today() -> String {
    date(now() / 86400)
}

/// Year, month and day, as in `2000-02-29`.
pub fn date(days: u64) -> String {
    let z = days + 719468;
    let era = z / 146097;
    let d = z % 146097;
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let ordinal = d - (365 * y + y / 4 - y / 100);
    let m = (5 * ordinal + 2) / 153;
    let date = ordinal - (153 * m + 2) / 5 + 1;
    let month = (m + 2) % 12 + 1;
    let year = era * 400 + y + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{date:02}")
}

#[test]
fn known_dates() {
    assert_eq!(date(0), "1970-01-01");
    assert_eq!(date(11016), "2000-02-29");
    let said = |seconds| elapsed(seconds).unwrap_or_default();
    assert_eq!(said(59), "Just now");
    assert_eq!(said(3599), "59 min ago");
    assert_eq!(said(86399), "23 h ago");
    assert_eq!(said(86400), "Yesterday");
    assert_eq!(said(200_000), "2 days ago");
    assert_eq!(elapsed(2_592_000), None);
}
