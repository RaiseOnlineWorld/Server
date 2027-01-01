//! Why items or gold change and who the other side is, as the economy log names them
//! (`docs/data/tables/economy_log.md` section 2, K133).
//!
//! **The reasons of Phase 5** (its plan, Task 3 step 3b), one place for the five tasks that use them. The
//! client's own enums name every one of them, so no server reason was added:
//!
//! | Use | Reason | Gain | Removal | Gold |
//! |---|---|---|---|---|
//! | Quest: the accept (T9b) and the turn-in (T11) | [`EconomyReason::Quest`] | `QuestDrop` | `DeleteOperationQuest` | `Guest`, either way (read as "Quest", `guessed`) |
//! | Rune socket (T3) | [`EconomyReason::RUNE`] | `ChangeItemModule` | `DeleteOperationItemExchange` | `RuneCost`, a loss |
//! | Skill quest (T16) | [`EconomyReason::SkillQuest`] | – | `DeleteOperationQuest` (`guessed`) | `Skill`, a loss (`guessed`) |
//! | Quest slot teleport (T18) | `ItemRemoval`, or `Gold` when it costs coins | – | `DeleteOperationQuest` (2, the official body's) | `GateTeleport` (15, the official body's), a loss |
//! | Gathering (T15b) | [`EconomyReason::GATHERING`] | `ObjectDrop` | – | – |
//!
//! A quest or skill quest that moves neither item nor gold writes no row and carries no reason
//! ([`EconomyReason::fits`] refuses it).

use std::num::NonZeroI64;

use ro_content::CashShopProductId;
use ro_db::LogCounterpart;
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, EconomyCounterpartKind,
    ServerEconomyReason,
};
use ro_util::{CharacterId, ClanId, NpcId};

/// The other side of an exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counterpart {
    /// No other side.
    None,
    /// An NPC (a shop).
    Npc(NpcId),
    /// The ground (a loot box, a dropped item).
    Ground,
    /// A GM or the admin API.
    Gm,
    /// The open test shop (K55, K59).
    TestShop,
    /// Another player (a trade, Phase 4 Task 10).
    Player(CharacterId),
    /// The web shop, by the product bought (Phase 4 Task 28).
    CashShop(CashShopProductId),
    /// A clan; a new one has no number yet (Phase 6 Task 4).
    Clan(Option<ClanId>),
    /// A listing of the market, by its number; an entry of the box may not know it (Phase 6 Task 15).
    Market(Option<i64>),
    /// The other side of a sale at a stall its owner stands behind (Phase 6 Task 16a).
    Merchant(CharacterId),
}

impl Counterpart {
    /// The counterpart columns of a log row: nothing for no other side, kind and id for an NPC,
    /// the kind alone for the ground, a GM and the test shop, kind and character id for a player
    /// (`economy_log.md` section 2).
    pub fn log(self) -> Option<LogCounterpart> {
        let (kind, id) = match self {
            Self::None => return None,
            Self::Npc(npc) => (EconomyCounterpartKind::Npc, Some(i64::from(npc.0))),
            Self::Ground => (EconomyCounterpartKind::Ground, None),
            Self::Gm => (EconomyCounterpartKind::Gm, None),
            Self::TestShop => (EconomyCounterpartKind::TestShop, None),
            Self::Player(character) => (EconomyCounterpartKind::Player, Some(character.0)),
            Self::CashShop(product) => {
                (EconomyCounterpartKind::CashShop, Some(i64::from(product.0)))
            }
            Self::Clan(clan) => (
                EconomyCounterpartKind::Clan,
                clan.map(|clan| i64::from(clan.0)),
            ),
            Self::Market(listing) => (EconomyCounterpartKind::Market, listing),
            Self::Merchant(character) => (EconomyCounterpartKind::Merchant, Some(character.0)),
        };
        Some(LogCounterpart {
            kind: u8::from(kind),
            id,
        })
    }
}

