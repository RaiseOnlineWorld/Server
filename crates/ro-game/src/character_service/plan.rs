//! What each service checks and its transaction, planned read-only (module documentation of
//! [`super`]). Whether the player may ask at all is the caller's check.

use std::time::{Duration, Instant};

use ro_content::quest::opposite_quested_skill;
use ro_content::{
    ClassStart, Content, CountKey, GoldKey, MagicId, MsKey, Nation, PlayerClass, PremiumKind, Race,
};
use ro_db::{
    IdentityChange, NationMapExit, RaceMapping, ResetPoints, ServiceChange, SkillMove,
    SkillTreeMapping, SkillUnlockChange, StoredIdentity, valid_character_name,
};
use ro_protocol::enums::{EPremiumType, ServerEconomyReason};
use ro_util::{Gold, ItemId};

use super::codes::{BattlePointCode, JobCode, NameCode, NationCode, RaceCode, SkillTransferCode};
use super::{
    CharacterService, NAME_SCROLL, NATION_CHANGE_EXIT, NATION_SCROLL, RACE_SCROLL, SKILL_SCROLL,
    job as buttons, maps_of,
};
use crate::gm::character::{self, Identity, is_playable};
use crate::item::protection::is_protected;
use crate::item::request::{Exchange, Give, TxnAction, TxnLimits, TxnRequest};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::item::{Container, SlotRef, plan};
use crate::player::{Player, Stats};
use crate::progression::points::{self, FREE_SKILL_POINTS};

/// The bytes of a name (`game.character.name`, and the range the client's window sends). The client's
/// text of code 1 says 4 to 25.
const NAME_LENGTH: std::ops::RangeInclusive<usize> = 3..=20;

/// Seconds in an hour: a coupon's `content.item.duration` counts hours (K199).
const SECONDS_PER_HOUR: i64 = 3600;

/// The items `IsPremiumCoupon` (`0x145545BA0`) accepts, and the premium each is named after ("Elite
/// Premium", "Royal Premium"; the second of each pair is the tradeable one).
const COUPONS: [(ItemId, EPremiumType); 4] = [
    (ItemId(810_410_100), EPremiumType::ElitePremium),
    (ItemId(810_411_600), EPremiumType::ElitePremium),
    (ItemId(810_412_500), EPremiumType::RoyalPremium),
    (ItemId(810_412_600), EPremiumType::RoyalPremium),
];

/// The battle point packages the client's window sells, and the setting of each price (K220 (1)).
const PACKAGES: [(i32, GoldKey); 3] = [
    (100, GoldKey::BattlePoints100Price),
    (250, GoldKey::BattlePoints250Price),
    (500, GoldKey::BattlePoints500Price),
];

/// A checked service: its transaction, and what follows the commit.
#[derive(Debug, Clone)]
pub struct Planned {
    /// The transaction.
    pub txn: ItemTxn,
    /// The service.
    pub service: CharacterService,
}

/// The identity `player` has.
pub fn identity_of(player: &Player) -> Identity {
    Identity {
        nation: player.nation,
        race: player.race,
        class: player.class,
    }
}

fn stored(player: &Player) -> StoredIdentity {
    StoredIdentity {
        nation: i32::from(u8::from(player.nation)),
        race: i32::from(u8::from(player.race)),
        class: i32::from(u8::from(player.class)),
    }
}

/// The first piece of `item` in the inventory that no exchange holds, no protection keeps and the test
/// shop did not give (K59).
fn scroll(player: &Player, item: ItemId) -> Option<SlotRef> {
    let inventory = &player.inventory;
    inventory
        .iter(Container::Inventory)
        .find(|(at, held)| {
            held.item == item
                && !inventory.is_locked(*at)
                && !is_protected(held.flag)
                && !held.is_test_shop_item
        })
        .map(|(at, _)| at)
}

/// The Exchange that takes one piece of the slot `at` and carries `change`; `None` when the planner
/// refuses it (logged).
fn pay(player: &Player, content: &Content, at: SlotRef, change: ServiceChange) -> Option<ItemTxn> {
    take_one(player, content, at).map(|txn| txn.with_service(change))
}

