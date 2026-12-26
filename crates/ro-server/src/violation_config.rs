//! `[violation]` and `[[violation_rule]]`: what follows from a violation (Phase 8 Task 19,
//! `docs/phase-8/violation-policy.md`).

use anyhow::Context;
use ro_game::instance::PolicyDeps;
use ro_game::violation_policy::{PolicySettings, RuleSetting, Step};
use serde::Deserialize;
use std::sync::Arc;

/// The `[violation]` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ViolationSection {
    /// The hardest step the server takes by itself: `log`, `correct`, `warn` or `kick`. `correct` until
    /// the user has decided.
    pub highest_step: Step,
    /// Disconnects a client at once that claims to be a GM and is none, as the official server does.
    /// Off until the user has decided; the claim is logged and counted either way. Works by itself,
    /// whatever `highest_step` says.
    pub gm_claim_disconnect: bool,
    /// So many kicks within `review_window_h` are a case for a GM.
    pub review_kicks: u32,
    /// In hours.
    pub review_window_h: u32,
}

impl Default for ViolationSection {
    fn default() -> Self {
        let settings = PolicySettings::default();
        Self {
            highest_step: settings.highest_step,
            gm_claim_disconnect: false,
            review_kicks: settings.review_kicks,
            review_window_h: settings.review_window_h,
        }
    }
}

/// What the instances judge with; where they report to is the boot's. Without `[[violation_rule]]` the rules are the built-in ones.
///
/// # Errors
/// A rule that is unknown, out of range or harder than an honest player's protection allows.
pub fn policy(
    section: Option<&ViolationSection>,
    rules: Option<&[RuleSetting]>,
) -> anyhow::Result<PolicyDeps> {
    let section = section.cloned().unwrap_or_default();
    let mut settings = PolicySettings {
        highest_step: section.highest_step,
        review_kicks: section.review_kicks,
        review_window_h: section.review_window_h,
        ..PolicySettings::default()
    };
    if let Some(rules) = rules {
        settings.rules = rules.to_vec();
    }
    Ok(PolicyDeps {
        rules: Arc::new(settings.rules().context("violation")?),
        crowd: settings.crowd,
        gm_claim_disconnect: section.gm_claim_disconnect,
        kicks: None,
        world: None,
    })
}