/// Why items or gold change, as the economy log names it. The client enums are used wherever one
/// names the reason; a server reason exists only where none does (K133).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EconomyReason {
    /// A gold change with no item (`EGoldLossType`; the sign of the change is the direction).
    Gold(EGoldLossType),
    /// Items gained (`EGiveItemType`).
    ItemGain(EGiveItemType),
    /// Items removed (`EItemDeleteOperationType`).
    ItemRemoval(EItemDeleteOperationType),
    /// A reason no client enum names (`ServerEconomyReason`, codes from 1000).
    Server(ServerEconomyReason),
    /// Items given and received in one exchange (a chest opened for its lots, Phase 3 Task 30):
    /// each item row takes the code of its own sign (`economy_log.md` §2, M7: a gain is an
    /// `EGiveItemType`, a removal an `EItemDeleteOperationType`); no gold.
    ItemExchange {
        /// The reason of the items received.
        gain: EGiveItemType,
        /// The reason of the items given.
        removal: EItemDeleteOperationType,
    },
    /// An item service changes the owner's items, for a fee or without one (cross exchange, recovery
    /// and item combine, Phase 4 Task 11c, [`super::service`]): the items given are removed, the item
    /// received may be missing (a combination that failed). Each row takes the code of its own sign,
    /// like [`Self::ItemExchange`]; the gold row names the service.
    ItemService {
        /// The reason of the item received.
        gain: EGiveItemType,
        /// The reason of the items given.
        removal: EItemDeleteOperationType,
        /// The reason of the fee; `None` for a service that takes no gold.
        fee: Option<EGoldLossType>,
    },
    /// A craft or a dismantling (Phase 4 Task 32, [`crate::craft`]): what is used up is removed, what is
    /// made is received, the price is paid. A recipe may ask for no item.
    Profession {
        /// The reason of the items received.
        gain: EGiveItemType,
        /// The reason of the items used up.
        removal: EItemDeleteOperationType,
        /// The reason of the price.
        fee: EGoldLossType,
    },
    /// An upgrade attempt (Phase 4 Task 11b): the materials and the old item are removed
    /// (`DeleteOperationUpgrade`), the new item is received (`ServerEconomyReason::ItemUpgraded`: no
    /// client enum names it), and the fee is paid (`EGoldLossType::ItemUpgrade`).
    Upgrade,
    /// A trade between two players (Phase 4 Task 10): what is received is `EGiveItemType::Trade`, what is
    /// given `ServerEconomyReason::TradeGiven` (no member of `EItemDeleteOperationType` names it), the
    /// gold of either direction `EGoldLossType::TradeGold`.
    Trade,
    /// A web shop purchase (Phase 4 Task 28): its items are `EGiveItemType::ShopingMall`, what it
    /// pays (gold, Rise Cash, Action Points) `ServerEconomyReason::CashShopPurchase` (no member of
    /// `EGoldLossType` names the shop).
    CashShop,
    /// A kept item bought back (K319, [`crate::item_recovery`]): its price is paid
    /// (`EGoldLossType::ItemRecoveryModule`) when it is claimed, and the item is received
    /// (`EGiveItemType::ItemRecoveryModule`) when it is taken out of the Auction House box it arrives in
    /// (official forum F 31073); nothing is removed. Both codes are client enums that name the item recovery;
    /// that the official window writes them is guessed.
    ItemRecovery,
    /// A reward of an event or a daily system (Phase 7 Task 7, [`crate::reward`]): items and gold received,
    /// nothing given. Its action points are logged under the gold's reason.
    Reward {
        /// The reason of the items.
        gain: EGiveItemType,
        /// The reason of the gold.
        gold: EGoldLossType,
    },
    /// An awakening (Phase 4 Task 27, [`crate::awake`]): the items it costs are removed
    /// (`DeleteOperationAwakeningLevelChange`) and its fee is paid (`EGoldLossType::AwakeningLevelChange`);
    /// nothing is received.
    Awakening,
    /// A quest, at its accept (the item to deliver) or its turn-in (Phase 5 Tasks 9b and 11): what is
    /// received is `EGiveItemType::QuestDrop`, what is given
    /// `EItemDeleteOperationType::DeleteOperationQuest`, the gold of either direction
    /// `EGoldLossType::Guest` (read as "Quest", `guessed`). Any one of the three is enough.
    Quest,
    /// A skill opened by its quest (Phase 5 Task 16): its items are removed (`DeleteOperationQuest`) and
    /// its gold is paid (`EGoldLossType::Skill`), both `guessed`; nothing is received.
    SkillQuest,
    /// Tickets of the lucky draw (Phase 7 Task 30a): their price in items is removed
    /// (`DeleteOperationLuckyDraw`), in gold paid (`EGoldLossType::LuckyDraw`), either or both.
    LuckyTicket,
    /// Goods bought at a hired merchant (Phase 6 Task 15, [`crate::social::market`]): they are
    /// `EGiveItemType::AuctionHouse`, the price is `EGoldLossType::Pazar`.
    MarketPurchase,
    /// The gold of sold goods, taken out of the box (Phase 6 Task 15): two rows, the whole price as
    /// `EGoldLossType::Pazar` and what was taken of it as `ServerEconomyReason::MarketTax`.
    MarketSold {
        /// The tax, not negative.
        tax: i64,
    },
    /// A purchase from an NPC that paid the kingdom's tax on top of the price (WP-2.2, K412 (7)): the items are
    /// `EGiveItemType::NpcShop`; two gold rows, the price as `EGoldLossType::NpcBuy` and the tax as
    /// `ServerEconomyReason::KingdomTax`. A purchase without the tax stays [`Self::ItemGain`] of `NpcShop`.
    NpcPurchase {
        /// The kingdom's tax, above 0.
        tax: i64,
    },
}

