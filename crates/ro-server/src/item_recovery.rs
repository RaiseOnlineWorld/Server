//! The server side of the item windows on the clan socket (K319; `docs/data/tables/recoverable_item.md`): a
//! window's list is read from the database when it asks ([`RecoveryDesk::list`], K171), a claim goes to the
//! claimer's instance and is answered once its transaction committed or was refused ([`RecoveryDesk::claim`]).
//! The model is the web shop's purchase paid in the game (`web_shop.rs`, `InstanceInput::ShopPurchase`).
//!
//! The character is always the one the clan socket verified, never a name or id from the client. The claim
//! names a row by its number: it is looked up among the rows the windows would list now, so a row of another
//! character, a claimed row read before and a row too old never reach the instance as unclaimed; the instance
//! checks it again, and the database takes the mark once.
//!
//! The clan socket calls it through [`ro_social::RecoveryWindows`]
//! (`docs/phase-9/re-k319-item-recovery-reclamation.md`): the Gift of Reclamation window lists the items lost in
//! upgrades; the Item-recovery window lists the sold items and the lost items that can be reclaimed, and its buy
//! is the player's only reclaim (no player window sends `Server_RecoverItem`, the GM page's request). A lost
//! item can be reclaimed only when its item has a client recovery row (K341 (3),
//! [`ro_game::item_recovery::reclaim_terms`]): it is listed with the row's `RecovedCostPrice` and handed to the
//! instance with the row's terms, so the claim takes that fee in gold and gives the row's `RecoveredItemID`. A
//! lost item without such a row is not in the Item-recovery list, and a buy that names it is refused.

use std::future::Future;
use std::sync::Arc;

use futures::future::BoxFuture;

use jiff::Timestamp;
use ro_content::ContentHandle;
use ro_db::{DbError, RecoverableItem, RecoverableItems, RecoverableSource};
use ro_game::instance::InstanceInput;
use ro_game::item_recovery::{
    ClaimOrder, ClaimRefusal, ClaimReply, LISTED, ReclaimTerms, kept_after, reclaim_terms,
};
use ro_game::world::WorldHandle;
use ro_social::{BuyRefusal, RecoveryClaim, RecoveryEntry, RecoveryWindow, RecoveryWindows};
use ro_util::{CharacterId, Clock};
use tokio::sync::oneshot;

use crate::logging::subsystem;

/// Where a claim goes: the instance where its character plays.
pub trait RecoveryWorld: Send + Sync {
    /// Hands `order` to the instance where its character plays; `false` when it plays nowhere, or World or
    /// the instance did not take it (the order and its reply are dropped).
    fn send_claim(&self, order: ClaimOrder) -> impl Future<Output = bool> + Send;
}

impl RecoveryWorld for WorldHandle {
    async fn send_claim(&self, order: ClaimOrder) -> bool {
        let character = order.character;
        let handle = match self.instance_of(character).await {
            Ok(Some(handle)) => handle,
            Ok(None) => return false,
            Err(error) => {
                tracing::warn!(
                    target: subsystem::SOCIAL,
                    character_id = character.0,
                    %error,
                    "world did not answer a claim of a kept item"
                );
                return false;
            }
        };
        handle
            .tx
            .send(InstanceInput::ItemRecoveryClaim(Box::new(order)))
            .await
            .is_ok()
    }
}

/// The item windows' requests, served for the clan socket.
pub struct RecoveryDesk<W: RecoveryWorld, R: RecoverableItems> {
    world: Arc<W>,
    items: Arc<R>,
    /// The content of now: the recovery rows that make a lost item reclaimable (K341 (3)).
    content: ContentHandle,
    clock: Arc<dyn Clock>,
}