/// The Exchange that takes one piece of the slot `at`; `None` when the planner refuses it (logged).
fn take_one(player: &Player, content: &Content, at: SlotRef) -> Option<ItemTxn> {
    let action = TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: vec![Give { at, count: 1 }],
        gold_delta: 0,
        reason: EconomyReason::Server(ServerEconomyReason::CharacterService),
        counterpart: Counterpart::None,
    });
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action,
    };
    let limits = TxnLimits::for_player(player, content.mechanics.gold_carry_cap());
    match plan(
        &player.inventory,
        player.gold,
        &content.items,
        &limits,
        request,
    ) {
        Ok(txn) => Some(txn),
        Err(error) => {
            tracing::debug!(character_id = player.character.0, %error, "service item refused");
            None
        }
    }
}

fn wears_anything(player: &Player) -> bool {
    player
        .inventory
        .entries(Container::Equipment)
        .next()
        .is_some()
}

/// A new name; `to` is `None` for text that is not valid.
///
/// # Errors
/// [`NameCode`].
pub fn name(player: &Player, content: &Content, to: Option<&str>) -> Result<Planned, NameCode> {
    let to = to.ok_or(NameCode::Characters)?;
    if !NAME_LENGTH.contains(&to.len()) {
        return Err(NameCode::Length);
    }
    if !valid_character_name(to) {
        return Err(NameCode::Characters);
    }
    if player.name == to {
        return Err(NameCode::Taken);
    }
    let at = scroll(player, NAME_SCROLL).ok_or(NameCode::NoScroll)?;
    let change = ServiceChange::Name {
        from: player.name.clone(),
        to: to.to_owned(),
    };
    Ok(Planned {
        txn: pay(player, content, at, change).ok_or(NameCode::Failed)?,
        service: CharacterService::Name {
            to: to.to_owned(),
            used: i32::from(at.index()),
            taken: false,
        },
    })
}

/// A new nation, for the whole account (K163).
///
/// # Errors
/// [`NationCode`].
pub fn nation(player: &Player, content: &Content, to: Nation) -> Result<Planned, NationCode> {
    if player.nation == to {
        return Err(NationCode::Same);
    }
    if !is_playable(to) {
        return Err(NationCode::Failed);
    }
    // Another character of the account in a clan is found by the transaction, which knows them all.
    if player.clan.is_some() {
        return Err(NationCode::InClan);
    }
    let at = scroll(player, NATION_SCROLL).ok_or(NationCode::NoScroll)?;
    if wears_anything(player) {
        return Err(NationCode::Worn);
    }
    // Every accepted quest belongs to the old nation, one whose accept or spin still waits too.
    if !player.quests.accepted().is_empty() || !player.quests.pending_accepts().is_empty() {
        return Err(NationCode::Quests);
    }
    let change = nation_change(player, content, to);
    let IdentityChange::Nation { races, .. } = &change else {
        return Err(NationCode::Failed);
    };
    let own = i32::from(u8::from(player.race));
    let identity = races
        .iter()
        .find(|m| m.from == own)
        .and_then(|m| {
            Some(Identity {
                nation: to,
                race: Race::try_from(u8::try_from(m.race).ok()?).ok()?,
                class: PlayerClass::try_from(u8::try_from(m.class).ok()?).ok()?,
            })
        })
        .filter(|to| character::recalc_allows(player, content, to.class, to.race))
        .ok_or(NationCode::Failed)?;
    let Some(exit) = nation_map_exit(content, player.nation, to) else {
        tracing::error!(
            character_id = player.character.0,
            "no town point of the new nation in Dorion: the nation change is refused"
        );
        return Err(NationCode::Failed);
    };
    let change = ServiceChange::Nation {
        from: stored(player),
        change,
        exit,
    };
    Ok(Planned {
        txn: pay(player, content, at, change).ok_or(NationCode::Failed)?,
        service: CharacterService::Nation {
            to: identity,
            used: i32::from(at.index()),
            account_quests: false,
        },
    })
}