/// Which way gold may move under a gold reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Gain,
    Loss,
    Either,
}

impl Flow {
    fn allows(self, delta: i64) -> bool {
        match self {
            Self::Gain => delta > 0,
            Self::Loss => delta < 0,
            Self::Either => delta != 0,
        }
    }
}

/// The direction of a gold reason. Only the reasons Phase 3 uses and whose direction the sources
/// state are fixed: a repair, a purchase and a gate cost take gold (D-1, `economy_log.md` section
/// 6), a sale gives it (section 1a: "NpcSell names a gain"), and `NpcDrop` is read from its name
/// as the gold an NPC drops. Every other member may go either way until its system exists.
fn gold_flow(reason: EGoldLossType) -> Flow {
    match reason {
        EGoldLossType::ItemRepair
        | EGoldLossType::NpcBuy
        | EGoldLossType::GateTeleport
        | EGoldLossType::ItemUpgrade
        | EGoldLossType::AwakeningLevelChange => Flow::Loss,
        EGoldLossType::NpcSell | EGoldLossType::NpcDrop => Flow::Gain,
        _ => Flow::Either,
    }
}

impl EconomyReason {
    /// The rune socket (Phase 5 Task 3, [`super::rune`]): the stone is used up and the item is replaced
    /// by itself with the changed socket, for the fee. The item reasons are those of the costume bonus
    /// ([`super::service::costume_rune`], `guessed`: no member names the window).
    pub const RUNE: Self = Self::ItemService {
        gain: EGiveItemType::ChangeItemModule,
        removal: EItemDeleteOperationType::DeleteOperationItemExchange,
        fee: Some(EGoldLossType::RuneCost),
    };

    /// A spin of the spin board (Phase 7 Task 28): the prize, and the coins it costs.
    pub const SPIN: Self = Self::ItemGain(EGiveItemType::SpinBoardEvent);

    /// What a gathering node gives (Phase 5 Task 15b).
    pub const GATHERING: Self = Self::ItemGain(EGiveItemType::ObjectDrop);

    /// The gold reason of the gold row an item exchange with this reason writes: a purchase pays
    /// (`NpcBuy`), a sale is paid (`NpcSell`); the sample rows of `economy_log.md` section 6. No
    /// other item reason moves gold in Phase 3.
    fn paired_gold(self) -> Option<EGoldLossType> {
        match self {
            Self::ItemGain(EGiveItemType::NpcShop) | Self::NpcPurchase { .. } => {
                Some(EGoldLossType::NpcBuy)
            }
            Self::ItemGain(EGiveItemType::SpinBoardEvent) => Some(EGoldLossType::SpinBoardEvent),
            Self::ItemRemoval(EItemDeleteOperationType::DeleteOperationNpcSelling) => {
                Some(EGoldLossType::NpcSell)
            }
            Self::Upgrade => Some(EGoldLossType::ItemUpgrade),
            Self::Trade => Some(EGoldLossType::TradeGold),
            Self::Awakening => Some(EGoldLossType::AwakeningLevelChange),
            Self::Quest => Some(EGoldLossType::Guest),
            Self::SkillQuest => Some(EGoldLossType::Skill),
            Self::ItemRecovery => Some(EGoldLossType::ItemRecoveryModule),
            Self::LuckyTicket => Some(EGoldLossType::LuckyDraw),
            Self::MarketPurchase | Self::MarketSold { .. } => Some(EGoldLossType::Pazar),
            _ => None,
        }
    }

