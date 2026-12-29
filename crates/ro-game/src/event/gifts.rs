//! The gift window of an event room's result: `MMOPlayerState_C.GiftWidget(WinnerText, Description, Gift,
//! RoomType)`. The official server sends it at the end of an event room, just before the players leave
//! (one record in the session of 2026-12-26, at the end of the LandOfDespair event in zone 15000:
//! `docs/phase-9/re-g4-giftwidget-when-sent.md`); `Gift` is a list of `EventGift`
//! (`docs/phase-9/re-g3-g4-luckydraw-spinboard-gifts.md`).
//!
//! **What the recording does not show** (its texts are masked, its values not decoded) is ours, `guessed` and
//! registered in docs/phase-8/guessed-values.md: `WinnerText` is the winning team's name, or the winning
//! player's, and empty for a draw; `Description` is the event's name; the list holds the item lines the player
//! was paid now, gold, experience and points left out; a player paid no item gets no window.
//!
//! **The winners of the pool** (P9-556): `ModularPlayerCharacter_C.Client_GiveResultEventCompeteMatchReward(rewardList)`
//! carries one `EventCompleteMatchReward {PlayerName, rewardList}` per winner (live reflection,
//! `docs/phase-9/re-g1-2-competematchreward-eventgift.md`), its items as `ExchangeRewardItemInfo`, which has the
//! `Droprate` of a pool row. So it names the 0 to 3 players the room's pool paid (PN 11.0.0: "prizes will be
//! randomly distributed to 0-3 players in the room"), each with the line it won. `guessed`, registered in
//! docs/phase-8/guessed-values.md: that the list is the pool's winners; that every member inside the room gets it;
//! that a room whose pool paid nobody sends none; the name as a source text with an empty key; the four rune
//! slots locked, as a created item has them.

use ro_content::ItemTable;
use ro_content::event::reward::PoolLine;
use ro_db::{EventPayment, RewardContent, RewardItem};
use ro_protocol::FString;
use ro_protocol::enums::RoomType;
use ro_protocol::rpcs::mmo_player_state_c::GiftWidgetParams;
use ro_protocol::rpcs::modular_player_character_c::ClientGiveResultEventCompeteMatchRewardParams;
use ro_protocol::structs::{EventCompleteMatchReward, EventGift, ExchangeRewardItemInfo};
use ro_protocol::ue::SourceText;
use ro_util::CharacterId;

use super::script::Winner;
use crate::item::wire::runes_of;
use crate::player::RuneSlot;

/// The localization key of a player's name: none, it is no text of a table.
const NAME_KEY: &str = "";

/// One pool line as the client's reward list takes it.
fn won_item(line: &PoolLine) -> ExchangeRewardItemInfo {
    let reward = &line.line;
    ExchangeRewardItemInfo {
        item_num: reward.item.0,
        amount: i32::try_from(reward.amount).unwrap_or(i32::MAX),
        duration: reward.duration,
        remaining_rental_time: reward.remaining_rental_time,
        expiration_time: reward.expiration_time,
        b_flag: u8::from(reward.flag),
        rune_details: runes_of(&[RuneSlot::default(); 4]),
        droprate: i32::try_from(line.drop_rate).unwrap_or(i32::MAX),
    }
}

/// `Client_GiveResultEventCompeteMatchReward` naming each winner of the pool, by name, with the line it won.
pub fn pool_winners(
    winners: &[(String, PoolLine)],
) -> ClientGiveResultEventCompeteMatchRewardParams {
    let list = winners
        .iter()
        .map(|(name, line)| EventCompleteMatchReward {
            player_name: SourceText::literal(NAME_KEY, name),
            reward_list: vec![won_item(line)],
        })
        .collect();
    ClientGiveResultEventCompeteMatchRewardParams {
        reward_list: Some(list),
    }
}

/// The item lines of what each player is paid now; a player without one is left out.
pub fn gifts_of(payments: &[EventPayment]) -> Vec<(CharacterId, Vec<RewardItem>)> {
    payments
        .iter()
        .filter_map(|payment| {
            let items: Vec<RewardItem> = payment
                .lines
                .iter()
                .filter_map(|line| match line.content {
                    RewardContent::Item(item) => Some(item),
                    _ => None,
                })
                .collect();
            (!items.is_empty()).then_some((payment.character, items))
        })
        .collect()
}

/// `WinnerText`: the winning team's name, or the winning player's; empty when nobody won.
pub fn winner_text(
    winner: Option<Winner>,
    team_names: &[String; 2],
    player_name: impl Fn(CharacterId) -> Option<String>,
) -> String {
    match winner {
        Some(Winner::Team(team)) => usize::from(team)
            .checked_sub(1)
            .and_then(|index| team_names.get(index))
            .cloned()
            .unwrap_or_default(),
        Some(Winner::Player(character)) => player_name(character).unwrap_or_default(),
        Some(Winner::Draw | Winner::Nobody) | None => String::new(),
    }
}