/// Where a nation change from `from` to `to` puts the account's characters that stand on a map of `from` (K411 (12)):
/// the first town point of `to` in the default level of [`NATION_CHANGE_EXIT`] (`guessed`: the official server refuses
/// the change until they are in Dorion, F 31136, so no landing was ever seen). `None` when the content has no such
/// point.
pub fn nation_map_exit(content: &Content, from: Nation, to: Nation) -> Option<NationMapExit> {
    let level = content.zones.default_level(NATION_CHANGE_EXIT)?;
    let point = content.zones.start_point(&level.level_path, to)?;
    Some(NationMapExit {
        zones: maps_of(from).iter().map(|zone| zone.0).collect(),
        zone: NATION_CHANGE_EXIT.0,
        position: point.location_cm.round().as_ivec3().to_array(),
    })
}

/// The change of the whole account of `player` to the nation `to` (K163).
pub(crate) fn nation_change(player: &Player, content: &Content, to: Nation) -> IdentityChange {
    let (races, trees) = nation_counterparts(content, player.nation, to);
    IdentityChange::Nation {
        account: player.account,
        nation: i32::from(u8::from(to)),
        races,
        trees,
    }
}

/// What a nation change from `from` to `to` makes of every character, whoever's it is (K163; the whole-clan change
/// of K391 (2) uses it for every member account): the counterpart of each race, and the classes whose skill bar is
/// translated because the counterpart class has the same skill tree.
pub(crate) fn nation_counterparts(
    content: &Content,
    from: Nation,
    to: Nation,
) -> (Vec<RaceMapping>, Vec<SkillTreeMapping>) {
    let races = character::nation_mapping(content, from, to);
    let class_of = |race: i32| {
        let race = Race::try_from(u8::try_from(race).ok()?).ok()?;
        let mut rows = content.classes.starts();
        rows.find(|row| row.race == race).map(|row| row.class)
    };
    let mut trees: Vec<SkillTreeMapping> = Vec::new();
    for (from, to) in races
        .iter()
        .filter_map(|m| class_of(m.from).zip(class_of(m.race)))
    {
        let class = i32::from(u8::from(from));
        if trees.iter().any(|tree| tree.class == class) {
            continue;
        }
        trees.extend(skill_tree(content, from, to));
    }
    (races, trees)
}

/// The skills of the class `from` as those of `to`; `None` when the two have not the same skill tree. A quest skill
/// takes the counterpart the client's own table names (`GetOppositeQuestedSkillBySkillNum`, P9-008) over the one of
/// the tree's order.
fn skill_tree(content: &Content, from: PlayerClass, to: PlayerClass) -> Option<SkillTreeMapping> {
    let skills = content.magic.tree_counterparts(from, to)?;
    Some(SkillTreeMapping {
        class: i32::from(u8::from(from)),
        skills: skills
            .into_iter()
            .map(|(old, new)| {
                let new = opposite_quested_skill(old).unwrap_or(new);
                (old.0, new.0)
            })
            .collect(),
    })
}

/// The change of `player` alone to `to`, of its own nation: with another class every point comes back
/// ([`leave_class`]). `None` when the class or the level has no points.
pub(crate) fn own_change(player: &Player, to: Identity) -> Option<IdentityChange> {
    let points = if player.class == to.class {
        None
    } else {
        Some(Box::new(reset_points(player.level, to.class)?))
    };
    Some(IdentityChange::Character {
        character: player.character,
        race: i32::from(u8::from(to.race)),
        class: i32::from(u8::from(to.class)),
        points,
    })
}