    /// The gold reason of a gold change under this reason, if it may move gold at all.
    fn gold_reason(self) -> Option<EGoldLossType> {
        match self {
            Self::Gold(reason) => Some(reason),
            Self::ItemService { fee, .. } => fee,
            Self::Profession { fee, .. } => Some(fee),
            Self::Reward { gold, .. } => Some(gold),
            other => other.paired_gold(),
        }
    }

    /// Whether the reason describes a change that gains items (`gained`), removes items
    /// (`removed`) and moves `gold_delta` gold. An item reason needs its items and allows gold
    /// only through its paired gold reason; a gold reason allows no item; a server reason allows
    /// no gold, except a character service paid with gold instead of an item.
    pub fn fits(self, gained: bool, removed: bool, gold_delta: i64) -> bool {
        let gold_ok = |reason: Option<EGoldLossType>| {
            gold_delta == 0 || reason.is_some_and(|r| gold_flow(r).allows(gold_delta))
        };
        match self {
            Self::Gold(reason) => !gained && !removed && gold_flow(reason).allows(gold_delta),
            Self::ItemGain(_) => gained && !removed && gold_ok(self.paired_gold()),
            Self::ItemRemoval(_) => removed && !gained && gold_ok(self.paired_gold()),
            // Only a row of an upgrade or of a trade carries them ([`Self::Upgrade`], [`Self::Trade`]).
            Self::Server(ServerEconomyReason::ItemUpgraded | ServerEconomyReason::TradeGiven) => {
                false
            }
            // Either side may give nothing (a gift).
            Self::Trade | Self::Quest => gained || removed || gold_delta != 0,
            Self::CashShop => gained && !removed && gold_delta <= 0,
            Self::Server(
                ServerEconomyReason::CashShopPurchase | ServerEconomyReason::CashShopGift,
            ) => false,
            // Only the creation of a character writes it (`ro-db` character `create`, P9-306), never
            // an item transaction.
            Self::Server(ServerEconomyReason::NewCharacterGift) => false,
            Self::Upgrade => removed && gold_delta <= 0,
            Self::Profession { .. } => gained && gold_delta <= 0,
            Self::Awakening | Self::SkillQuest | Self::LuckyTicket => {
                !gained && gold_delta <= 0 && (removed || gold_delta < 0)
            }
            // The claim pays (or costs nothing) and receives nothing; the box gives the item later.
            Self::ItemRecovery => !removed && gold_delta <= 0,
            Self::Reward { .. } => !removed && gold_delta >= 0 && (gained || gold_delta > 0),
            Self::Server(ServerEconomyReason::BankDeposit) => removed && !gained && gold_delta == 0,
            Self::Server(
                ServerEconomyReason::MarketListed | ServerEconomyReason::ClanMaterialDonated,
            ) => removed && !gained && gold_delta == 0,
            // Items or coins, never both.
            Self::Server(ServerEconomyReason::ClanBankDeposit) => {
                !gained && ((removed && gold_delta == 0) || (!removed && gold_delta < 0))
            }
            Self::Server(ServerEconomyReason::ClanBankWithdrawal) => {
                !removed && ((gained && gold_delta == 0) || (!gained && gold_delta > 0))
            }
            // Goods or the gold of a deposit, never both: an entry of the box holds one of them.
            Self::Server(ServerEconomyReason::MarketReturned) => {
                !removed && ((gained && gold_delta == 0) || (!gained && gold_delta > 0))
            }
            // Only a row of a sale carries it ([`Self::MarketSold`]).
            Self::Server(ServerEconomyReason::MarketTax) => false,
            Self::MarketPurchase => gained && !removed && gold_delta < 0,
            Self::MarketSold { tax } => !gained && !removed && gold_delta > 0 && tax >= 0,
            // The whole payment holds the tax, so it is more than the tax.
            Self::NpcPurchase { tax } => {
                gained
                    && !removed
                    && tax > 0
                    && gold_delta.checked_add(tax).is_some_and(|price| price < 0)
            }
            // Only a row of a taxed purchase carries it ([`Self::NpcPurchase`]).
            Self::Server(ServerEconomyReason::KingdomTax) => false,
            // Gold a king sent, or castle tax the owner clan's leader took (P11-104), collected from the box: gold
            // only.
            Self::Server(
                ServerEconomyReason::KingdomGift | ServerEconomyReason::CastleTaxWithdrawn,
            ) => !gained && !removed && gold_delta > 0,
            Self::Server(ServerEconomyReason::CharacterService) => {
                // Its item, or the gold of battle points (K220 (1)), never both.
                !gained && ((removed && gold_delta == 0) || (!removed && gold_delta < 0))
            }
            Self::Server(ServerEconomyReason::DungeonKey) => removed && !gained && gold_delta == 0,
            Self::Server(ServerEconomyReason::BankWithdrawal) => {
                gained && !removed && gold_delta == 0
            }
            Self::ItemExchange { .. } => gained && removed && gold_delta == 0,
            Self::ItemService { fee, .. } => {
                removed && (gold_delta == 0 || (gold_delta < 0 && fee.is_some()))
            }
        }
    }

