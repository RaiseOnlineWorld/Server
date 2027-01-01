//! The damage meter of a party (Phase 6 Task 9): what it counts in the apply phase and the answer to the
//! meter window (`instance::party`).

use std::collections::BTreeSet;

use ro_util::CharacterId;

use super::super::Instance;
use crate::party::wire::PartyCall;
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// The wall clock.
    pub(super) fn meter_time(&self) -> jiff::Timestamp {
        jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
    }

    /// The meter counts exactly the party members here from now on.
    pub(super) fn keep_meter(&mut self) {
        let at = self.meter_time();
        let members: BTreeSet<CharacterId> = self
            .parties
            .members
            .keys()
            .copied()
            .filter(|character| self.player_id(*character).is_some())
            .collect();
        self.parties.meter.keep(&members, at);
    }

    /// Apply phase: `from` did `applied` damage to `to` (HP before less HP after), and killed it when `kills`
    /// (Phase 6 Task 9): the meter counts a player in a party; a damage to itself is not counted.
    pub(in crate::instance) fn meter_hit(
        &mut self,
        from: Option<UnitRef>,
        to: UnitRef,
        applied: i32,
        kills: bool,
    ) {
        use crate::party::meter::Side;
        let at = self.meter_time();
        let side = |unit: UnitRef| match unit {
            UnitRef::Player(_) => Side::Player,
            _ => Side::Monster,
        };
        let character = |unit: Option<UnitRef>| match unit {
            Some(UnitRef::Player(id)) => self.players.get(id).map(|p| p.player.character),
            _ => None,
        };
        let (attacker, victim) = (character(from.filter(|f| *f != to)), character(Some(to)));
        if let Some(attacker) = attacker {
            self.parties.meter.record(attacker, None, applied, at);
            if kills {
                self.parties.meter.killed(attacker, side(to));
            }
        }
        if kills
            && let Some(victim) = victim
            && let Some(killer) = from.filter(|f| *f != to)
        {
            self.parties.meter.died(victim, side(killer));
        }
    }

    /// A request of the meter window of the player `id` (Phase 6 Task 9): the answer, at most one a second,
    /// goes to the player alone; a reset by the leader starts the whole party's counts again, one by another
    /// member changes nothing (official guide F 30901). A player in no party gets nothing.
    pub(in crate::instance) fn on_meter_request(
        &mut self,
        id: PlayerId,
        request: crate::party::meter::MeterRequest,
    ) {
        use crate::party::meter::{MeterRequest, sync};
        let now = self.tick_at;
        let at = self.meter_time();
        let Some((character, zone)) = self
            .players
            .get(id)
            .map(|placed| (placed.player.character, placed.player.server_zone))
        else {
            return;
        };
        let Some(view) = self.parties.view_of(character).cloned() else {
            return;
        };
        // Counted before the meter is kept, which looks at every member here (P9-412).
        if !self.party_request_allowed(character, now, "damage meter requests too fast") {
            return;
        }
        self.keep_meter();
        match request {
            MeterRequest::Reset => self.parties.meter.reset_by(character, &view, at),
            MeterRequest::Get => {
                if !self.parties.meter.answers(character, now) {
                    return;
                }
                let shown = self.parties.meter.snapshot(&view, at);
                let call = PartyCall::Meter(Box::new(sync(&shown, at, zone)));
                self.queue_party_calls(id, vec![call]);
            }
        }
    }
}