impl<W: RecoveryWorld, R: RecoverableItems> RecoveryDesk<W, R> {
    /// The desk over `world`, the kept items `items`, the content `content` and the injected clock.
    pub fn new(
        world: Arc<W>,
        items: Arc<R>,
        content: ContentHandle,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            world,
            items,
            content,
            clock,
        }
    }

    /// The oldest time served now (exclusive).
    fn kept_after(&self) -> Result<Timestamp, DbError> {
        Timestamp::from_millisecond(self.clock.unix_millis())
            .ok()
            .and_then(kept_after)
            .ok_or(DbError::StoredValue("server clock"))
    }

    /// What the window of `source` lists for `character` now: the newest [`LISTED`] rows still served,
    /// claimed ones included.
    ///
    /// # Errors
    /// The database's.
    pub async fn list(
        &self,
        character: CharacterId,
        source: RecoverableSource,
    ) -> Result<Vec<RecoverableItem>, DbError> {
        let after = self.kept_after()?;
        self.items.kept(character, source, after, LISTED).await
    }

    /// The rows the Item-recovery window lists for `character` now, each with the terms of its reclaim (`None`
    /// for a sold row): the sold rows and the lost rows that have a recovery row (K341 (3)), newest first, at
    /// most [`LISTED`].
    ///
    /// # Errors
    /// The database's.
    pub async fn buyable(
        &self,
        character: CharacterId,
    ) -> Result<Vec<(RecoverableItem, Option<ReclaimTerms>)>, DbError> {
        let sold = self.list(character, RecoverableSource::Sold).await?;
        let lost = self
            .list(character, RecoverableSource::LostInUpgrade)
            .await?;
        let content = self.content.snapshot();
        let mut rows: Vec<(RecoverableItem, Option<ReclaimTerms>)> = sold
            .into_iter()
            .map(|row| (row, None))
            .chain(lost.into_iter().filter_map(|row| {
                let terms = reclaim_terms(&content.item_services, &row)?;
                Some((row, Some(terms)))
            }))
            .collect();
        rows.sort_by(|(a, _), (b, _)| b.kept_at.cmp(&a.kept_at).then(b.id.cmp(&a.id)));
        rows.truncate(usize::try_from(LISTED).unwrap_or(usize::MAX));
        Ok(rows)
    }

    /// The claim of the row `id` by `character`, a row of the Item-recovery window's list now: a sold row is
    /// bought back for its own price, a lost row reclaimed on its recovery row's terms. Answered once the
    /// instance's transaction committed or was refused.
    pub async fn claim(&self, character: CharacterId, id: i64) -> ClaimReply {
        let rows = match self.buyable(character).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(
                    target: subsystem::SOCIAL,
                    character_id = character.0,
                    %error,
                    "the kept items could not be read for a claim"
                );
                return ClaimReply::Refused(ClaimRefusal::Failed);
            }
        };
        let Some((entry, terms)) = rows.into_iter().find(|(row, _)| row.id == id) else {
            return ClaimReply::Refused(ClaimRefusal::NotKept);
        };
        self.hand(character, entry, terms).await
    }

    /// Hands the claim of `entry` by `character` to its instance and waits for the answer.
    async fn hand(
        &self,
        character: CharacterId,
        entry: RecoverableItem,
        terms: Option<ReclaimTerms>,
    ) -> ClaimReply {
        let (reply, answer) = oneshot::channel();
        let order = ClaimOrder {
            character,
            entry,
            terms,
            reply,
        };
        if !self.world.send_claim(order).await {
            return ClaimReply::NotHere;
        }
        // A dropped answer: the instance ended or the player left, the outcome is not known.
        answer.await.unwrap_or(ClaimReply::Unknown)
    }
}

/// A kept row as the windows show it; `terms`: its reclaim's, whose fee is the price of a lost row.
fn entry(row: &RecoverableItem, terms: Option<&ReclaimTerms>) -> RecoveryEntry {
    RecoveryEntry {
        id: row.id,
        item_id: row.kept.item.item_id,
        amount: row.kept.item.amount,
        price: terms.map_or(row.kept.price, |terms| terms.fee.0),
        claimed: row.claimed_at.is_some(),
    }
}

/// The answer of a claim as the clan socket tells and logs it.
fn claim_of(reply: ClaimReply) -> RecoveryClaim {
    match reply {
        ClaimReply::Claimed => RecoveryClaim::Claimed,
        ClaimReply::Refused(refusal) => RecoveryClaim::Refused(buy_refusal(refusal)),
        ClaimReply::NotHere => RecoveryClaim::NotHere,
        ClaimReply::Unknown => RecoveryClaim::Unknown,
    }
}

