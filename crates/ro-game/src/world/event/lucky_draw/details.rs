//! The details of the running lucky draw over the zone UDP (K363: the `never_sent` rows are built as far as their
//! wire and meaning allow): `GetLuckyDrawDetails` is answered with `Client_SetLuckyDrawDetails`, whose
//! `LuckyDrawSettings` the 17.0.1 SDK names (`docs/phase-9/re-p7-event-records-luckydraw-collectionrace-deathmatch.md`).
//!
//! **No recording holds either call** (`docs/phase-9/re-k359-luckydraw-capture-sweep.md`): the 17.0.0 and 17.0.1
//! windows ask the clan socket. So the answer is the round's own numbers in the SDK's form, and three choices are
//! ours (`guessed`, docs/phase-8/guessed-values.md): the start is the end less the draw's length; the participant
//! list goes out empty, because other players' identities do not leave the server (Phase 7 Task 30a); without a
//! running round every number is 0 and every list empty.
//!
//! **Gold** in a price or a prize is the Coin item 900000000 with the gold as its count, as on the clan socket.

use ro_content::ItemTable;
use ro_content::lucky_draw::{COIN_ITEM, PrizeLine};
use ro_db::EventRunId;
use ro_protocol::FString;
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::social_system_component_c::ClientSetLuckyDrawDetailsParams;
use ro_protocol::structs::{
    LuckyDrawParticipateItemGroupInfo, LuckyDrawParticipateItemInfo, LuckyDrawSettings,
};
use ro_util::ItemId;

use super::LuckyRound;

/// The group number of the price: it is no prize (`guessed`).
const PRICE_GROUP: i32 = 0;

/// One item line of a price or a prize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetailLine {
    /// The item; [`COIN_ITEM`] = gold.
    pub item: ItemId,
    /// Pieces, or the gold.
    pub count: i64,
    /// The item's own duration (its durability), as the clan socket's `DURATION`.
    pub duration: i32,
}

/// What the details window of the running round shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuckyDetails {
    /// The round, as the `EventSerial`.
    pub run: EventRunId,
    /// The most players.
    pub maximum_participants: u32,
    /// The players with a paid ticket.
    pub participants: u32,
    /// The most tickets of one player.
    pub maximum_tickets: u32,
    /// The prizes, so the most winners.
    pub winners: u32,
    /// The start of the sale, Unix seconds: the end less the draw's length (`guessed`).
    pub starts_at_s: i64,
    /// The end of the sale, Unix seconds.
    pub ends_at_s: i64,
    /// The length of the sale, seconds.
    pub duration_s: i64,
    /// The price of one ticket.
    pub price: Vec<DetailLine>,
    /// The prizes, the first drawn first.
    pub prizes: Vec<Vec<DetailLine>>,
}

