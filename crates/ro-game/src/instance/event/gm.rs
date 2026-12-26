//! A GM's typed commands about the event room it stands in (Phase 8 Task 21, K291; the five commands that waited
//! for Phase 7): `/PauseEvent`, `/ForceCloseEvent`, `/ModifyEventTime`, `/ModifyEventScore` and `/RebaseUsers`.
//! On the official server every room is a process of its own and the commands act on its `MMOEventRoom`
//! (`docs/phase-4/re-class-defaults.md`); here the room is the run of the GM's instance, so the instance
//! carries them out in its apply phase, through the same steps as the director's own orders. What each does
//! beyond its row's description is `guessed` (`docs/phase-8/gm-chat-commands.md`).

use std::sync::Arc;

use ro_content::Nation;

use super::super::Instance;
use crate::event::notice::EventCall;
use crate::event::run::{PausePress, RunKey};
use crate::gm::{EventOrder, GmError, GmRefusal, Teams};
use crate::unit::PlayerId;

const SECONDS_PER_MINUTE: u64 = 60;

/// The nation whose start points are the base of team `team` (1 or 2): team A stands at the points of Karus,
/// team B at those of El Morad, as a room's entry places them (`world/event/service/registration.rs`).
const fn base_nation(team: u8) -> Option<Nation> {
    match team {
        1 => Some(Nation::Karus),
        2 => Some(Nation::Elmorad),
        _ => None,
    }
}

impl Instance {
    /// Apply phase: carries out `order` of the full GM `gm` (the caller checked the authority) on the room that
    /// runs in this instance. Returns the line the GM reads.
    ///
    /// # Errors
    /// [`GmRefusal::NoEventRoom`] when no room runs here, [`GmRefusal::EventNotRunning`] when its fight does not
    /// run, [`GmRefusal::NoTeams`] when `/RebaseUsers` finds none of its teams.
    pub(in crate::instance) fn gm_event_order(
        &mut self,
        gm: PlayerId,
        order: EventOrder,
    ) -> Result<String, GmError> {
        let key = self
            .events
            .runs
            .iter()
            .map(|running| running.run.setup().key)
            .find(|key| matches!(key, RunKey::Room(_)))
            .ok_or(GmError::Refused(GmRefusal::NoEventRoom))?;
        let now = self.tick_at;
        match order {
            EventOrder::Pause => {
                let name = self
                    .players
                    .get(gm)
                    .map(|placed| placed.player.name.clone())
                    .unwrap_or_default();
                let press = self
                    .running(key)
                    .ok_or(GmError::Refused(GmRefusal::NoEventRoom))?
                    .run
                    .gm_pause(now)
                    .map_err(|_| GmError::Refused(GmRefusal::EventNotRunning))?;
                tracing::info!(?key, ?press, "event paused or resumed by a GM");
                Ok(match press {
                    // The client's own line names who paused it (`ClinetEventPause`).
                    PausePress::Paused => {
                        self.tell_members(key, &EventCall::pause(true, &name));
                        "The event is paused.".to_owned()
                    }
                    // The countdown tells the members.
                    PausePress::Resuming => "The event goes on after its countdown.".to_owned(),
                })
            }
            EventOrder::Close | EventOrder::Minutes(_) => {
                let minutes = match order {
                    EventOrder::Minutes(minutes) => u64::from(minutes),
                    _ => 0,
                };
                let running = self
                    .running(key)
                    .ok_or(GmError::Refused(GmRefusal::NoEventRoom))?;
                // Its result is decided as at the end of its time, through the module and the script.
                if !running
                    .run
                    .set_seconds_left(minutes.saturating_mul(SECONDS_PER_MINUTE), now)
                {
                    return Err(GmError::Refused(GmRefusal::EventNotRunning));
                }
                running.show_to_all();
                tracing::info!(?key, minutes, "event time set by a GM");
                Ok(if minutes == 0 {
                    "The event ends now.".to_owned()
                } else {
                    format!("The event ends in {minutes} minutes.")
                })
            }
            EventOrder::Scores(scores) => {
                let change = {
                    let running = self
                        .running(key)
                        .ok_or(GmError::Refused(GmRefusal::NoEventRoom))?;
                    if !running.run.state().is_running() {
                        return Err(GmError::Refused(GmRefusal::EventNotRunning));
                    }
                    let change = running.run.set_scores(scores);
                    if change.reached {
                        running.decide_since.get_or_insert(now);
                    }
                    change
                };
                if change.changed {
                    self.tell_scores(key);
                }
                tracing::info!(?key, ?scores, "event scores set by a GM");
                let [a, b] = scores;
                Ok(format!("The scores are {a} to {b}."))
            }
            EventOrder::Rebase(teams) => self.send_teams_to_base(key, teams, now),
        }
    }

    /// `/RebaseUsers`: the members of `teams` that are here go to the start point of their team, each as by a
    /// GM's placement (a dead one is not moved).
    fn send_teams_to_base(
        &mut self,
        key: RunKey,
        teams: Teams,
        now: std::time::Instant,
    ) -> Result<String, GmError> {
        let run = self
            .event_run(key)
            .ok_or(GmError::Refused(GmRefusal::NoEventRoom))?;
        let event = run.setup().event;
        let members: Vec<_> = run
            .members()
            .filter_map(|member| {
                let team = member.player.team?;
                teams.holds(team).then_some((member.player.character, team))
            })
            .collect();
        if members.is_empty() {
            return Err(GmError::Refused(GmRefusal::NoTeams));
        }
        let content = Arc::clone(&self.session.content);
        let level = content
            .events
            .definition(event)
            .and_then(|definition| definition.level_path.as_deref())
            .ok_or(GmError::Refused(GmRefusal::NoTeams))?;
        let mut sent = 0_usize;
        for (character, team) in members {
            let base =
                base_nation(team).and_then(|nation| content.zones.start_point(level, nation));
            let (Some(base), Some(id)) = (base, self.player_id(character)) else {
                continue;
            };
            self.gm_place(None, id, base.location_cm, now);
            sent = sent.saturating_add(1);
        }
        tracing::info!(?key, ?teams, sent, "players sent to their base by a GM");
        Ok(format!("{sent} players go back to their base."))
    }
}
