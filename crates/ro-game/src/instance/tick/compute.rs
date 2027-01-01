//! Compute phase of the tick (module `tick`): borrows the instance immutably and only collects
//! [`Effect`]s (R-ARCH-2).

use crate::effect::Effect;
use crate::instance::input::InputIndex;
use crate::instance::{Instance, InstanceInput, LeaveReason, TickPart};
use crate::movement::{Placement, PlacementKind, server_set_position};
use crate::teleport::gate;
use crate::unit::UnitRef;
use crate::zone::tcp_session::{self};
use std::time::Instant;

impl Instance {
    /// Compute phase: the regeneration ticks (Phase 3 Task 29), the instance's own input handling,
    /// the players' timers, the spawn queue (Task 18), the monster AI (Task 21), interest management
    /// (Task 14), then every system in order. Read-only: effects go to `out`, nothing else changes.
    pub fn compute(&self, now: Instant, out: &mut Vec<Effect>) {
        let _counts = self.compute_counted(now, out);
    }

    /// [`Self::compute`], returning the counts of the AI pass for the tick to record after apply.
    pub(super) fn compute_counted(
        &self,
        now: Instant,
        out: &mut Vec<Effect>,
    ) -> crate::ai::AiTickStats {
        // A premium that ended in this tick ends before apply reads it for anything else (Phase 4
        // Task 14); the compute phase below still sees it.
        self.mark(TickPart::Premiums);
        self.compute_premiums(out);
        self.mark(TickPart::Helpers);
        self.compute_helpers(now, out);
        self.mark(TickPart::Regeneration);
        // The regeneration ticks first (Task 29): their effects meet the state they were computed
        // from.
        self.compute_regen(now, out);
        self.mark(TickPart::Requests);
        self.compute_inputs(now, out);
        self.mark(TickPart::PlayerTimers);
        self.compute_player_timers(now, out);
        self.mark(TickPart::Trades);
        self.compute_trades(now, out);
        self.mark(TickPart::Spawns);
        self.compute_npcs(now, out);
        self.mark(TickPart::Loot);
        self.compute_loot(now, out);
        self.compute_pets(now, out);
        self.mark(TickPart::ItemExpiry);
        self.compute_item_expiry(now, out);
        self.mark(TickPart::Magic);
        self.compute_magic(now, out);
        self.mark(TickPart::MagicTypes);
        self.compute_magic_types(now, out);
        self.mark(TickPart::Buffs);
        self.compute_buffs(now, out);
        self.mark(TickPart::Ai);
        let ai_stats = self.compute_ai(now, out);
        self.mark(TickPart::Visibility);
        self.compute_visibility(now, out);
        self.mark(TickPart::Systems);
        for system in &self.systems {
            system.run(self, now, out);
        }
        // Whatever follows until the persist phase is the apply phase (`probe.rs`).
        self.mark(TickPart::Apply);
        ai_stats
    }

    /// Turns this tick's inputs into effects, in queue order.
    fn compute_inputs(&self, now: Instant, out: &mut Vec<Effect>) {
        for (index, input) in self.inputs.iter().enumerate() {
            let Some(input) = input else {
                continue;
            };
            self.mark_request(input);
            match input {
                InstanceInput::PlayerJoin(_) => out.push(Effect::Admit {
                    input: InputIndex::new(index),
                    start_time_s: self.start_time_s(now),
                    at: now,
                }),
                InstanceInput::PlayerLeave {
                    character,
                    admission,
                    reason,
                } => out.push(Effect::Leave {
                    character: *character,
                    admission: *admission,
                    reason: *reason,
                }),
                InstanceInput::ClanNationChanged {
                    character,
                    admission,
                } => out.push(Effect::ClanNationChanged {
                    character: *character,
                    admission: *admission,
                }),
                InstanceInput::Tcp {
                    character,
                    admission,
                    msg,
                } => {
                    tcp_session::on_message(self, *character, *admission, msg, now, out);
                }
                InstanceInput::UdpDetached { character, link } => out.push(Effect::DetachUdp {
                    character: *character,
                    link: *link,
                }),
                InstanceInput::Shutdown => {
                    tracing::info!(
                        players = self.players.len(),
                        reason = LeaveReason::InstanceShutdown.as_str(),
                        "instance shutting down"
                    );
                    out.push(Effect::LeaveAll {
                        reason: LeaveReason::InstanceShutdown,
                    });
                }
                // The UDP side (`zone::udp_join`), in queue order with joins and leaves.
                InstanceInput::UdpAttach(_) => out.push(Effect::AttachUdp {
                    input: InputIndex::new(index),
                }),
                InstanceInput::Udp { .. } => out.push(Effect::UdpDatagram {
                    input: InputIndex::new(index),
                    now,
                }),
                // Answered at the end of the tick (`replicate`).
                InstanceInput::LatencyProbe(_) => {}
                // Judged at the start of the apply phase (`policy`).
                InstanceInput::Violation { .. } | InstanceInput::SharedFault { .. } => {}
                // Taken at the start of the apply phase (`shop`).
                InstanceInput::TestShop { .. } => {}
                InstanceInput::BanNotice(notice) => out.push(Effect::BanNotice(notice.clone())),
                InstanceInput::DevSendPosition(dev) => {
                    self.compute_dev_send_position(InputIndex::new(index), dev, now, out);
                }
                InstanceInput::ChannelList(update) => {
                    out.push(Effect::ChannelList(update.clone()));
                }
                InstanceInput::Titles(update) => out.push(Effect::Titles(update.clone())),
                InstanceInput::Bonuses(update) => out.push(Effect::Bonuses(update.clone())),
                InstanceInput::Party(_) => out.push(Effect::Party(
                    crate::party::PartyEffect::Input(InputIndex::new(index)),
                )),
                InstanceInput::Event(_) => out.push(Effect::Event(
                    crate::instance::EventEffect::Input(InputIndex::new(index)),
                )),
                InstanceInput::Gm(order) => {
                    self.compute_gm(InputIndex::new(index), &order.action, now, out);
                }
                InstanceInput::ObserversOf(_) => out.push(Effect::ObserversReply {
                    input: InputIndex::new(index),
                }),
                InstanceInput::ShopPurchase(_) => out.push(Effect::ShopPurchase {
                    input: InputIndex::new(index),
                }),
                InstanceInput::ItemRecoveryClaim(_) => out.push(Effect::ItemRecoveryClaim {
                    input: InputIndex::new(index),
                }),
                // Taken by the social pass at the end of apply (`instance::social`).
                InstanceInput::Social(_) => {}
                InstanceInput::Transfer(_) | InstanceInput::Room(_) => {
                    out.push(Effect::TransferAnswered {
                        input: InputIndex::new(index),
                    })
                }
                // Taken at the end of apply (`instance::punished`).
                InstanceInput::Punished { .. } => {}
                InstanceInput::ItemTxnDone {
                    character,
                    txn,
                    result,
                } => out.push(Effect::ItemTxnDone {
                    character: *character,
                    txn: *txn,
                    result: *result,
                }),
                // Taken by the input phase.
                InstanceInput::RewardParked { .. }
                | InstanceInput::Dungeon(_)
                | InstanceInput::Spin(_) => {}
                InstanceInput::TradeDone { trade, result } => out.push(Effect::TradeDone {
                    trade: *trade,
                    result: *result,
                }),
                InstanceInput::DropLimitCounts { item, counts, own } => {
                    out.push(Effect::DropLimitCounts {
                        item: *item,
                        counts: *counts,
                        own: *own,
                    });
                }
            }
        }
    }

