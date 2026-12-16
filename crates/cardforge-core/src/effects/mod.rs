//! Effects: the registry of built-in effects and the rules for abilities
//! (validation and the setup items they refer to). The engine runs them;
//! this module only describes and checks them, so it is safe to call from
//! the editor and from saves.

pub mod catalog;
mod check;
pub mod library;
pub mod usage;

pub use catalog::{builtin, builtins, EffectInfo, ParamInfo, ParamKind, Targets};
pub(crate) use check::filter_refs;
pub(crate) use check::validate_match_condition as check_match_condition;
pub(crate) use check::validate_requirement_condition as check_requirement_condition;
pub use check::{
    ability_refs, condition_refs, validate_abilities, validate_ability, AbilityHome, AbilityRef,
};
