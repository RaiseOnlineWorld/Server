//! The world objects of events and dungeons (Phase 7 Task 11a; `ServerRecvObjeTrigger`, RE 7-08): which
//! actor stands for an object, and who may use it.
//!
//! The client names the actor and nothing else. An object of the three solo caves is in none of our tables:
//! their levels place none, so every use there is refused. The rules serve the rooms that have objects
//! (Tasks 11b, 15 and 21).

use glam::Vec3;
use ro_protocol::enums::EObjectErrorMessageType;
use ro_util::ItemId;

/// What an object is (`EventObjeType` of `EvennRoomActorSpawner_C`, `docs/data/tables/spawn_point.md`): the
/// order of the client's user enum, verified by its display names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectKind {
    /// `BuyukKristal`: the big crystal.
    BigCrystal,
    /// The ball.
    Ball,
    /// `TeamAKristal`.
    CrystalOfTeamA,
    /// `TeamBKristal`.
    CrystalOfTeamB,
    /// `TeamAKule`.
    TowerOfTeamA,
    /// `TeamBKule`.
    TowerOfTeamB,
    /// A door.
    Door,
}

impl ObjectKind {
    /// Every kind, in the order of the enum.
    pub const ALL: [Self; 7] = [
        Self::BigCrystal,
        Self::Ball,
        Self::CrystalOfTeamA,
        Self::CrystalOfTeamB,
        Self::TowerOfTeamA,
        Self::TowerOfTeamB,
        Self::Door,
    ];
    /// The member names a level stores (`spawn_point_entry.object_type`) end with the position.
    const MEMBER: &'static str = "NewEnumerator";

    /// The kind of a stored member name (`NewEnumerator0` … `NewEnumerator6`).
    pub fn parse(member: &str) -> Option<Self> {
        let index: usize = member.strip_prefix(Self::MEMBER)?.parse().ok()?;
        Self::ALL.get(index).copied()
    }
}

/// What an object asks of its user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObjectRule {
    /// Within this distance, cm.
    pub reach_cm: u32,
    /// Uses up one of this item.
    pub item: Option<ItemId>,
    /// From this level on.
    pub minimum_level: u32,
    /// From this gear score on.
    pub minimum_gear_score: u32,
}

/// An object as it stands now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectState {
    /// Where.
    pub position: Vec3,
    /// It was destroyed or used up.
    pub is_gone: bool,
    /// Its rule.
    pub rule: ObjectRule,
}

/// Who uses it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectUser {
    /// Where it stands.
    pub position: Vec3,
    /// Its level.
    pub level: u32,
    /// Its gear score.
    pub gear_score: u32,
    /// Whether it holds a usable piece of the item the rule names.
    pub holds_item: bool,
}

/// Why an object is not used. Nothing changed, and no item was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ObjectRefusal {
    /// It is destroyed or used up.
    #[error("the object is gone")]
    Gone,
    /// Too far away.
    #[error("too far away")]
    Distance,
    /// The level is too low.
    #[error("the level is too low")]
    Level,
    /// The gear score is too low.
    #[error("the gear score is too low")]
    GearScore,
    /// The item is missing.
    #[error("the item is missing")]
    Item,
}

impl ObjectRefusal {
    /// `Client_ObjectEventLogMessage.errType`. The client has no message for a level or a gear score:
    /// `None` = the player gets a chat line.
    pub const fn code(self) -> Option<EObjectErrorMessageType> {
        match self {
            Self::Gone => Some(EObjectErrorMessageType::ObjectHasBeenDestoreyed),
            Self::Distance => Some(EObjectErrorMessageType::PossesDistanceError),
            Self::Item => Some(EObjectErrorMessageType::RequiredUseItemNotFound),
            Self::Level | Self::GearScore => None,
        }
    }
}

/// Whether `user` may use `object` now; answers the item that is used up.
///
/// # Errors
/// [`ObjectRefusal`], in the order of the checks.
pub fn check_use(object: &ObjectState, user: &ObjectUser) -> Result<Option<ItemId>, ObjectRefusal> {
    let rule = object.rule;
    if object.is_gone {
        return Err(ObjectRefusal::Gone);
    }
    // A position that is no number is never within reach.
    let distance = f64::from(object.position.distance(user.position));
    if distance.is_nan() || distance > f64::from(rule.reach_cm) {
        return Err(ObjectRefusal::Distance);
    }
    if user.level < rule.minimum_level {
        return Err(ObjectRefusal::Level);
    }
    if user.gear_score < rule.minimum_gear_score {
        return Err(ObjectRefusal::GearScore);
    }
    if rule.item.is_some() && !user.holds_item {
        return Err(ObjectRefusal::Item);
    }
    Ok(rule.item)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: ItemId = ItemId(700_000_001);

    fn object() -> ObjectState {
        ObjectState {
            position: Vec3::new(100.0, 0.0, 0.0),
            is_gone: false,
            rule: ObjectRule {
                reach_cm: 300,
                item: Some(KEY),
                minimum_level: 80,
                minimum_gear_score: 5_000,
            },
        }
    }

    fn user() -> ObjectUser {
        ObjectUser {
            position: Vec3::new(400.0, 0.0, 0.0),
            level: 80,
            gear_score: 5_000,
            holds_item: true,
        }
    }

    #[test]
    fn each_object_type_has_a_class() {
        for (index, kind) in ObjectKind::ALL.into_iter().enumerate() {
            assert_eq!(
                ObjectKind::parse(&format!("NewEnumerator{index}")),
                Some(kind)
            );
        }
        for wrong in ["NewEnumerator7", "NewEnumerator", "Door", ""] {
            assert_eq!(ObjectKind::parse(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn each_condition_has_its_refusal() {
        assert_eq!(check_use(&object(), &user()), Ok(Some(KEY)));
        let far = Vec3::new(400.5, 0.0, 0.0);
        let nowhere = Vec3::new(f32::NAN, 0.0, 0.0);
        for (user, refusal) in [
            (
                ObjectUser {
                    position: far,
                    ..user()
                },
                ObjectRefusal::Distance,
            ),
            (
                ObjectUser {
                    position: nowhere,
                    ..user()
                },
                ObjectRefusal::Distance,
            ),
            (
                ObjectUser {
                    level: 79,
                    ..user()
                },
                ObjectRefusal::Level,
            ),
            (
                ObjectUser {
                    gear_score: 4_999,
                    ..user()
                },
                ObjectRefusal::GearScore,
            ),
            (
                ObjectUser {
                    holds_item: false,
                    ..user()
                },
                ObjectRefusal::Item,
            ),
        ] {
            assert_eq!(check_use(&object(), &user), Err(refusal));
        }
    }

    #[test]
    fn an_object_that_is_gone_takes_no_item() {
        let mut object = object();
        object.is_gone = true;
        assert_eq!(check_use(&object, &user()), Err(ObjectRefusal::Gone));
    }

    #[test]
    fn an_object_without_an_item_asks_for_none() {
        let mut object = object();
        object.rule.item = None;
        let empty_handed = ObjectUser {
            holds_item: false,
            ..user()
        };
        assert_eq!(check_use(&object, &empty_handed), Ok(None));
    }
}