    /// The effects of a development correction candidate (Task 37): the entity's message, for a
    /// candidate that moves the pawn the server-side position set at the target with a re-seeded
    /// speed anchor (K94 P7), then the answer. A player without a connection gets only the answer:
    /// nothing would reach its client, so the server position must not change either.
    fn compute_dev_send_position(
        &self,
        input: InputIndex,
        dev: &crate::instance::DevSendPosition,
        now: Instant,
        out: &mut Vec<Effect>,
    ) {
        if let Some(id) = self.player_id(dev.character)
            && let Some(placed) = self.players.get(id)
            && placed.conn.is_some()
        {
            let unit = UnitRef::Player(id);
            out.push(Effect::SendTcp {
                unit,
                msg: placed
                    .player
                    .correction_candidate(dev.candidate, dev.selector, dev.target),
            });
            if dev.candidate.moves() {
                out.extend(server_set_position(
                    unit,
                    Placement::at(dev.target),
                    PlacementKind::dev(dev.selector),
                    now,
                ));
            }
        }
        out.push(Effect::DevReply { input });
    }

    /// Proposes what the deadlines the players keep bring at `now`: the end of a spawn protection
    /// (Task 38b, [`crate::player::Player::spawn_protection_due`]) and the expiry of worn gear
    /// (Phase 4 Task 12).
    fn compute_player_timers(&self, now: Instant, out: &mut Vec<Effect>) {
        let now_unix_s = self.unix_s();
        for (player, placed) in &self.players {
            if placed.player.spawn_protection_due(now) {
                out.push(Effect::EndSpawnProtection { player });
            }
            if placed.player.gear_expired(now_unix_s) {
                out.push(Effect::GearExpired { player });
            }
            // A leave that waited for the player's pending exchanges (handover barrier, Phase 3
            // Task 15) is proposed again every tick: apply carries it out once the last reply
            // arrived or the deadline passed.
            if let Some(reason) = placed.leaving_reason() {
                out.push(Effect::Leave {
                    character: placed.player.character,
                    admission: placed.admission,
                    reason,
                });
            }
            // An issued zone transfer (Phase 2 Task 27): the player leaves once `TeleportUserSucces`
            // had its time to reach the client.
            if let Some((_, since)) = placed.transfer.and_then(|t| t.issued)
                && now.saturating_duration_since(since) >= gate::TRANSFER_LEAVE_DELAY
            {
                out.push(Effect::Leave {
                    character: placed.player.character,
                    admission: placed.admission,
                    reason: LeaveReason::Transfer,
                });
            }
            // A transfer World never answered is given up (review M-5).
            if let Some(transfer) = placed.transfer
                && transfer.issued.is_none()
                && now.saturating_duration_since(transfer.requested_at)
                    >= gate::TRANSFER_ANSWER_TIMEOUT
            {
                out.push(Effect::TransferUnanswered { player });
            }
        }
    }
}
