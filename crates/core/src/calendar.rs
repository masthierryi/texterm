//! Gregorian dates in UTC, counted from 1970-01-01.

pub fn today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    date(now.as_secs() / 86400)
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
}