    /// Whether items cross between the character and the account's bank under this reason: their
    /// rows are the character's side alone (`record.rs`).
    pub(super) fn is_bank_transfer(self) -> bool {
        matches!(
            self,
            Self::Server(ServerEconomyReason::BankDeposit | ServerEconomyReason::BankWithdrawal)
        )
    }

    /// The `reason` of an item row of `amount` pieces (positive: received) under this reason;
    /// `None` for a gold reason.
    pub(super) fn item_code(self, amount: i32) -> Option<u16> {
        match self {
            Self::Gold(_) => None,
            Self::ItemGain(reason) => Some(u16::from(u8::from(reason))),
            Self::ItemRemoval(reason) => Some(u16::from(u8::from(reason))),
            Self::Server(reason) => Some(u16::from(reason)),
            Self::ItemExchange { gain, removal }
            | Self::ItemService { gain, removal, .. }
            | Self::Profession { gain, removal, .. } => Some(if amount > 0 {
                u16::from(u8::from(gain))
            } else {
                u16::from(u8::from(removal))
            }),
            Self::Upgrade => Some(if amount > 0 {
                u16::from(ServerEconomyReason::ItemUpgraded)
            } else {
                u16::from(u8::from(EItemDeleteOperationType::DeleteOperationUpgrade))
            }),
            Self::Awakening => Some(u16::from(u8::from(
                EItemDeleteOperationType::DeleteOperationAwakeningLevelChange,
            ))),
            Self::Trade => Some(if amount > 0 {
                u16::from(u8::from(EGiveItemType::Trade))
            } else {
                u16::from(ServerEconomyReason::TradeGiven)
            }),
            Self::CashShop => Some(u16::from(u8::from(EGiveItemType::ShopingMall))),
            Self::Quest => Some(if amount > 0 {
                u16::from(u8::from(EGiveItemType::QuestDrop))
            } else {
                u16::from(u8::from(EItemDeleteOperationType::DeleteOperationQuest))
            }),
            Self::SkillQuest => Some(u16::from(u8::from(
                EItemDeleteOperationType::DeleteOperationQuest,
            ))),
            Self::ItemRecovery => Some(u16::from(u8::from(EGiveItemType::ItemRecoveryModule))),
            Self::LuckyTicket => Some(u16::from(u8::from(
                EItemDeleteOperationType::DeleteOperationLuckyDraw,
            ))),
            Self::Reward { gain, .. } => Some(u16::from(u8::from(gain))),
            Self::MarketPurchase => Some(u16::from(u8::from(EGiveItemType::AuctionHouse))),
            Self::NpcPurchase { .. } => Some(u16::from(u8::from(EGiveItemType::NpcShop))),
            Self::MarketSold { .. } => None,
        }
    }

    /// The `reason` of a gold row under this reason; `None` when the reason moves no gold.
    pub(super) fn gold_code(self) -> Option<u16> {
        if self == Self::CashShop {
            return Some(u16::from(ServerEconomyReason::CashShopPurchase));
        }
        // No member of `EGoldLossType` names the battle points (K220 (1)).
        if self == Self::Server(ServerEconomyReason::CharacterService) {
            return Some(u16::from(ServerEconomyReason::CharacterService));
        }
        // No member names the coins of the Clan Bank either.
        if let Self::Server(
            reason @ (ServerEconomyReason::ClanBankDeposit
            | ServerEconomyReason::ClanBankWithdrawal),
        ) = self
        {
            return Some(u16::from(reason));
        }
        // The deposit of a buy order that came back; gold a king sent; castle tax taken (P11-104): no
        // `EGoldLossType` names them.
        if let Self::Server(
            reason @ (ServerEconomyReason::MarketReturned
            | ServerEconomyReason::KingdomGift
            | ServerEconomyReason::CastleTaxWithdrawn),
        ) = self
        {
            return Some(u16::from(reason));
        }
        self.gold_reason().map(|reason| u16::from(u8::from(reason)))
    }