/// What `player`, a character of the identity `from`, leaves behind with its class when it becomes `to`
/// (apply phase; the database did the same in the change's transaction). One rule for a job change, a
/// nation change and a GM's change (K208, `guessed`): the skill bar is translated when the two classes
/// have the same skill tree, else emptied; inside a nation the points come back as after both resets
/// (the base stats and the trees belong to the class), and in the other nation they stay, since the
/// counterpart class has the same base stats and the same four trees. Whether the points came back. The
/// points are those of the level now: it may have changed since the request, whose points the database
/// holds until the next save.
pub(crate) fn leave_class(
    player: &mut Player,
    content: &Content,
    from: Identity,
    to: Identity,
) -> bool {
    if from.class == to.class {
        return false;
    }
    let is_new_nation = from.nation != to.nation;
    match skill_tree(content, from.class, to.class).filter(|_| is_new_nation) {
        Some(tree) => {
            for slot in &mut player.skill_bar {
                slot.skill = tree.counterpart(slot.skill);
            }
        }
        None => player.skill_bar.clear(),
    }
    if is_new_nation {
        return false;
    }
    let Some(left) = reset_points(player.level, to.class) else {
        // The plan had points for this class, so the level has left the formulas: a bug. The next
        // entry's check repairs the points.
        tracing::error!(
            character_id = player.character.0,
            level = player.level,
            "no points for the level of a changed class"
        );
        return false;
    };
    let [strength, stamina, dexterity, intelligence, charisma] = left.stats;
    player.stats = Stats {
        strength,
        stamina,
        dexterity,
        intelligence,
        charisma,
    };
    player.stat_points = left.stat_points;
    player.skill_points = Default::default();
    if let Some(free) = player.skill_points.get_mut(FREE_SKILL_POINTS) {
        *free = left.skill_points;
    }
    true
}

/// The change of `player` alone to `to` as a paid or free service.
fn one_character(player: &Player, to: Identity) -> Option<ServiceChange> {
    Some(ServiceChange::Identity {
        from: stored(player),
        change: own_change(player, to)?,
    })
}

/// A new race of the same nation and job.
///
/// # Errors
/// [`RaceCode`].
pub fn race(player: &Player, content: &Content, to: Race) -> Result<Planned, RaceCode> {
    if player.race == to {
        return Err(RaceCode::Same);
    }
    let target: &ClassStart = content
        .classes
        .starts()
        .find(|row| row.race == to)
        .ok_or(RaceCode::Job)?;
    if target.nation != player.nation {
        return Err(RaceCode::Nation);
    }
    if target.class != player.class {
        return Err(RaceCode::Job);
    }
    let at = scroll(player, RACE_SCROLL).ok_or(RaceCode::NoScroll)?;
    if wears_anything(player) {
        return Err(RaceCode::Worn);
    }
    let identity = Identity {
        race: to,
        ..identity_of(player)
    };
    if !character::recalc_allows(player, content, identity.class, identity.race) {
        return Err(RaceCode::Failed);
    }
    let change = one_character(player, identity).ok_or(RaceCode::Failed)?;
    Ok(Planned {
        txn: pay(player, content, at, change).ok_or(RaceCode::Failed)?,
        service: CharacterService::Race {
            to: identity,
            used: i32::from(at.index()),
        },
    })
}

/// The points a class change leaves a character of `level` and the class `class`: every one free again.
fn reset_points(level: i32, class: PlayerClass) -> Option<ResetPoints> {
    let level = u8::try_from(level).ok()?;
    let base = points::class_base_stats(class)?;
    Some(ResetPoints {
        stats: [
            base.strength,
            base.stamina,
            base.dexterity,
            base.intelligence,
            base.charisma,
        ],
        stat_points: points::free_stat_points(level),
        skill_points: i32::from(points::free_skill_points(level)),
    })
}

/// A new job, free (K208): `last` is the character's last job change.
///
/// # Errors
/// [`JobCode`].
pub fn job(
    player: &Player,
    content: &Content,
    to: PlayerClass,
    last: Option<Instant>,
    now: Instant,
) -> Result<Planned, JobCode> {
    if player.class == to {
        return Err(JobCode::Same);
    }
    if !buttons::is_offered(player.class, to) {
        return Err(JobCode::Failed);
    }
    let wait = Duration::from_millis(u64::from(content.mechanics.ms(MsKey::JobChangeCooldownMs)));
    if last.is_some_and(|at| now.saturating_duration_since(at) < wait) {
        return Err(JobCode::TooSoon);
    }
    if i64::from(player.level) < content.mechanics.count(CountKey::JobChangeMinimumLevel) {
        return Err(JobCode::Level);
    }
    let identity = character::plan_class(content, identity_of(player), to)
        .ok()
        .filter(|to| character::recalc_allows(player, content, to.class, to.race))
        .ok_or(JobCode::Failed)?;
    let change = one_character(player, identity).ok_or(JobCode::Failed)?;
    let txn = ItemTxn::of_service(player.character, change);
    // K232 (2): the new class has as many quest skills open as the old one had.
    let txn = match player.skills_for_class(to, content) {
        Some(skills) => txn.with_skill_unlock(skills),
        None => txn,
    };
    Ok(Planned {
        txn,
        service: CharacterService::Job { to: identity },
    })
}

