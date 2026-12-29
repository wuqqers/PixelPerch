//! Asks once whether the person likes PixelPerch, after the island has been
//! opened on seven different days: the copy from the Microsoft Store for a
//! rating there, the one from GitHub for a star. Whatever the answer is, it
//! never asks again.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::data_dir;
use crate::kept;
use crate::log;
use crate::store::STORE;

/// Where a click on the question goes: PixelPerch+'s own rating window in the
/// Store app, or its page on GitHub, which has the star.
pub const PAGE: &str = if STORE { "ms-windows-store://review/?ProductId=9P2959VB9726" } else { "https://github.com/Rover1218/PixelPerch" };
/// Days with the island opened before it asks.
const DAYS: u32 = 7;

/// What is kept: a count, no times and nothing about what was done.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    days: u32,
    /// The last day counted (`Day::number`).
    last: Option<i64>,
    asked: bool,
}

impl Kept {
    /// After the island was used on `day`. None: nothing to write down.
    fn used_on(&self, day: i64) -> Option<Kept> {
        if self.asked || self.last == Some(day) {
            return None;
        }
        let days = self.days.saturating_add(1);
        Some(Kept { days, last: Some(day), asked: days >= DAYS })
    }
}

pub struct Rating {
    file: PathBuf,
    kept: Kept,
}

impl Rating {
    pub fn new() -> Rating {
        Rating::at(data_dir().join("rating.json"))
    }

    fn at(file: PathBuf) -> Rating {
        Rating { kept: kept::load(&file), file }
    }

    /// The island was used on `day`. True: ask now. It is written down first,
    /// so that a folder nobody can write to doesn't make it ask every day.
    pub fn used_on(&mut self, day: i64) -> bool {
        let Some(new) = self.kept.used_on(day) else { return false };
        let saved = kept::save(&self.file, &new).inspect_err(|e| log::debug(&format!("rating not saved: {e}"))).is_ok();
        self.kept = new;
        saved && self.kept.asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_once_on_the_seventh_day_and_never_again() {
        let file = kept::test_file("rating-once");
        let mut r = Rating::at(file.clone());
        let asked: Vec<i64> = (100..140).filter(|d| r.used_on(*d)).collect();
        assert_eq!(asked, [106]);
        // Not after a restart either.
        let mut again = Rating::at(file.clone());
        assert!((140..160).all(|d| !again.used_on(d)));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_day_counts_once_and_days_away_do_not_count() {
        let file = kept::test_file("rating-days");
        let mut r = Rating::at(file.clone());
        assert!((0..50).all(|_| !r.used_on(100)), "one busy day is one day");
        assert_eq!(r.kept.days, 1);
        // Used now and then, with a restart in between.
        let mut r = Rating::at(file.clone());
        let asked: Vec<i64> = [100, 110, 120, 130, 140, 150, 160, 170].into_iter().filter(|d| r.used_on(*d)).collect();
        assert_eq!(asked, [160]);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn it_does_not_ask_when_that_cannot_be_written_down() {
        let nowhere = std::env::temp_dir().join("pixelperch-no-such-folder").join("rating.json");
        let mut r = Rating::at(nowhere);
        assert!((100..140).all(|d| !r.used_on(d)));
    }

    #[test]
    fn each_copy_asks_where_it_came_from() {
        assert_eq!(PAGE.starts_with("ms-windows-store://review/"), STORE);
        assert_eq!(PAGE.starts_with("https://github.com/"), !STORE);
    }
}