    /// What was taken of the gold before it reached the character, with the code of its row: the tax of a
    /// sale. The row of [`Self::gold_code`] then names the gold with it.
    /// The reasons of a sale's gold in the seller's log: the codes the collection of its entry logs, which
    /// the commit of a sale whose tax takes the whole price writes at once (P9-430).
    pub fn sale_reasons() -> Option<ro_db::market::SaleReasons> {
        let sold = Self::MarketSold { tax: 1 };
        let (_, tax) = sold.withheld()?;
        Some(ro_db::market::SaleReasons {
            sold: ro_db::ReasonCode::new(sold.gold_code()?)?,
            tax: ro_db::ReasonCode::new(tax)?,
        })
    }

    pub(super) fn withheld(self) -> Option<(NonZeroI64, u16)> {
        let (tax, code) = match self {
            Self::MarketSold { tax } => (tax, ServerEconomyReason::MarketTax),
            // The kingdom's tax of a purchase (WP-2.2): the price row names the payment without it.
            Self::NpcPurchase { tax } => (tax, ServerEconomyReason::KingdomTax),
            _ => return None,
        };
        Some((NonZeroI64::new(tax)?, u16::from(code)))
    }
}

#[cfg(test)]
mod tests {
    use super::EconomyReason;
    use ro_protocol::enums::{EGiveItemType, EItemDeleteOperationType, ServerEconomyReason};

    #[test]
    fn an_exchange_codes_a_received_row_as_its_gain_and_a_given_row_as_its_removal() {
        let reason = EconomyReason::ItemExchange {
            gain: EGiveItemType::ExchangeSystem,
            removal: EItemDeleteOperationType::DeleteOperationItemExchange,
        };
        let gain = Some(u16::from(u8::from(EGiveItemType::ExchangeSystem)));
        let removal = Some(u16::from(u8::from(
            EItemDeleteOperationType::DeleteOperationItemExchange,
        )));
        assert_eq!(reason.item_code(2), gain);
        assert_eq!(reason.item_code(1), gain);
        assert_eq!(reason.item_code(-1), removal);
        assert_eq!(reason.item_code(0), removal, "no piece received");
        assert_ne!(gain, removal);
    }

    #[test]
    fn an_awakening_removes_items_and_pays_its_fee_under_its_own_codes() {
        use ro_protocol::enums::EGoldLossType;
        let reason = EconomyReason::Awakening;
        let removal = u16::from(u8::from(
            EItemDeleteOperationType::DeleteOperationAwakeningLevelChange,
        ));
        assert_eq!(reason.item_code(-1), Some(removal));
        assert_eq!(
            reason.gold_code(),
            Some(u16::from(u8::from(EGoldLossType::AwakeningLevelChange)))
        );
        for (gained, removed, gold, fits) in [
            (false, true, -5, true),
            (false, true, 0, true),
            (false, false, -5, true),
            (false, false, 0, false),
            (true, true, -5, false),
            (false, true, 5, false),
        ] {
            assert_eq!(
                reason.fits(gained, removed, gold),
                fits,
                "{gained} {removed} {gold}"
            );
        }
    }

    #[test]
    fn a_buy_back_receives_its_item_and_pays_under_the_item_recovery_codes() {
        use ro_protocol::enums::EGoldLossType;
        let reason = EconomyReason::ItemRecovery;
        let gain = Some(u16::from(u8::from(EGiveItemType::ItemRecoveryModule)));
        assert_eq!(gain, Some(24));
        assert_eq!(reason.item_code(3), gain);
        assert_eq!(
            reason.gold_code(),
            Some(u16::from(u8::from(EGoldLossType::ItemRecoveryModule)))
        );
        assert_eq!(reason.gold_code(), Some(24));
        for (gained, removed, gold, fits) in [
            // The claim: the price, the item into the box (F 31073).
            (false, false, -5, true),
            (false, false, 0, true),
            // Taking the item out of the box.
            (true, false, 0, true),
            (true, false, -5, true),
            (true, false, 5, false),
            (false, false, 5, false),
            (true, true, -5, false),
            (false, true, 0, false),
        ] {
            assert_eq!(
                reason.fits(gained, removed, gold),
                fits,
                "{gained} {removed} {gold}"
            );
        }
    }

