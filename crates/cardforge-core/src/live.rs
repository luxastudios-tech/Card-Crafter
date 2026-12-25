//! Where a player is with a game's events, login gifts and reward tracks.
//! The definitions are [`crate::setup::live`]; this is kept in the same file
//! as the collection, so a gift is taken and given together or not at all.

use crate::error::CoreResult;
use crate::fsutil::write_json_atomic;
use crate::player::{refuse, CollectionStore, Library};
use crate::progress::{self, GoalState, GoalView, News, NewsKind, ProgressView};
use crate::project::Project;
use crate::setup::dates::{day_text, parse_day, today, Dates};
use crate::setup::live::{LiveEvent, LiveRules, LoginRules, Track};
use crate::setup::refs::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A clock this far behind the last gift was wrong before.
const CLOCK_SLIP_DAYS: i64 = 31;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct LiveStore {
    /// Event id -> the quests of the last time it was on.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, EventStore>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<String, TrackStore>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login: Option<LoginStore>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct EventStore {
    /// Last day of the time it is from.
    pub last: String,
    pub goals: Vec<GoalState>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TrackStore {
    pub last: String,
    pub points: u32,
    /// Prizes given, by id.
    pub given: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct LoginStore {
    /// Gifts taken this time round.
    pub taken: u32,
    /// The day of the last one.
    pub last: String,
}

/// Progress from an earlier time of something that has come back is over;
/// from the same one it goes on, even when a new version moved its last day.
fn earlier(last: &str, run: &Dates) -> bool {
    last < run.from.as_str()
}

fn last_day(run: &Dates) -> String {
    if run.until.is_empty() {
        crate::setup::dates::NO_END.into()
    } else {
        run.until.clone()
    }
}

impl LiveStore {
    pub fn is_empty(&self) -> bool {
        *self == LiveStore::default()
    }

    /// Begin what is on today and was not before.
    pub fn begin_events(&mut self, rules: &LiveRules) {
        for e in rules.events.iter().filter(|e| !e.quests.is_empty()) {
            let Some(run) = e.dates.running(today()) else {
                continue;
            };
            let s = self.events.entry(e.id.clone()).or_default();
            if earlier(&s.last, &run) {
                *s = EventStore::default();
            }
            s.last = last_day(&run);
        }
    }

    /// The quests of an event that is on.
    pub fn event_goals(&mut self, e: &LiveEvent) -> Option<&mut Vec<GoalState>> {
        if !e.dates.now() {
            return None;
        }
        self.events.get_mut(&e.id).map(|s| &mut s.goals)
    }

    /// Where the player is on a track that is on.
    fn track(&self, t: &Track) -> Option<TrackStore> {
        let run = t.dates.running(today())?;
        let mut s = self.tracks.get(&t.id).cloned().unwrap_or_default();
        if earlier(&s.last, &run) {
            s = TrackStore::default();
        }
        s.last = last_day(&run);
        Some(s)
    }
}

/// Add points to every track that is on and give the prizes reached; whether
/// any was.
pub(crate) fn climb(
    state: &State,
    store: &mut CollectionStore,
    card_keys: &HashMap<String, String>,
    points: impl Fn(&Track) -> u32,
) -> bool {
    let mut any = false;
    for t in &state.rules.live.tracks {
        let Some(mut at) = store.progress.live.track(t) else {
            continue;
        };
        at.points = at.points.saturating_add(points(t));
        let mut reached: Vec<_> = (t.steps.iter())
            .filter(|s| s.points <= at.points && !at.given.contains(&s.id))
            .collect();
        reached.sort_by_key(|s| s.points);
        at.given.extend(reached.iter().map(|s| s.id.clone()));
        // Nothing earned yet: nothing to keep.
        if at.points > 0 || store.progress.live.tracks.contains_key(&t.id) {
            store.progress.live.tracks.insert(t.id.clone(), at);
        }
        for s in reached {
            any = true;
            progress::grant(state, store, card_keys, &s.rewards);
            progress::tell(
                store,
                News {
                    kind: NewsKind::Track,
                    name: t.name.clone(),
                    rewards: s.rewards.clone(),
                },
            );
        }
    }
    any
}

// ------------------------------------------------------------- login gifts

/// Where a player is on the calendar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginView {
    /// Gifts taken this time round. The next one is `days[taken]`.
    pub taken: u32,
    /// There is one to take today.
    pub ready: bool,
}

fn login(l: &LoginRules, s: Option<&LoginStore>, day: NaiveDate) -> LoginView {
    let Some(s) = s else {
        return LoginView {
            taken: 0,
            ready: l.on(),
        };
    };
    let since = parse_day(&s.last).map(|last| (day - last).num_days());
    let waiting = since.is_some_and(|n| (-CLOCK_SLIP_DAYS..=0).contains(&n));
    let mut taken = s.taken.min(l.days.len() as u32);
    if !waiting {
        let all = taken as usize >= l.days.len();
        let missed = l.in_a_row && since != Some(1);
        // A calendar taken to its end is over, unless it starts again.
        if if all { l.again } else { missed } {
            taken = 0;
        }
    }
    LoginView {
        ready: l.on() && !waiting && (taken as usize) < l.days.len(),
        taken,
    }
}

// -------------------------------------------------------------- what is on

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    pub id: String,
    pub on: bool,
    /// The days it is on now, or next.
    pub dates: Dates,
    pub quests: Vec<GoalView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackView {
    pub id: String,
    pub dates: Dates,
    pub points: u32,
    pub given: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    /// Events that are on, and announced ones.
    pub events: Vec<EventView>,
    /// Tracks that are on.
    pub tracks: Vec<TrackView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login: Option<LoginView>,
}

pub(crate) fn view(state: &State, store: &CollectionStore) -> LiveView {
    let rules = &state.rules.live;
    let mine = &store.progress.live;
    let day = today();
    let mut events: Vec<EventView> = (rules.events.iter())
        .filter_map(|e| {
            let dates = e.dates.next(day)?;
            let on = dates.on(day);
            let away = parse_day(&dates.from).map_or(0, |f| (f - day).num_days());
            if !on && away > e.announce as i64 {
                return None;
            }
            let goals = (mine.events.get(&e.id)).filter(|s| on && !earlier(&s.last, &dates));
            let quests = (e.quests.iter())
                .map(|q| {
                    let s = goals.and_then(|g| g.goals.iter().find(|s| s.id == q.id));
                    progress::goal_view(state, q, s)
                })
                .collect();
            Some(EventView {
                id: e.id.clone(),
                on,
                dates,
                quests,
            })
        })
        .collect();
    events.sort_by_key(|e| {
        (
            !e.on,
            if e.on {
                String::new()
            } else {
                e.dates.from.clone()
            },
        )
    });
    LiveView {
        events,
        tracks: (rules.tracks.iter())
            .filter_map(|t| {
                let at = mine.track(t)?;
                Some(TrackView {
                    id: t.id.clone(),
                    dates: t.dates.running(day)?,
                    points: at.points,
                    given: at.given,
                })
            })
            .collect(),
        login: (rules.login.on()).then(|| login(&rules.login, mine.login.as_ref(), day)),
    }
}

impl Library {
    /// Take today's login gift.
    pub fn take_gift(&self, game_id: &str, project: &Project) -> CoreResult<ProgressView> {
        let state = State::load(&project.db().conn())?;
        let mut store = self.load_collection(game_id)?;
        let l = &state.rules.live.login;
        let at = login(l, store.progress.live.login.as_ref(), today());
        if !at.ready {
            return Err(refuse("there is no gift to take today"));
        }
        let rewards = l.days[at.taken as usize].rewards.clone();
        store.progress.live.login = Some(LoginStore {
            taken: at.taken + 1,
            last: day_text(today()),
        });
        let (_, by_id) = Self::card_maps(project, game_id)?;
        progress::grant(&state, &mut store, &by_id, &rewards);
        if !rewards.is_empty() {
            progress::tell(
                &mut store,
                News {
                    kind: NewsKind::Gift,
                    name: String::new(),
                    rewards,
                },
            );
        }
        progress::happened(&state, &mut store, &by_id, &progress::Happening::Cards);
        write_json_atomic(&self.collection_file(game_id)?, &store)?;
        Ok(progress::view(&state, &store))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::live::LoginDay;

    #[test]
    fn a_gift_a_day() {
        let mut l = LoginRules {
            enabled: true,
            days: vec![LoginDay::default(); 3],
            ..Default::default()
        };
        let day = |s: &str| parse_day(s).unwrap();
        let had = |taken, last: &str| LoginStore {
            taken,
            last: last.into(),
        };
        let at = |l: &LoginRules, s: &LoginStore, d: &str| {
            let v = login(l, Some(s), day(d));
            (v.taken, v.ready)
        };
        assert!(login(&l, None, day("2026-12-24")).ready);
        let one = had(1, "2026-12-24");
        // Not twice a day, nor by setting the clock back; a clock that was
        // far ahead does not lock the calendar.
        assert_eq!(at(&l, &one, "2026-12-24"), (1, false));
        assert_eq!(at(&l, &one, "2026-12-20"), (1, false));
        assert_eq!(at(&l, &one, "2026-06-01"), (1, true));
        assert_eq!(at(&l, &one, "2026-12-25"), (1, true));
        assert_eq!(at(&l, &one, "2026-12-30"), (1, true));
        l.in_a_row = true;
        assert_eq!(at(&l, &one, "2026-12-25"), (1, true));
        assert_eq!(at(&l, &one, "2026-12-26"), (0, true));
        let all = had(3, "2026-12-24");
        // Missing a day after the last gift does not give them all again.
        assert_eq!(at(&l, &all, "2026-12-26"), (3, false));
        l.in_a_row = false;
        assert_eq!(at(&l, &all, "2026-12-25"), (3, false));
        l.again = true;
        assert_eq!(at(&l, &all, "2026-12-24"), (3, false));
        assert_eq!(at(&l, &all, "2026-12-25"), (0, true));
    }
}
