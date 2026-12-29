//! A shop's daily deals and buy limits that start again. The same day brings
//! every player the same deals, without the internet.

use crate::engine::rng;
use crate::setup::campaigns::{LimitEvery, Shop, ShopItem};
use crate::setup::dates::{day_text, parse_day};
use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;
use std::collections::BTreeMap;

/// Counts of single days and weeks are kept this long.
const KEEP_DAYS: i64 = 31;

/// One of today's deals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    pub item: String,
    /// Percent off, and the price that leaves, in the item's own currency.
    pub off: u32,
    pub price: u32,
    /// The player already took it.
    pub taken: bool,
}

/// The deals of a day. Every pick comes up once before any comes back.
pub fn on(shop: &Shop, day: NaiveDate) -> Vec<Deal> {
    let Some(d) = &shop.daily else { return vec![] };
    let sold =
        |id: &str| (shop.items.iter()).find(|i| i.id == id && i.dates.on(day) && i.paid.is_none());
    let mut picks: Vec<_> = (d.picks.iter())
        .filter_map(|p| Some((p, sold(&p.item)?)))
        .collect();
    let slots = d.slots as usize;
    if picks.is_empty() || slots == 0 {
        return vec![];
    }
    // Days are dealt from a shuffled list, shuffled anew each time round.
    let n = day.num_days_from_ce() as usize;
    let days = picks.len().div_ceil(slots);
    let mut r = rng::seed(
        (n / days) as u64
            ^ shop
                .id
                .bytes()
                .fold(7, |a, b| a * 31 % 1_000_003 + b as u64),
    );
    for i in (1..picks.len()).rev() {
        picks.swap(i, rng::below(&mut r, i as u64 + 1) as usize);
    }
    (picks.iter().cycle())
        .skip(n % days * slots)
        .take(slots.min(picks.len()))
        .map(|(p, i)| Deal {
            item: p.item.clone(),
            off: p.off,
            price: ((i.price.amount as u64 * 100u32.saturating_sub(p.off) as u64 + 50) / 100)
                as u32,
            taken: false,
        })
        .collect()
}

pub fn view(shop: &Shop, bought: &BTreeMap<String, u32>, day: NaiveDate) -> Vec<Deal> {
    let mut out = on(shop, day);
    for d in &mut out {
        let once = format!("{}/{}#{}", shop.id, d.item, day_text(day));
        d.taken = bought.contains_key(&once);
    }
    out
}

/// What a purchase counts under, for the item's limit.
pub fn limit_key(shop: &Shop, i: &ShopItem, day: NaiveDate) -> String {
    let base = format!("{}/{}", shop.id, i.id);
    let since = match i.limit_every {
        LimitEvery::Never => return base,
        LimitEvery::Day => day,
        LimitEvery::Week => day
            .checked_sub_days(Days::new(day.weekday().num_days_from_monday() as u64))
            .unwrap_or(day),
    };
    format!("{base}@{}", day_text(since))
}

/// "shop/item" -> bought so far, today or this week where the limit starts
/// again.
pub fn counts(
    shops: &[Shop],
    bought: &BTreeMap<String, u32>,
    day: NaiveDate,
) -> BTreeMap<String, u32> {
    (shops.iter())
        .flat_map(|s| s.items.iter().map(move |i| (s, i)))
        .filter_map(|(s, i)| {
            let n = bought.get(&limit_key(s, i, day))?;
            Some((format!("{}/{}", s.id, i.id), *n))
        })
        .collect()
}

pub fn forget_old(bought: &mut BTreeMap<String, u32>, day: NaiveDate) {
    bought.retain(|k, _| {
        let at = k.rsplit_once(['@', '#']).and_then(|(_, d)| parse_day(d));
        at.is_none_or(|d| (day - d).num_days() <= KEEP_DAYS)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::campaigns::{DailyDeals, DailyPick};
    use crate::setup::goals::{Price, Reward};
    use std::collections::HashSet;

    fn shop(picks: usize, slots: u32) -> Shop {
        let ids: Vec<String> = (0..picks).map(|i| format!("i{i}")).collect();
        Shop {
            id: "s".into(),
            items: (ids.iter())
                .map(|id| ShopItem {
                    id: id.clone(),
                    sells: Reward::Points { amount: 1 },
                    price: Price {
                        amount: 75,
                        ..Default::default()
                    },
                    limit: None,
                    stays: false,
                    tab: String::new(),
                    badge: String::new(),
                    dates: Default::default(),
                    with: vec![],
                    decks: vec![],
                    name: String::new(),
                    image_asset_id: None,
                    limit_every: LimitEvery::Week,
                    paid: None,
                })
                .collect(),
            daily: Some(DailyDeals {
                slots,
                picks: (ids.into_iter())
                    .map(|item| DailyPick {
                        item,
                        off: 50,
                        only: false,
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn day(s: &str) -> NaiveDate {
        parse_day(s).unwrap()
    }

    #[test]
    fn deals_change_daily_and_every_pick_has_its_turn() {
        let s = shop(6, 2);
        let mut seen = HashSet::new();
        let mut d = day("2026-12-24");
        // Two rounds are sure to hold a whole one.
        for _ in 0..6 {
            let today = on(&s, d);
            assert_eq!(today.len(), 2);
            assert_ne!(today[0].item, today[1].item);
            assert_eq!(today[0].price, 38);
            assert_eq!(today, on(&s, d), "a day has the same deals all day");
            seen.extend(today.into_iter().map(|x| x.item));
            d = d.succ_opt().unwrap();
        }
        assert_eq!(seen.len(), 6);
        assert_eq!(on(&shop(2, 5), d).len(), 2);
        // One that is gone is passed over.
        let mut gone = shop(3, 3);
        gone.items.remove(0);
        assert_eq!(on(&gone, d).len(), 2);
    }

    #[test]
    fn a_weekly_limit_starts_again_on_monday() {
        let s = shop(1, 1);
        let i = &s.items[0];
        assert_eq!(limit_key(&s, i, day("2026-12-27")), "s/i0@2026-12-21");
        assert_eq!(limit_key(&s, i, day("2026-12-28")), "s/i0@2026-12-28");
        let mut b = BTreeMap::from([
            ("s/i0@2026-12-21".to_string(), 3),
            ("s/i0#2026-10-01".to_string(), 1),
            ("s/i0".to_string(), 9),
        ]);
        let now = counts(std::slice::from_ref(&s), &b, day("2026-12-27"));
        assert_eq!(now["s/i0"], 3);
        assert!(counts(std::slice::from_ref(&s), &b, day("2026-12-28")).is_empty());
        forget_old(&mut b, day("2026-12-28"));
        assert_eq!(b.len(), 2);
    }
}