    #[test]
    fn a_reward_gives_items_and_gold_and_takes_nothing() {
        use ro_protocol::enums::EGoldLossType;
        let reason = EconomyReason::Reward {
            gain: EGiveItemType::EventReward,
            gold: EGoldLossType::EventReward,
        };
        assert_eq!(
            (reason.item_code(1), reason.gold_code()),
            (Some(15), Some(26))
        );
        for (gained, removed, gold, fits) in [
            (true, false, 0, true),
            (true, false, 5, true),
            (false, false, 5, true),
            (false, false, 0, false),
            (true, false, -5, false),
            (true, true, 0, false),
        ] {
            assert_eq!(
                reason.fits(gained, removed, gold),
                fits,
                "{gained} {removed} {gold}"
            );
        }
    }

    #[test]
    fn the_market_names_its_goods_and_its_gold() {
        let server = |reason| EconomyReason::Server(reason);
        let listed = server(ServerEconomyReason::MarketListed);
        let returned = server(ServerEconomyReason::MarketReturned);
        let sold = EconomyReason::MarketSold { tax: 3 };
        for (reason, gained, removed, gold, fits) in [
            (listed, false, true, 0, true),
            (listed, false, true, 5, false),
            (listed, true, false, 0, false),
            (returned, true, false, 0, true),
            (returned, false, false, 5, true),
            (returned, true, false, 5, false),
            (returned, false, false, -5, false),
            (returned, false, true, 0, false),
            (
                server(ServerEconomyReason::MarketTax),
                false,
                false,
                -3,
                false,
            ),
            (EconomyReason::MarketPurchase, true, false, -5, true),
            (EconomyReason::MarketPurchase, true, false, 0, false),
            (EconomyReason::MarketPurchase, false, false, -5, false),
            (sold, false, false, 97, true),
            (sold, false, false, -97, false),
            (sold, true, false, 97, false),
            (
                EconomyReason::MarketSold { tax: -1 },
                false,
                false,
                97,
                false,
            ),
        ] {
            assert_eq!(
                reason.fits(gained, removed, gold),
                fits,
                "{reason:?} {gained} {removed} {gold}"
            );
        }
        assert_eq!(returned.gold_code(), Some(1021));
        assert_eq!(sold.gold_code(), Some(4));
        assert_eq!(
            sold.withheld().map(|(tax, code)| (tax.get(), code)),
            Some((3, 1022))
        );
        assert_eq!(EconomyReason::MarketSold { tax: 0 }.withheld(), None);
        // WP-2.2: a taxed NPC purchase books the tax apart, as KingdomTax; the items stay NpcShop's.
        let taxed = EconomyReason::NpcPurchase { tax: 30 };
        assert_eq!(
            taxed.withheld().map(|(tax, code)| (tax.get(), code)),
            Some((30, u16::from(ServerEconomyReason::KingdomTax)))
        );
        assert_eq!(
            taxed.gold_code(),
            EconomyReason::ItemGain(EGiveItemType::NpcShop).gold_code()
        );
        assert_eq!(
            taxed.item_code(1),
            Some(u16::from(u8::from(EGiveItemType::NpcShop)))
        );
        assert!(taxed.fits(true, false, -1_030));
        assert!(!taxed.fits(true, false, -30), "the price is above 0");
        assert!(!EconomyReason::NpcPurchase { tax: 0 }.fits(true, false, -1_000));
        let gift = EconomyReason::Server(ServerEconomyReason::KingdomGift);
        assert!(gift.fits(false, false, 500) && !gift.fits(true, false, 500));
        assert_eq!(
            gift.gold_code(),
            Some(u16::from(ServerEconomyReason::KingdomGift))
        );
        // P11-104: castle tax taken out of the box is gold only, under its own code.
        let castle_tax = EconomyReason::Server(ServerEconomyReason::CastleTaxWithdrawn);
        assert!(castle_tax.fits(false, false, 500));
        assert!(!castle_tax.fits(true, false, 500) && !castle_tax.fits(false, false, 0));
        assert!(!castle_tax.fits(false, false, -500));
        assert_eq!(
            castle_tax.gold_code(),
            Some(u16::from(ServerEconomyReason::CastleTaxWithdrawn))
        );
        assert_eq!(EconomyReason::MarketPurchase.withheld(), None);
        assert_eq!(EconomyReason::MarketPurchase.item_code(2), Some(20));
    }

