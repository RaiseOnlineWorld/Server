//! The gold of the bank: c2s `BankaGoldIslemServer(bType, newGold, pTargetNpc)` and its answer s2c
//! `BankaGoldIslemClinet(Type, NewBankaGold, NewInvGold)`, a port of `BankaGoldIslemServer_Impl`
//! (`0x14577B930`, `docs/phase-4/re-bank.md`). Every request is answered: carried out with its own type
//! and both balances after it, refused with type 0 and both balances as they are (the client shows
//! that it cannot carry more gold, the one text it has for a refusal).

use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_util::Gold;

use super::{Refusal, admitted, may_deposit, planned, violation};
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::item::wire::ItemCall;
use crate::item::{TxnAction, TxnNotice};
use crate::npc_interaction::NpcActorRef;
use crate::player::{Player, PlayerError};
use crate::unit::PlayerId;
use crate::violation::{Severity, ViolationKind};
use crate::zone::channel_info::fact_u8;
use std::time::Instant;

/// What a gold request did, as its answer names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldMove {
    /// Out of the bank.
    Withdrawal,
    /// Into the bank.
    Deposit,
}

/// `Type` of a refused request.
const REFUSED: u8 = fact_u8(facts::UDP_BANK_GOLD_REFUSED);
/// `Type` of a withdrawal.
const WITHDRAW: u8 = fact_u8(facts::UDP_BANK_GOLD_WITHDRAW);
/// `Type` of a deposit.
const DEPOSIT: u8 = fact_u8(facts::UDP_BANK_GOLD_DEPOSIT);

impl GoldMove {
    /// The move `bType` asks for. The official handler takes every value but 1 for a deposit; the
    /// client sends 1 and 2 only, so any other value is refused here (R-PROTO-7).
    fn of(code: u8) -> Option<Self> {
        match code {
            WITHDRAW => Some(Self::Withdrawal),
            DEPOSIT => Some(Self::Deposit),
            _ => None,
        }
    }

    fn code(self) -> u8 {
        match self {
            Self::Withdrawal => WITHDRAW,
            Self::Deposit => DEPOSIT,
        }
    }
}

/// `BankaGoldIslemServer` of the player `who` (arena id `id`) at `now`: read-only, the instance applies
/// the effects (R-ARCH-2).
pub fn gold_request(
    who: &InstancePlayer,
    id: PlayerId,
    params: &pawn::BankaGoldIslemServerParams,
    view: &InstanceView<'_>,
    now: Instant,
) -> Vec<Effect> {
    let player = &who.player;
    let content = view.content();
    let cap = content.mechanics.gold_carry_cap();
    let npc = NpcActorRef(
        params
            .p_target_npc
            .clone()
            .unwrap_or_else(|| ObjectRef::new(0)),
    );
    let mut out = Vec::new();
    let outcome = GoldMove::of(params.b_type.unwrap_or(REFUSED))
        .ok_or(Refusal::Unexpected("a gold type no bank window sends"))
        .and_then(|kind| {
            let placed = admitted(who, &npc, view, now)?;
            if kind == GoldMove::Deposit {
                may_deposit(view)?;
            }
            let amount = i64::try_from(params.new_gold.unwrap_or(0))
                .ok()
                .filter(|amount| (1..=cap.0).contains(amount))
                .ok_or(Refusal::Silent("an amount of gold that cannot be moved"))?;
            let delta = match kind {
                GoldMove::Withdrawal => amount,
                GoldMove::Deposit => -amount,
            };
            Ok((
                TxnAction::BankGold {
                    delta,
                    bank: player.bank_money,
                    npc: placed.npc,
                },
                TxnNotice::BankGold(kind),
            ))
        })
        .and_then(|(action, notice)| planned(player, id, content, action, notice));
    match outcome {
        Ok(effect) => out.push(effect),
        Err(refusal) => {
            tracing::debug!(
                character_id = player.character.0,
                kind = params.b_type,
                amount = params.new_gold,
                ?refusal,
                "bank gold request refused"
            );
            if matches!(refusal, Refusal::Malformed(_) | Refusal::Unexpected(_)) {
                out.push(violation(
                    player,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "bank gold request no bank window sends",
                ));
            }
            match player.bank_gold_result(None) {
                Ok(params) => out.push(Effect::SendItemRpc {
                    player: id,
                    call: ItemCall::BankGold(params),
                }),
                Err(error) => tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "bank gold answer not written"
                ),
            }
        }
    }
    out
}

impl Player {
    /// `BankaGoldIslemClinet`: what was `done` (`None`: refused) and both balances as they are now.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a balance does not fit its field.
    pub fn bank_gold_result(
        &self,
        done: Option<GoldMove>,
    ) -> Result<pawn::BankaGoldIslemClinetParams, PlayerError> {
        let balance =
            |gold: Gold, field| u64::try_from(gold.0).map_err(|_| PlayerError::OutOfRange(field));
        Ok(pawn::BankaGoldIslemClinetParams {
            type_value: Some(done.map_or(REFUSED, GoldMove::code)),
            new_banka_gold: Some(balance(self.bank_money, "bank_money")?),
            new_inv_gold: Some(balance(self.gold, "gold")?),
        })
    }
}