/// The Skill Recovery Scroll (K232 (1)): every quest skill unlocked in the other nation, of whatever class,
/// becomes its counterpart of the present one, and the scroll is used up.
///
/// # Errors
/// [`SkillTransferCode`]. A scroll that would open nothing is kept.
pub fn skill_transfer(player: &Player, content: &Content) -> Result<Planned, SkillTransferCode> {
    let at = scroll(player, SKILL_SCROLL).ok_or(SkillTransferCode::NoScroll)?;
    let moves = player
        .skills_from_other_nation(content)
        .ok_or(SkillTransferCode::Failed)?;
    let opens = |step: &SkillMove| player.skill_unlocks.source(MagicId(step.to)).is_none();
    if !moves.iter().any(opens) {
        return Err(SkillTransferCode::NothingToMove);
    }
    let moved = moves.len();
    let txn = take_one(player, content, at).ok_or(SkillTransferCode::Failed)?;
    Ok(Planned {
        txn: txn.with_skill_unlock(SkillUnlockChange::Move(moves)),
        service: CharacterService::SkillTransfer { moved },
    })
}

/// The price of the battle point package `package`; `None` for an amount that is not sold.
pub fn package_price(content: &Content, package: i32) -> Option<Gold> {
    PACKAGES
        .iter()
        .find(|(points, _)| *points == package)
        .map(|(_, price)| content.mechanics.gold(*price))
}

/// `package` battle points for `price`, only for a character that has none (K220 (1)).
///
/// # Errors
/// [`BattlePointCode`].
pub fn battle_points(
    player: &Player,
    content: &Content,
    package: i32,
    price: Gold,
) -> Result<Planned, BattlePointCode> {
    if player.loyalty != 0 {
        return Err(BattlePointCode::HasPoints);
    }
    if player.gold < price {
        return Err(BattlePointCode::Gold);
    }
    let points = i64::from(package);
    let paid = price.0.checked_neg().ok_or(BattlePointCode::Failed)?;
    Ok(Planned {
        txn: ItemTxn::without_items(
            player.character,
            paid,
            EconomyReason::Server(ServerEconomyReason::CharacterService),
            Counterpart::None,
        )
        .with_service(ServiceChange::BattlePoints(points)),
        service: CharacterService::BattlePoints {
            points,
            cost: price,
            cap: content.mechanics.gold_carry_cap(),
        },
    })
}

/// The premium of the coupon `item`.
pub(crate) fn coupon_kind(item: ItemId) -> Option<PremiumKind> {
    COUPONS
        .iter()
        .find(|(coupon, _)| *coupon == item)
        .map(|(_, kind)| PremiumKind(*kind as u8))
}

/// The coupon `item` in the inventory slot `slot`: the time it gives counts from `now_s`. `None` when
/// the slot holds no such coupon or the premium cannot be given.
pub fn coupon(
    player: &Player,
    content: &Content,
    item: ItemId,
    slot: i32,
    now_s: i64,
) -> Option<Planned> {
    let kind = coupon_kind(item)?;
    let at = SlotRef::new(Container::Inventory, u16::try_from(slot).ok()?)?;
    if player.inventory.get(at)?.item != item {
        return None;
    }
    let hours = content.items.get(item)?.item.duration;
    let seconds = i64::from(hours).checked_mul(SECONDS_PER_HOUR)?;
    // As the mirror after the commit does: ended premiums leave first.
    let mut premiums = player.premiums.clone();
    premiums.refresh(now_s);
    if let Err(error) = premiums.use_coupon(kind, seconds, now_s, &content.premiums) {
        tracing::debug!(character_id = player.character.0, %error, "coupon refused");
        return None;
    }
    let change = ServiceChange::Premium(premiums.save()?);
    Some(Planned {
        txn: pay(player, content, at, change)?,
        service: CharacterService::Coupon {
            kind,
            seconds,
            now_s,
        },
    })
}
