//! Days something is there for: an item on sale for a week, a currency that
//! belongs to one event. Days are the player's own, by their own clock, like
//! the daily quests; nothing needs a server.

use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicI64, Ordering};

/// The end of a run that has no last day.
pub const NO_END: &str = "9999-12-31";

/// Days added to the computer's clock while a creator tries the game on
/// another day (see `crate::preview`). Always 0 in a real game.
static AHEAD: AtomicI64 = AtomicI64::new(0);

/// The first and the last day, as `2026-12-31`. Empty: no beginning or end.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Dates {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub until: String,
    /// The same days every year. Needs both days.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub yearly: bool,
}

fn clock() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// The player's day, by their own clock.
pub fn today() -> NaiveDate {
    let n = AHEAD.load(Ordering::Relaxed);
    let day = clock();
    let moved = if n < 0 {
        day.checked_sub_days(Days::new(n.unsigned_abs()))
    } else {
        day.checked_add_days(Days::new(n as u64))
    };
    moved.unwrap_or(day)
}

/// Pretend today is `day`, in this program only; `None`: the real day.
/// Gives the days added.
pub fn pretend(day: Option<NaiveDate>) -> i64 {
    let n = day.map_or(0, |d| (d - clock()).num_days());
    AHEAD.store(n, Ordering::Relaxed);
    n
}

pub fn parse_day(s: &str) -> Option<NaiveDate> {
    // Written back, so "2026-1-5" does not pass: it would sort wrong.
    (NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).filter(|d| day_text(*d) == s)
}

/// The same day `n` years later; the 29th of February becomes the 28th.
fn years_on(d: NaiveDate, n: i32) -> NaiveDate {
    let y = d.year() + n;
    (d.with_year(y))
        .or_else(|| NaiveDate::from_ymd_opt(y, 2, 28))
        .unwrap_or(d)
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
        self.running(day).is_some()
    }

    /// The days that `day` is one of, with the right year.
    pub fn running(&self, day: NaiveDate) -> Option<Dates> {
        (self.next(day)).filter(|r| r.from.is_empty() || r.from <= day_text(day))
    }

    /// The days `day` is one of, or the ones that come next; `None`: over.
    pub fn next(&self, day: NaiveDate) -> Option<Dates> {
        if let (true, Some(from), Some(until)) =
            (self.yearly, parse_day(&self.from), parse_day(&self.until))
        {
            let first = (day.year() - from.year() - 1).max(0);
            return (first..first + 4)
                .map(|n| (years_on(from, n), years_on(until, n)))
                .find(|(_, u)| *u >= day)
                .map(|(f, u)| Dates {
                    from: day_text(f),
                    until: day_text(u),
                    yearly: false,
                });
        }
        (self.until.is_empty() || day_text(day) <= self.until).then(|| Dates {
            yearly: false,
            ..self.clone()
        })
    }

    pub fn now(&self) -> bool {
        self.is_default() || self.on(today())
    }

    pub fn check(&self, what: &str) -> Result<(), String> {
        for d in [&self.from, &self.until] {
            if !d.is_empty() && parse_day(d).is_none() {
                return Err(format!("{what}: \"{d}\" is not a day"));
            }
        }
        if !self.from.is_empty() && !self.until.is_empty() && self.until < self.from {
            return Err(format!("{what}: its last day is before its first"));
        }
        if self.yearly {
            let (Some(from), Some(until)) = (parse_day(&self.from), parse_day(&self.until)) else {
                return Err(format!(
                    "{what}: to come back every year it needs a first and a last day"
                ));
            };
            if until >= years_on(from, 1) {
                return Err(format!(
                    "{what}: what comes back every year lasts less than a year"
                ));
            }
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
            yearly: false,
        }
    }

    #[test]
    fn a_yearly_event_comes_back_also_over_new_year() {
        let day = |d: &str| parse_day(d).unwrap();
        let d = Dates {
            yearly: true,
            ..dates("2026-12-20", "2027-01-05")
        };
        for (at, on) in [
            ("2025-12-25", false),
            ("2026-12-20", true),
            ("2027-01-05", true),
            ("2027-01-06", false),
            ("2027-12-31", true),
            ("2030-01-01", true),
        ] {
            assert_eq!(d.on(day(at)), on, "{at}");
        }
        assert_eq!(
            d.running(day("2030-01-01")),
            Some(dates("2029-12-20", "2030-01-05"))
        );
        assert_eq!(d.next(day("2028-03-01")).unwrap().from, "2028-12-20");
        assert!(dates("2026-01-01", "2026-01-02")
            .next(day("2026-01-03"))
            .is_none());
        let leap = Dates {
            yearly: true,
            ..dates("2028-02-29", "2028-03-01")
        };
        assert!(leap.on(day("2029-02-28")));
        assert!(leap.check("x").is_ok());
        for bad in [dates("2026-01-01", ""), dates("2026-01-01", "2027-01-01")] {
            assert!(Dates {
                yearly: true,
                ..bad
            }
            .check("x")
            .is_err());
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
