//! Days something is there for: an item on sale for a week, a currency that
//! belongs to one event. Days are the player's own, by their own clock, like
//! the daily quests; nothing needs a server.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The first and the last day, as `2026-12-31`. Empty: no beginning or end.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Dates {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub until: String,
}

/// The player's day, by their own clock.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// A day as rules write it. Such texts sort like the days they name.
pub fn day_text(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

impl Dates {
    pub fn is_default(&self) -> bool {
        *self == Dates::default()
    }

    /// Whether `day` is one of the days.
    pub fn on(&self, day: NaiveDate) -> bool {
        let day = day_text(day);
        (self.from.is_empty() || self.from <= day) && (self.until.is_empty() || day <= self.until)
    }

    pub fn now(&self) -> bool {
        self.is_default() || self.on(today())
    }

    pub fn check(&self, what: &str) -> Result<(), String> {
        for d in [&self.from, &self.until] {
            // Written back, so "2026-1-5" does not pass: it would sort wrong.
            let real = NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok_and(|x| &day_text(x) == d);
            if !d.is_empty() && !real {
                return Err(format!("{what}: \"{d}\" is not a day"));
            }
        }
        if !self.from.is_empty() && !self.until.is_empty() && self.until < self.from {
            return Err(format!("{what}: its last day is before its first"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(from: &str, until: &str) -> Dates {
        Dates {
            from: from.into(),
            until: until.into(),
        }
    }

    #[test]
    fn both_ends_count_and_either_can_be_open() {
        let day = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap();
        let week = dates("2026-12-24", "2026-12-31");
        for (d, on) in [
            ("2026-12-23", false),
            ("2026-12-24", true),
            ("2026-12-31", true),
            ("2027-01-01", false),
        ] {
            assert_eq!(week.on(day(d)), on, "{d}");
        }
        assert!(dates("", "2026-12-31").on(day("2020-01-01")));
        assert!(dates("2026-12-24", "").on(day("2030-01-01")));
        assert!(Dates::default().now());
    }

    #[test]
    fn refuses_what_is_no_day_or_runs_backwards() {
        assert!(dates("2026-12-24", "2026-12-24").check("x").is_ok());
        for (a, b) in [
            ("soon", ""),
            ("2026-1-5", ""),
            ("2026-02-30", ""),
            ("2026-12-24", "2026-12-23"),
        ] {
            assert!(dates(a, b).check("x").is_err(), "{a} {b}");
        }
    }
}
