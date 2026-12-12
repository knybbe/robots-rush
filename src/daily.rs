//! Daily Board: deterministic UTC date seed, share string formatting and
//! localStorage best-score persistence (per-date and all-time).

use crate::platform;
use std::sync::atomic::{AtomicU32, Ordering};

pub const BEST_KEY: &str = "robots-rush-best-v1";
pub const DAILY_KEY_PREFIX: &str = "robots-rush-daily-";
pub const SHARE_URL: &str = "https://knybbe.github.io/robots-rush/";

static RUN_COUNTER: AtomicU32 = AtomicU32::new(1);

/// Convert Unix epoch seconds (UTC) to civil `(year, month, day)`.
/// Howard Hinnant's algorithm — exact for all proleptic Gregorian dates.
pub fn utc_date_from_epoch(secs: i64) -> (i32, u32, u32) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

pub fn today_utc_string() -> String {
    let secs = macroquad::miniquad::date::now().floor() as i64;
    let (y, m, d) = utc_date_from_epoch(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Validate a `YYYY-MM-DD` override string from `?daily=YYYY-MM-DD`.
pub fn parse_date_override(s: &str) -> Option<String> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    let d: u32 = s[8..10].parse().ok()?;
    if !(1970..=2999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Deterministic FNV-1a + Murmur3 finalizer hash of a UTC date string (`YYYY-MM-DD`).
pub fn date_seed(date: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in b"robots-rush-daily-v1:".iter().chain(date.as_bytes()) {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    mix32(h).max(1)
}

pub fn random_seed() -> u32 {
    let now_bits = macroquad::miniquad::date::now().to_bits();
    let n = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let raw = (now_bits as u32) ^ ((now_bits >> 32) as u32) ^ n.wrapping_mul(0x9E37_79B9);
    mix32(raw).max(1)
}

fn mix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h
}

pub fn share_text(date: &str, score: u32, board: u32) -> String {
    format!("Robots Rush Daily {date}: {score} pts, board {board} {SHARE_URL}")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScoreRecord {
    pub score: u32,
    pub board: u32,
}

impl ScoreRecord {
    fn parse(s: &str) -> Option<Self> {
        let mut parts = s.trim().split(',');
        let score = parts.next()?.trim().parse().ok()?;
        let board = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(1);
        Some(ScoreRecord { score, board })
    }

    fn encode(self) -> String {
        format!("{},{}", self.score, self.board)
    }
}

pub fn load_all_time_best() -> ScoreRecord {
    platform::store_get(BEST_KEY)
        .as_deref()
        .and_then(ScoreRecord::parse)
        .unwrap_or_default()
}

pub fn save_all_time_best(score: u32, board: u32) -> (ScoreRecord, bool) {
    let prev = load_all_time_best();
    if score > prev.score {
        let next = ScoreRecord { score, board };
        platform::store_set(BEST_KEY, &next.encode());
        (next, true)
    } else if score == prev.score && board > prev.board {
        let next = ScoreRecord { score, board };
        platform::store_set(BEST_KEY, &next.encode());
        (next, false)
    } else {
        (prev, false)
    }
}

pub fn daily_storage_key(date: &str) -> String {
    format!("{DAILY_KEY_PREFIX}{date}")
}

pub fn load_daily_best(date: &str) -> Option<ScoreRecord> {
    platform::store_get(&daily_storage_key(date))
        .as_deref()
        .and_then(ScoreRecord::parse)
}

pub fn save_daily_best(date: &str, score: u32, board: u32) -> (ScoreRecord, bool) {
    let key = daily_storage_key(date);
    let prev = load_daily_best(date);
    let prev_score = prev.map(|p| p.score).unwrap_or(0);
    let is_new_best = score > 0 && score > prev_score;
    let best = match prev {
        Some(p) if p.score > score || (p.score == score && p.board >= board) => p,
        _ => {
            let next = ScoreRecord { score, board };
            platform::store_set(&key, &next.encode());
            next
        }
    };
    (best, is_new_best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_epoch_dates_and_overrides() {
        assert_eq!(utc_date_from_epoch(0), (1970, 1, 1));
        assert_eq!(utc_date_from_epoch(1_797_033_600), (2026, 12, 12));
        assert_eq!(parse_date_override("2026-12-12"), Some("2026-12-12".to_string()));
        assert_eq!(parse_date_override("2026-13-01"), None);
        assert_eq!(parse_date_override("bad"), None);
    }

    #[test]
    fn daily_seed_and_share_string_format() {
        let s1 = date_seed("2026-12-12");
        let s2 = date_seed("2026-12-12");
        let s3 = date_seed("2026-12-13");
        assert_eq!(s1, s2);
        assert_ne!(s1, s3);
        assert!(s1 >= 1);

        let txt = share_text("2026-12-12", 340, 5);
        assert_eq!(
            txt,
            "Robots Rush Daily 2026-12-12: 340 pts, board 5 https://knybbe.github.io/robots-rush/"
        );
    }
}