fn gift(item: &RewardItem, items: &ItemTable) -> EventGift {
    let name = items
        .get(item.item)
        .map_or("", |def| def.item.name.as_str());
    EventGift {
        item_id: item.item.0,
        item_name: FString::new(name),
        count: item.count,
        duration: item.duration,
        expiration_time: item.expiration_time,
        b_flag: u8::try_from(item.flag).unwrap_or(0),
    }
}

/// The window of one player.
pub fn gift_widget(
    winner_text: &str,
    description: &str,
    room_type: RoomType,
    paid: &[RewardItem],
    items: &ItemTable,
) -> GiftWidgetParams {
    GiftWidgetParams {
        winner_text: Some(FString::new(winner_text)),
        description: Some(FString::new(description)),
        gift: Some(paid.iter().map(|item| gift(item, items)).collect()),
        room_type: Some(room_type),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use ro_db::{RewardBasis, RewardLineRow};
    use ro_util::ItemId;

    use super::*;

    fn item(id: i32, count: i32) -> RewardItem {
        RewardItem {
            item: ItemId(id),
            count,
            duration: 1,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: 0,
        }
    }

    fn payment(character: i64, contents: Vec<RewardContent>) -> EventPayment {
        EventPayment {
            character: CharacterId(character),
            basis: RewardBasis::default(),
            lines: contents
                .into_iter()
                .zip(1_i16..)
                .map(|(content, number)| RewardLineRow { number, content })
                .collect(),
        }
    }

    /// Only the item lines are shown, and a player paid no item gets no window.
    #[test]
    fn only_items_are_shown_and_only_to_who_got_one() {
        let paid = [
            payment(
                7,
                vec![
                    RewardContent::Gold(500),
                    RewardContent::Item(item(385_166_000, 2)),
                ],
            ),
            payment(9, vec![RewardContent::Experience(100)]),
        ];
        let shown = gifts_of(&paid);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].0, CharacterId(7));
        assert_eq!(shown[0].1, [item(385_166_000, 2)]);
    }

    /// P9-556: one entry per winner of the pool, its name and the one line it won with the row's rate.
    #[test]
    fn the_pool_winners_are_named_with_their_line() {
        use ro_content::ValueStatus;
        use ro_content::event::reward::RewardLine;
        use ro_protocol::enums::ItemFlag;
        let line = PoolLine {
            line: RewardLine {
                number: 6,
                item: ItemId(385_166_000),
                amount: 2,
                duration: 1,
                remaining_rental_time: 0,
                expiration_time: 0,
                flag: ItemFlag::ItemFlagNone,
                row_status: ValueStatus::Verified,
            },
            drop_rate: 2_000,
        };
        let record = pool_winners(&[("Bea".to_owned(), line)]);
        let list = record.reward_list.as_ref().unwrap();
        assert_eq!(list.len(), 1, "vacuum guard: one winner");
        assert_eq!(list[0].player_name.source, FString::new("Bea"));
        let items = &list[0].reward_list;
        assert_eq!(items.len(), 1);
        assert_eq!(
            (items[0].item_num, items[0].amount, items[0].droprate),
            (385_166_000, 2, 2_000)
        );
        assert!(pool_winners(&[]).reward_list.unwrap().is_empty());
    }

    #[test]
    fn the_winner_is_the_team_or_the_player() {
        let teams = ["Red".to_owned(), "Blue".to_owned()];
        let name = |character: CharacterId| (character == CharacterId(7)).then(|| "Bea".to_owned());
        assert_eq!(winner_text(Some(Winner::Team(2)), &teams, name), "Blue");
        assert_eq!(winner_text(Some(Winner::Team(3)), &teams, name), "");
        assert_eq!(winner_text(Some(Winner::Team(0)), &teams, name), "");
        assert_eq!(
            winner_text(Some(Winner::Player(CharacterId(7))), &teams, name),
            "Bea"
        );
        assert_eq!(winner_text(Some(Winner::Draw), &teams, name), "");
        assert_eq!(winner_text(None, &teams, name), "");
    }

    /// The record carries every field and writes under the engine's rules.
    // covers: rpc:MMOPlayerState_C.GiftWidget
    #[test]
    fn the_window_carries_the_gifts_and_the_room() {
        use ro_protocol::rep::{RepContext, Rpc};
        use ro_protocol::ue::ObjectRef;
        use ro_protocol::{DecodeError, EncodeError};
        struct NoRefs;
        impl RepContext for NoRefs {
            fn object_written(
                &mut self,
                _: &ObjectRef,
                _: &'static str,
            ) -> Result<(), EncodeError> {
                Ok(())
            }
            fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
                Ok(())
            }
        }
        let window = gift_widget(
            "Blue",
            "Land of Despair",
            RoomType::Event,
            &[item(385_166_000, 2)],
            &ItemTable::default(),
        );
        assert_eq!(window.winner_text, Some(FString::new("Blue")));
        assert_eq!(window.room_type, Some(RoomType::Event));
        let gifts = window.gift.as_ref().unwrap();
        assert_eq!(gifts.len(), 1);
        assert_eq!((gifts[0].item_id, gifts[0].count), (385_166_000, 2));
        let mut w = ro_bitstream::BitWriter::new();
        window.write_params(&mut w, &mut NoRefs).unwrap();
        assert!(w.num_bits() > 0);
    }
}