    #[test]
    fn a_character_service_takes_its_item_or_its_gold() {
        let reason = EconomyReason::Server(ServerEconomyReason::CharacterService);
        let code = Some(u16::from(ServerEconomyReason::CharacterService));
        assert_eq!((reason.item_code(-1), reason.gold_code()), (code, code));
        for (gained, removed, gold, fits) in [
            (false, true, 0, true),
            (false, false, -5, true),
            (false, true, -5, false),
            (false, false, 0, false),
            (false, false, 5, false),
            (true, false, 0, false),
            (true, false, -5, false),
        ] {
            assert_eq!(
                reason.fits(gained, removed, gold),
                fits,
                "{gained} {removed} {gold}"
            );
        }
    }

    #[test]
    fn a_trade_names_what_is_received_and_what_is_given() {
        let reason = EconomyReason::Trade;
        let received = Some(u16::from(u8::from(EGiveItemType::Trade)));
        let given = Some(u16::from(ServerEconomyReason::TradeGiven));
        assert_eq!(reason.item_code(3), received);
        assert_eq!(reason.item_code(-3), given);
        assert!(reason.gold_code().is_some(), "gold moves both ways");
        for (gained, removed, gold, fits) in [
            (true, false, 0, true),
            (false, true, 0, true),
            (true, true, -5, true),
            (false, false, 5, true),
            (false, false, 0, false),
        ] {
            assert_eq!(reason.fits(gained, removed, gold), fits);
        }
    }

    /// The whole table of Phase 5 (module documentation): the codes, and which changes each reason fits.
    #[test]
    fn the_reasons_of_phase_5_carry_the_clients_own_codes() {
        use ro_protocol::enums::EGoldLossType;
        let gain = |code: EGiveItemType| Some(u16::from(u8::from(code)));
        let removal = |code: EItemDeleteOperationType| Some(u16::from(u8::from(code)));
        let gold = |code: EGoldLossType| Some(u16::from(u8::from(code)));

        let quest = EconomyReason::Quest;
        assert_eq!(quest.item_code(2), gain(EGiveItemType::QuestDrop));
        assert_eq!(
            quest.item_code(-2),
            removal(EItemDeleteOperationType::DeleteOperationQuest)
        );
        assert_eq!(quest.gold_code(), gold(EGoldLossType::Guest));

        let rune = EconomyReason::RUNE;
        assert_eq!(rune.item_code(1), gain(EGiveItemType::ChangeItemModule));
        assert_eq!(
            rune.item_code(-1),
            removal(EItemDeleteOperationType::DeleteOperationItemExchange)
        );
        assert_eq!(rune.gold_code(), gold(EGoldLossType::RuneCost));

        let skill = EconomyReason::SkillQuest;
        assert_eq!(
            skill.item_code(-1),
            removal(EItemDeleteOperationType::DeleteOperationQuest)
        );
        assert_eq!(skill.gold_code(), gold(EGoldLossType::Skill));

        let gathering = EconomyReason::GATHERING;
        assert_eq!(gathering.item_code(3), gain(EGiveItemType::ObjectDrop));
        assert_eq!(gathering.gold_code(), None);

        // (received, given, gold): quest, rune, skill quest, gathering.
        for (gained, removed, delta, fits) in [
            (false, false, 0, [false, false, false, false]),
            (true, false, 0, [true, false, false, true]),
            (false, true, 0, [true, true, true, false]),
            (true, true, 0, [true, true, false, false]),
            (false, false, 5, [true, false, false, false]),
            (false, false, -5, [true, false, true, false]),
            (true, true, 5, [true, false, false, false]),
            (true, true, -5, [true, true, false, false]),
            (false, true, -5, [true, true, true, false]),
            (true, false, -5, [true, false, false, false]),
        ] {
            let found =
                [quest, rune, skill, gathering].map(|reason| reason.fits(gained, removed, delta));
            assert_eq!(found, fits, "{gained} {removed} {delta}");
        }
    }
}
