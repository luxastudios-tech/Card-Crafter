//! Starter kits: small complete games a new project can begin from. A kit is
//! a data file in `kits/`, written with readable keys such as `"@life"` in
//! place of ids. Each project gets ids of its own, so nothing ties a game to
//! the kit it began as.

use super::cards::{self, CardInput};
use super::model::{GameRules, SetupKind};
use super::ruleset::{self, FileCard, FileItem, ImportOptions, RulesetFile};
use super::ItemInput;
use crate::decks::{self, DeckInput};
use crate::error::{CoreError, CoreResult};
use crate::project::Project;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// In the order they are offered.
const FILES: [&str; 5] = [
    include_str!("../../kits/duel.json"),
    include_str!("../../kits/lanes.json"),
    include_str!("../../kits/race.json"),
    include_str!("../../kits/boss.json"),
    include_str!("../../kits/coop.json"),
];

/// What the New project dialog shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitInfo {
    pub id: String,
    pub name: String,
    pub summary: String,
    /// One rule a paragraph.
    pub how_to_play: Vec<String>,
    /// A suggestion for making it your own.
    pub change_first: String,
    /// Packs, a campaign and the rest can be set up around it. Not for games
    /// two people play as a team, or ones without decks of one's own.
    #[serde(default)]
    pub whole_game: bool,
    #[serde(skip_deserializing)]
    pub cards: usize,
    #[serde(skip_deserializing)]
    pub decks: usize,
    #[serde(skip_deserializing)]
    pub opponents: usize,
}

#[derive(Deserialize)]
struct Contents {
    items: Vec<FileItem>,
    rules: GameRules,
    cards: Vec<FileCard>,
    decks: Vec<DeckInput>,
}

fn parse(text: &str) -> CoreResult<(KitInfo, Value)> {
    let unreadable = |e| CoreError::Validation(format!("a starter kit cannot be read: {e}"));
    let file: Value = serde_json::from_str(text).map_err(unreadable)?;
    let mut info: KitInfo = serde_json::from_value(file.clone()).map_err(unreadable)?;
    let all = |key: &str| file[key].as_array().map_or(&[][..], |a| a);
    info.cards = all("cards").len();
    info.decks = all("decks").len();
    let opponent = |i: &&Value| i["kind"] == "aiOpponent";
    info.opponents = all("items").iter().filter(opponent).count();
    Ok((info, file))
}

pub fn list() -> CoreResult<Vec<KitInfo>> {
    FILES.iter().map(|f| Ok(parse(f)?.0)).collect()
}

/// Everything in a kit that has a key, with a new id for each.
fn new_ids(file: &Value) -> HashMap<String, String> {
    ["items", "cards", "decks"]
        .iter()
        .filter_map(|list| file[*list].as_array())
        .flatten()
        .filter_map(|x| x["id"].as_str())
        .map(|key| (key.to_string(), uuid::Uuid::new_v4().to_string()))
        .collect()
}

/// Put a kit's game into a new, empty project: all of it or none.
pub fn add(project: &Project, id: &str) -> CoreResult<()> {
    let mut found = None;
    for f in FILES {
        let (info, file) = parse(f)?;
        if info.id == id {
            found = Some((info, file));
            break;
        }
    }
    let (info, mut file) =
        found.ok_or_else(|| CoreError::NotFound(format!("starter kit \"{id}\"")))?;
    let ids = new_ids(&file);
    ruleset::remap(&mut file, &ids);
    let c: Contents = serde_json::from_value(file)
        .map_err(|e| CoreError::Validation(format!("the {} kit cannot be read: {e}", info.name)))?;
    // Opponents name a deck, and decks name cards, so they come last.
    let (opponents, items) = c
        .items
        .into_iter()
        .partition(|i: &FileItem| i.kind == SetupKind::AiOpponent);
    let game = RulesetFile {
        format: ruleset::FORMAT.into(),
        format_version: ruleset::FORMAT_VERSION,
        exported_with: String::new(),
        name: info.name.clone(),
        items,
        rules: Some(c.rules),
        cards: vec![],
    };
    let options = ImportOptions {
        include_rules: true,
        ..Default::default()
    };
    let opponents: Vec<FileItem> = opponents;
    project.db().with_transaction(|tx| {
        if super::load_rules_row(tx)?.is_some() {
            return Err(CoreError::Validation(
                "a starter kit can only be added to an empty project".into(),
            ));
        }
        ruleset::import_tx(tx, &game, options, false)?;
        for card in c.cards {
            let mut input = CardInput::values_only(
                Some(card.id),
                card.card_type_id,
                card.name.clone(),
                card.values,
            );
            input.template_id = card.template_id.map(Some);
            cards::insert_with_id_tx(tx, input)
                .map_err(|e| CoreError::Validation(format!("\"{}\": {e}", card.name)))?;
        }
        for d in &c.decks {
            decks::save_tx(tx, d, false)?;
        }
        for o in opponents {
            let input = ItemInput {
                id: None,
                name: o.name,
                data: o.data,
            };
            super::save_item_tx(tx, o.kind, input, false)?;
        }
        Ok(())
    })
}
