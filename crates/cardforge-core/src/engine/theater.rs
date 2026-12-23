//! Replay theater: a recorded match as something to watch. The match is
//! played again once to learn how long it is and where its turns start; the
//! screen then asks for the board after any step, from either side. Nothing
//! here can change a match.

use super::bench::{Bench, BenchView};
use super::card_tests::{differences, outcomes, Outcomes};
use super::{Event, LogEntry, MatchRecord, Status, Viewer};
use crate::error::CoreResult;
use crate::extensions::Registry;
use crate::project::Project;
use serde::Serialize;

pub struct Theater {
    bench: Bench,
    info: TheaterInfo,
}

/// What the player controls need to know about the match.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterInfo {
    /// The last step; step 0 is the board before the first move.
    pub steps: usize,
    pub turns: Vec<TurnStart>,
    /// The players' names, empty where nobody typed one.
    pub players: Vec<String>,
    /// Winners, when the match was played to the end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winners: Option<Vec<usize>>,
    /// Why the match does not go as it was recorded, when it does not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
}

/// Where a turn begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnStart {
    pub turn: u32,
    pub player: usize,
    /// The first step that shows this turn.
    pub step: usize,
}

impl Theater {
    /// Set up a recorded match for watching, on the game as it is now.
    /// `expected`: where it stood at the end when it was played.
    pub fn open(
        project: &Project,
        registry: &Registry,
        record: MatchRecord,
        expected: Option<&Outcomes>,
    ) -> CoreResult<Theater> {
        let (mut bench, stopped) = Bench::from_record(project, registry, record)?;
        bench.listen();
        let changed = stopped.or_else(|| {
            differences(bench.game().def(), expected?, &outcomes(bench.game()))
                .into_iter()
                .next()
        });
        let game = bench.game();
        let info = TheaterInfo {
            steps: game.record().commands.len(),
            turns: turns(&game.state().log, &bench),
            players: game
                .state()
                .players
                .iter()
                .enumerate()
                .map(|(p, _)| {
                    let seat = game.record().setup.seats.get(p);
                    seat.map(|s| s.name.clone()).unwrap_or_default()
                })
                .collect(),
            winners: match &game.state().status {
                Status::Finished { winners, .. } => Some(winners.clone()),
                Status::Playing => None,
            },
            changed,
        };
        Ok(Theater { bench, info })
    }

    pub fn info(&self) -> &TheaterInfo {
        &self.info
    }

    pub fn project_id(&self) -> &str {
        &self.bench.project_id
    }

    /// The board after `step` moves, with nothing on it to press.
    pub fn view(&mut self, step: usize, viewer: Viewer) -> CoreResult<BenchView> {
        let step = step.min(self.info.steps);
        let mut v = self.bench.view_at(step, viewer)?;
        v.view.developer_mode = false;
        v.view.actions = None;
        v.view.playable_outside_hand.clear();
        let heard = v.view.log.last().map(|l| l.seq);
        let said = self.bench.talk();
        v.ai_talk = said
            .iter()
            .filter(|t| heard.is_some_and(|seq| t.seq <= seq))
            .cloned()
            .collect();
        v.commands = step;
        v.ai.clear();
        v.ai_to_act = false;
        v.ai_note = None;
        v.ai_weighed.clear();
        v.ai_pause_ms = None;
        v.ai_report = None;
        v.notes.clear();
        v.puzzle = None;
        v.tutorial = None;
        v.hints = None;
        v.tools = None;
        Ok(v)
    }
}

/// The step at which each turn's first log line shows.
fn turns(log: &[LogEntry], bench: &Bench) -> Vec<TurnStart> {
    let tools = bench.history();
    let step_of = |index: usize| {
        if index < tools.start_log as usize {
            return 0;
        }
        tools
            .history
            .iter()
            .position(|h| h.log_end as usize > index)
            .map_or(tools.history.len(), |i| i + 1)
    };
    log.iter()
        .enumerate()
        .filter_map(|(i, l)| match &l.event {
            Event::TurnStarted { player, turn } => Some(TurnStart {
                turn: *turn,
                player: *player,
                step: step_of(i),
            }),
            _ => None,
        })
        .collect()
}