/// A refused claim as the clan socket sees it.
fn buy_refusal(refusal: ClaimRefusal) -> BuyRefusal {
    match refusal {
        ClaimRefusal::Busy => BuyRefusal::Busy,
        ClaimRefusal::NotCommitted => BuyRefusal::NotCommitted,
        ClaimRefusal::NotKept => BuyRefusal::NotKept,
        ClaimRefusal::Claimed => BuyRefusal::Claimed,
        ClaimRefusal::TooOld => BuyRefusal::TooOld,
        ClaimRefusal::NotEnoughGold => BuyRefusal::NotEnoughGold,
        ClaimRefusal::NoRoom => BuyRefusal::NoRoom,
        ClaimRefusal::Unusable => BuyRefusal::Unusable,
        ClaimRefusal::NeedsPremium => BuyRefusal::NeedsPremium,
        ClaimRefusal::Failed => BuyRefusal::Failed,
    }
}

impl<W, R> RecoveryWindows for RecoveryDesk<W, R>
where
    W: RecoveryWorld + 'static,
    R: RecoverableItems + 'static,
{
    fn rows(
        &self,
        character: i64,
        window: RecoveryWindow,
    ) -> BoxFuture<'_, Option<Vec<RecoveryEntry>>> {
        Box::pin(async move {
            let character_id = CharacterId(character);
            let listed = match window {
                RecoveryWindow::ItemRecovery => self.buyable(character_id).await.map(|rows| {
                    rows.iter()
                        .map(|(row, terms)| entry(row, terms.as_ref()))
                        .collect()
                }),
                RecoveryWindow::FailedPool => self
                    .list(character_id, RecoverableSource::LostInUpgrade)
                    .await
                    .map(|rows| rows.iter().map(|row| entry(row, None)).collect()),
            };
            match listed {
                Ok(rows) => Some(rows),
                Err(error) => {
                    tracing::warn!(
                        target: subsystem::SOCIAL,
                        character_id = character,
                        %error,
                        "the kept items could not be read for a window"
                    );
                    None
                }
            }
        })
    }

    fn buy_back(&self, character: i64, id: i64) -> BoxFuture<'_, RecoveryClaim> {
        Box::pin(async move { claim_of(self.claim(CharacterId(character), id).await) })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use std::future::Future;
    use std::sync::{Arc, Mutex};

    use jiff::Timestamp;
    use ro_content::test_support::ContentBuilder;
    use ro_content::{ContentHandle, ItemRecovery};
    use ro_db::{
        DbError, ItemRune, KeptItem, NewItemRow, RecoverableItem, RecoverableItems,
        RecoverableSource,
    };
    use ro_game::item_recovery::{ClaimOrder, ClaimRefusal, ClaimReply, LISTED, ReclaimTerms};
    use ro_protocol::enums::ItemFlag;
    use ro_util::{CharacterId, ClientBuild, Gold, ItemId, ManualClock};

    use ro_social::{BuyRefusal, RecoveryClaim, RecoveryEntry, RecoveryWindow, RecoveryWindows};

    use super::{RecoveryDesk, RecoveryWorld, buy_refusal};

    /// The clock: 1,800,000,000 s; seven days before it, the oldest time served.
    const NOW_S: i64 = 1_800_000_000;
    const SEVEN_DAYS_S: i64 = 604_800;
    const HERO: CharacterId = CharacterId(10);

    /// An item without a recovery row.
    const PLAIN: i32 = 120_010_041;
    /// The build's one recovery row (K341 (3)): [`BOUND`] soulbound back as [`FREED`] for [`FEE`] gold.
    const BOUND: i32 = 121_210_047;
    const FREED: i32 = 121_210_046;
    const FEE: i64 = 50_000;
    /// The guessed price a lost row is kept with: never what its reclaim costs.
    const KEPT_PRICE: i64 = 300;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    fn soulbound() -> i16 {
        i16::from(u8::from(ItemFlag::ItemFlagSoulbound))
    }

    /// A row of [`PLAIN`] kept an hour ago.
    fn row(id: i64, source: RecoverableSource) -> RecoverableItem {
        RecoverableItem {
            id,
            kept: KeptItem {
                source,
                item: NewItemRow {
                    serial: 40 + id,
                    item_id: PLAIN,
                    amount: 1,
                    duration: 100,
                    remaining_rental_time: 0,
                    expires_at: None,
                    item_flag: 0,
                    is_test_shop_item: false,
                    runes: [ItemRune::default(); 4],
                },
                sale_price: if source == RecoverableSource::Sold {
                    KEPT_PRICE
                } else {
                    0
                },
                price: KEPT_PRICE,
            },
            kept_at: at(NOW_S - 3_600),
            claimed_at: None,
        }
    }

    /// A lost [`BOUND`] soulbound, which its recovery row reclaims, kept `ago_s` seconds ago.
    fn reclaimable(id: i64, ago_s: i64) -> RecoverableItem {
        let mut lost = row(id, RecoverableSource::LostInUpgrade);
        lost.kept.item.item_id = BOUND;
        lost.kept.item.item_flag = soulbound();
        lost.kept_at = at(NOW_S - ago_s);
        lost
    }

    /// The terms of [`reclaimable`] rows.
    fn terms() -> ReclaimTerms {
        ReclaimTerms {
            item: ItemId(BOUND),
            flag: ItemFlag::ItemFlagSoulbound,
            recovered: ItemId(FREED),
            recovered_flag: ItemFlag::ItemFlagNone,
            fee: Gold(FEE),
            needs_premium: false,
        }
    }

    /// The content with the build's one recovery row.
    fn content() -> ContentHandle {
        let content = ContentBuilder::new(ClientBuild::new(ro_protocol::CLIENT_BUILD).unwrap())
            .item_recovery(ItemRecovery {
                asset: "/Game/Test/ItemRecoverModule/SoulBound.SoulBound".to_owned(),
                item: ItemId(BOUND),
                flag: ItemFlag::ItemFlagSoulbound,
                recovered: ItemId(FREED),
                recovered_flag: ItemFlag::ItemFlagNone,
                price: Gold(FEE),
                needs_premium: false,
            })
            .build()
            .unwrap();
        ContentHandle::new(content)
    }

    /// Kept rows of [`HERO`]; every read is noted.
    #[derive(Default)]
    struct Kept {
        rows: Vec<RecoverableItem>,
        reads: Mutex<Vec<(CharacterId, RecoverableSource, Timestamp, i64)>>,
    }

    impl RecoverableItems for Kept {
        fn kept(
            &self,
            character: CharacterId,
            source: RecoverableSource,
            kept_after: Timestamp,
            limit: i64,
        ) -> impl Future<Output = Result<Vec<RecoverableItem>, DbError>> + Send {
            self.reads
                .lock()
                .unwrap()
                .push((character, source, kept_after, limit));
            let rows = self
                .rows
                .iter()
                .filter(|r| character == HERO && r.kept.source == source && r.kept_at > kept_after)
                .cloned()
                .collect();
            async move { Ok(rows) }
        }
    }

    /// How the fake world treats a claim.
    #[derive(Clone, Copy)]
    enum Plays {
        /// The character plays nowhere.
        Nowhere,
        /// Its instance answers this.
        Answers(ClaimReply),
        /// Its instance ends before it answers.
        Ends,
    }

    struct World {
        plays: Plays,
        /// Each order's claimer, row and terms.
        orders: Mutex<Vec<(CharacterId, RecoverableItem, Option<ReclaimTerms>)>>,
    }

    impl RecoveryWorld for World {
        fn send_claim(&self, order: ClaimOrder) -> impl Future<Output = bool> + Send {
            self.orders
                .lock()
                .unwrap()
                .push((order.character, order.entry.clone(), order.terms));
            let taken = match self.plays {
                Plays::Nowhere => false,
                Plays::Answers(reply) => {
                    let _ = order.reply.send(reply);
                    true
                }
                Plays::Ends => {
                    drop(order);
                    true
                }
            };
            async move { taken }
        }
    }

    /// A desk over `rows` of [`HERO`].
    fn desk_of(plays: Plays, rows: Vec<RecoverableItem>) -> RecoveryDesk<World, Kept> {
        let world = World {
            plays,
            orders: Mutex::new(Vec::new()),
        };
        RecoveryDesk::new(
            Arc::new(world),
            Arc::new(Kept {
                rows,
                ..Kept::default()
            }),
            content(),
            Arc::new(ManualClock::new(NOW_S * 1_000)),
        )
    }

    /// The sold row 5 and the lost rows 6 (no recovery row) and 7 (reclaimable, the newest).
    fn desk(plays: Plays) -> RecoveryDesk<World, Kept> {
        desk_of(
            plays,
            vec![
                row(5, RecoverableSource::Sold),
                row(6, RecoverableSource::LostInUpgrade),
                reclaimable(7, 1_800),
            ],
        )
    }

    #[tokio::test]
    async fn a_window_lists_its_source_since_seven_days_at_most_fifty() {
        let desk = desk(Plays::Nowhere);
        let sold = desk.list(HERO, RecoverableSource::Sold).await.unwrap();
        assert_eq!(sold, [row(5, RecoverableSource::Sold)]);
        let lost = desk
            .list(HERO, RecoverableSource::LostInUpgrade)
            .await
            .unwrap();
        assert_eq!(
            lost,
            [
                row(6, RecoverableSource::LostInUpgrade),
                reclaimable(7, 1_800)
            ]
        );
        assert_eq!(LISTED, 50);
        assert_eq!(
            *desk.items.reads.lock().unwrap(),
            [
                (HERO, RecoverableSource::Sold, at(NOW_S - SEVEN_DAYS_S), 50),
                (
                    HERO,
                    RecoverableSource::LostInUpgrade,
                    at(NOW_S - SEVEN_DAYS_S),
                    50
                ),
            ]
        );
    }

    #[tokio::test]
    async fn the_item_recovery_list_holds_the_sold_and_the_reclaimable_lost_rows_newest_first() {
        let desk = desk(Plays::Nowhere);
        let rows = desk.buyable(HERO).await.unwrap();
        assert_eq!(
            rows,
            [
                (reclaimable(7, 1_800), Some(terms())),
                (row(5, RecoverableSource::Sold), None),
            ],
            "the lost row 6 has no recovery row: not listed"
        );

        // At most fifty, the newest of both sources.
        let mut many = Vec::new();
        for n in 0..30 {
            let mut sold = row(100 + n, RecoverableSource::Sold);
            sold.kept_at = at(NOW_S - 1_000 - 2 * n);
            many.push(sold);
            many.push(reclaimable(200 + n, 1_001 + 2 * n));
        }
        let rows = desk_of(Plays::Nowhere, many).buyable(HERO).await.unwrap();
        assert_eq!(rows.len(), 50);
        assert_eq!(
            rows.iter().take(4).map(|(r, _)| r.id).collect::<Vec<_>>(),
            [100, 200, 101, 201]
        );
        assert_eq!(
            rows.last().map(|(r, _)| r.id),
            Some(224),
            "the 25th of each"
        );
    }

    #[tokio::test]
    async fn a_claim_of_a_listed_row_goes_to_the_instance_with_its_terms_and_its_answer_comes_back()
    {
        for (id, entry, terms) in [
            (5, row(5, RecoverableSource::Sold), None),
            (7, reclaimable(7, 1_800), Some(terms())),
        ] {
            let desk = desk(Plays::Answers(ClaimReply::Claimed));
            assert_eq!(desk.claim(HERO, id).await, ClaimReply::Claimed);
            assert_eq!(
                *desk.world.orders.lock().unwrap(),
                [(HERO, entry, terms)],
                "row {id}"
            );
        }
        let refused = ClaimReply::Refused(ClaimRefusal::NotEnoughGold);
        assert_eq!(desk(Plays::Answers(refused)).claim(HERO, 7).await, refused);
    }

    #[tokio::test]
    async fn a_row_not_listed_never_reaches_the_instance() {
        let desk = desk(Plays::Answers(ClaimReply::Claimed));
        for (what, character, id) in [
            ("no such row", HERO, 8),
            ("a lost item without a recovery row (K341 (3))", HERO, 6),
            ("another character's sold row", CharacterId(11), 5),
            ("another character's reclaimable row", CharacterId(11), 7),
        ] {
            assert_eq!(
                desk.claim(character, id).await,
                ClaimReply::Refused(ClaimRefusal::NotKept),
                "{what}"
            );
        }
        assert!(desk.world.orders.lock().unwrap().is_empty());
        // Vacuum guard: the claimer's own row of the same desk is handed on.
        assert_eq!(desk.claim(HERO, 7).await, ClaimReply::Claimed);
    }

    #[tokio::test]
    async fn a_claimer_who_plays_nowhere_or_whose_instance_ends_is_told_so() {
        assert_eq!(
            desk(Plays::Nowhere).claim(HERO, 5).await,
            ClaimReply::NotHere
        );
        assert_eq!(desk(Plays::Ends).claim(HERO, 5).await, ClaimReply::Unknown);
    }

    #[tokio::test]
    async fn the_clan_socket_sees_each_window_its_rows_as_entries() {
        let desk = desk(Plays::Nowhere);
        let seen = |id: i64, item_id: i32, price: i64, claimed: bool| RecoveryEntry {
            id,
            item_id,
            amount: 1,
            price,
            claimed,
        };
        assert_eq!(
            desk.rows(HERO.0, RecoveryWindow::ItemRecovery).await,
            Some(vec![
                seen(7, BOUND, FEE, false),
                seen(5, PLAIN, KEPT_PRICE, false)
            ]),
            "the reclaim's fee, not the row's guessed price"
        );
        assert_eq!(
            desk.rows(HERO.0, RecoveryWindow::FailedPool).await,
            Some(vec![
                seen(6, PLAIN, KEPT_PRICE, false),
                seen(7, BOUND, KEPT_PRICE, false)
            ]),
            "the pool lists every loss"
        );
        // Another character sees none of them.
        assert_eq!(
            desk.rows(11, RecoveryWindow::ItemRecovery).await,
            Some(Vec::new())
        );
        // A claimed row shows as claimed (vacuum guard of the flag).
        let mut claimed = reclaimable(7, 1_800);
        claimed.claimed_at = Some(at(NOW_S - 60));
        let claimed_desk = desk_of(Plays::Nowhere, vec![claimed]);
        assert_eq!(
            claimed_desk
                .rows(HERO.0, RecoveryWindow::ItemRecovery)
                .await,
            Some(vec![seen(7, BOUND, FEE, true)])
        );
        assert_eq!(
            claimed_desk.rows(HERO.0, RecoveryWindow::FailedPool).await,
            Some(vec![seen(7, BOUND, KEPT_PRICE, true)])
        );
    }

    #[tokio::test]
    async fn the_clan_socket_gets_every_claim_answer() {
        let refused = ClaimReply::Refused(ClaimRefusal::NotEnoughGold);
        for (plays, expected) in [
            (Plays::Answers(ClaimReply::Claimed), RecoveryClaim::Claimed),
            (
                Plays::Answers(refused),
                RecoveryClaim::Refused(BuyRefusal::NotEnoughGold),
            ),
            (Plays::Nowhere, RecoveryClaim::NotHere),
            (Plays::Ends, RecoveryClaim::Unknown),
        ] {
            assert_eq!(desk(plays).buy_back(HERO.0, 5).await, expected);
        }
        // A row the window does not list never reaches the instance.
        let desk = desk(Plays::Answers(ClaimReply::Claimed));
        for (character, id) in [(11, 5), (HERO.0, 6)] {
            assert_eq!(
                desk.buy_back(character, id).await,
                RecoveryClaim::Refused(BuyRefusal::NotKept)
            );
        }
        assert!(desk.world.orders.lock().unwrap().is_empty());
    }

    #[test]
    fn every_claim_refusal_keeps_its_label_on_the_clan_socket() {
        let all = [
            ClaimRefusal::Busy,
            ClaimRefusal::NotCommitted,
            ClaimRefusal::NotKept,
            ClaimRefusal::Claimed,
            ClaimRefusal::TooOld,
            ClaimRefusal::NotEnoughGold,
            ClaimRefusal::NoRoom,
            ClaimRefusal::Unusable,
            ClaimRefusal::NeedsPremium,
            ClaimRefusal::Failed,
        ];
        assert_eq!(all.len(), 10, "vacuum guard");
        for refusal in all {
            assert_eq!(buy_refusal(refusal).as_str(), refusal.as_str());
        }
    }
}