fn small(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn line(item: ItemId, count: i64, items: &ItemTable) -> DetailLine {
    let duration = items.get(item).map_or(0, |def| def.item.duration);
    DetailLine {
        item,
        count,
        duration,
    }
}

impl LuckyDetails {
    /// The details of `round`, the occurrence `run`.
    pub fn of_round(run: EventRunId, round: &LuckyRound, items: &ItemTable) -> Self {
        const S_PER_MINUTE: i64 = 60;
        let draw = round.draw();
        let duration_s = i64::from(draw.duration_minutes).saturating_mul(S_PER_MINUTE);
        let ends_at_s = round.ends_at().as_second();
        let gold = (draw.price.gold > 0).then(|| line(COIN_ITEM, draw.price.gold, items));
        let price = gold
            .into_iter()
            .chain(
                draw.price
                    .items
                    .iter()
                    .map(|(item, pieces)| line(*item, *pieces, items)),
            )
            .collect();
        let prize = |lines: &Vec<PrizeLine>| {
            lines
                .iter()
                .map(|l| line(l.item, i64::from(l.count.get()), items))
                .collect::<Vec<_>>()
        };
        Self {
            run,
            maximum_participants: draw.maximum_participants,
            participants: small(round.participants()),
            maximum_tickets: draw.maximum_tickets_per_player,
            winners: small(draw.prizes.len()),
            starts_at_s: ends_at_s.saturating_sub(duration_s),
            ends_at_s,
            duration_s,
            price,
            prizes: draw.prizes.iter().map(prize).collect(),
        }
    }

    /// The answer to `GetLuckyDrawDetails`: the details, or without a running round the empty settings
    /// (`guessed`). `is_refresh` repeats the request's.
    pub fn write(details: Option<&Self>, is_refresh: bool) -> ClientSetLuckyDrawDetailsParams {
        let settings = details.map_or_else(empty_settings, Self::settings);
        ClientSetLuckyDrawDetailsParams {
            ld_settings: Some(settings),
            is_refresh,
        }
    }

    fn settings(&self) -> LuckyDrawSettings {
        LuckyDrawSettings {
            max_participants: narrow(i64::from(self.maximum_participants)),
            active_participants: narrow(i64::from(self.participants)),
            per_player_max_ticket: narrow(i64::from(self.maximum_tickets)),
            max_winner_count: narrow(i64::from(self.winners)),
            event_start_time: narrow(self.starts_at_s),
            event_end_time: narrow(self.ends_at_s),
            duration_time: narrow(self.duration_s),
            participants: Vec::new(),
            required_items: group(PRICE_GROUP, &self.price),
            winner_rewards_array: self
                .prizes
                .iter()
                .zip(1_i32..)
                .map(|(lines, number)| group(number, lines))
                .collect(),
            event_serial: FString::new(&self.run.0.to_string()),
        }
    }
}

/// An `i32` of the wire; a larger number is shown as the largest one.
fn narrow(number: i64) -> i32 {
    i32::try_from(number).unwrap_or(if number < 0 { i32::MIN } else { i32::MAX })
}

fn group(number: i32, lines: &[DetailLine]) -> LuckyDrawParticipateItemGroupInfo {
    LuckyDrawParticipateItemGroupInfo {
        reward_id: number,
        proc_item_array: lines
            .iter()
            .map(|line| LuckyDrawParticipateItemInfo {
                item_num: line.item.0,
                item_count: narrow(line.count),
                item_duration: line.duration,
                item_expiration: 0,
                item_rental: 0,
                item_flag: i32::from(u8::from(ItemFlag::ItemFlagNone)),
                is_nft_item: false,
            })
            .collect(),
    }
}

fn empty_settings() -> LuckyDrawSettings {
    LuckyDrawSettings {
        max_participants: 0,
        active_participants: 0,
        per_player_max_ticket: 0,
        max_winner_count: 0,
        event_start_time: 0,
        event_end_time: 0,
        duration_time: 0,
        participants: Vec::new(),
        required_items: group(PRICE_GROUP, &[]),
        winner_rewards_array: Vec::new(),
        event_serial: FString::new(""),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use std::num::NonZeroU32;
    use std::sync::Arc;

    use jiff::Timestamp;
    use ro_content::lucky_draw::{LuckyDraw, LuckyDrawId, TicketPrice};
    use ro_protocol::rep::{RepContext, Rpc};
    use ro_protocol::ue::ObjectRef;
    use ro_protocol::{DecodeError, EncodeError};
    use ro_util::CharacterId;

    use super::*;
    use crate::world::event::lucky_draw::StoredTicket;

    struct NoRefs;

    impl RepContext for NoRefs {
        fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
            Ok(())
        }
        fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
            Ok(())
        }
    }

    fn draw() -> LuckyDraw {
        LuckyDraw {
            id: LuckyDrawId(3),
            title: "Lucky Draw (21:00)".to_owned(),
            schedule_number: Some(3),
            ticket_cooldown_seconds: 10,
            minimum_participants: 1,
            maximum_participants: 10_000,
            maximum_tickets_per_player: 10,
            duration_minutes: 60,
            is_enabled: true,
            price: TicketPrice {
                gold: 500_000,
                items: [(ItemId(508_210_007), 50)].into(),
            },
            prizes: vec![
                vec![PrizeLine {
                    item: ItemId(385_166_000),
                    count: NonZeroU32::MIN,
                }];
                2
            ],
        }
    }

    fn round() -> LuckyRound {
        let tickets = [(7, 3), (9, 1)].map(|(character, tickets)| StoredTicket {
            character: CharacterId(character),
            tickets: NonZeroU32::new(tickets).unwrap(),
            paid: TicketPrice::default(),
        });
        let ends_at = Timestamp::from_second(1_800_003_600).unwrap();
        LuckyRound::open(Arc::new(draw()), ends_at, &tickets)
    }

    /// The round's numbers in the SDK's form: the price with the gold as the Coin, one group per prize from 1,
    /// and no player's identity.
    // covers: rpc:SocialSystemComponent_C.Client_SetLuckyDrawDetails
    #[test]
    fn the_details_carry_the_round_and_no_player() {
        let details = LuckyDetails::of_round(EventRunId(479), &round(), &ItemTable::default());
        let params = LuckyDetails::write(Some(&details), true);
        assert!(params.is_refresh);
        let settings = params.ld_settings.as_ref().unwrap();
        assert_eq!(
            (
                settings.max_participants,
                settings.active_participants,
                settings.per_player_max_ticket,
                settings.max_winner_count,
            ),
            (10_000, 2, 10, 2)
        );
        assert_eq!(
            (
                settings.event_start_time,
                settings.event_end_time,
                settings.duration_time
            ),
            (1_800_000_000, 1_800_003_600, 3_600)
        );
        assert!(settings.participants.is_empty());
        assert_eq!(settings.event_serial, FString::new("479"));
        let price: Vec<(i32, i32)> = settings
            .required_items
            .proc_item_array
            .iter()
            .map(|line| (line.item_num, line.item_count))
            .collect();
        assert_eq!(price, [(900_000_000, 500_000), (508_210_007, 50)]);
        assert_eq!(settings.required_items.reward_id, 0);
        let groups: Vec<i32> = settings
            .winner_rewards_array
            .iter()
            .map(|group| group.reward_id)
            .collect();
        assert_eq!(groups, [1, 2]);
        // The record writes: the engine's send rules accept it.
        let mut w = ro_bitstream::BitWriter::new();
        params.write_params(&mut w, &mut NoRefs).unwrap();
        assert!(w.num_bits() > 0);
    }

    /// Without a round the answer is the empty settings, never an unset struct.
    #[test]
    fn without_a_round_the_settings_are_empty() {
        let params = LuckyDetails::write(None, false);
        let settings = params.ld_settings.unwrap();
        assert_eq!(settings.max_participants, 0);
        assert!(settings.winner_rewards_array.is_empty());
        assert!(settings.required_items.proc_item_array.is_empty());
        assert!(!params.is_refresh);
    }

    #[test]
    fn a_number_beyond_the_wire_is_shown_as_the_largest() {
        assert_eq!(narrow(i64::MAX), i32::MAX);
        assert_eq!(narrow(i64::MIN), i32::MIN);
        assert_eq!(narrow(5), 5);
    }
}
