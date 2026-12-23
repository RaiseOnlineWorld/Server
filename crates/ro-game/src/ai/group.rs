//! The groups of the monster AI (`idle_group_type`, `TagTrigerGroup`; K205,
//! `docs/phase-4/re-monster-aggro.md` §6 and §10): who belongs to a monster's group, the Family
//! hand-over of a struck monster ([`assist`]) and the `PawnAtack` answer of a group whose member is
//! attacked ([`join_fight`]).
//!
//! **The scope of a group** ([`in_group`]) keys on the NPC family (`npc_stat.family_type`, the
//! actor's +0xf14 that `GetNpcFamily` reads): `Family` = the same family, `OtherFamily` = another
//! family, `NOGroup` = the monster alone. `AisID` names a specific id the data does not carry
//! (`idle_group_family` is 0 in all 1104 rows): such a monster is alone (registered). No row is
//! `OtherFamily` or `AisID`; 10 rows are `Family` (8 of family 23, 2 of family 252), none of them a
//! `PawnAtack` row.
//!
//! Both scans go over the instance's NPCs without allocation, once per think of a struck monster;
//! the `PawnAtack` one only when a profile can answer for its group ([`any_group_answerer`]).

use ro_content::{AiProfile, Content, TagTrigerGroup};

use super::decide::is_target;
use super::scan::{AiView, answers_attacks, horizontal_cm, hostile_to_players};
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::npc::{Npc, NpcKey};
use crate::unit::UnitRef;

/// Whether a monster whose group is `kind` and whose family is `own` counts a monster of family
/// `other` as a member of its group (see the module documentation). An unknown family is in no
/// group.
pub fn in_group(kind: TagTrigerGroup, own: Option<i32>, other: Option<i32>) -> bool {
    match (kind, own, other) {
        (TagTrigerGroup::Family, Some(own), Some(other)) => own == other,
        (TagTrigerGroup::OtherFamily, Some(own), Some(other)) => own != other,
        _ => false,
    }
}

/// The Family hand-over of `shouter` (Rise decides who assists, study S13: `idle_group_type` rows,
/// inside the shouter's `idle_group_radius`; HDKO decides who answers, `Monster.cpp:501-535`):
/// every other living, idle monster in the radius whose group holds the shouter takes `target`.
pub(super) fn assist(
    view: &InstanceView<'_>,
    ai_view: &AiView<'_>,
    shouter_key: NpcKey,
    shouter: &Npc,
    profile: &AiProfile,
    target: UnitRef,
    out: &mut Vec<Effect>,
) {
    let content = view.content();
    let radius_cm = profile.group.radius_cm;
    let shouter_family = ai_view.family(shouter.template);
    for (key, member) in view.npcs().iter() {
        if key == shouter_key || !member.is_alive() || !member.ai.is_idle() {
            continue;
        }
        let answers = horizontal_cm(shouter.unit.position, member.unit.position) <= radius_cm
            && content.ai.get(member.template).is_some_and(|p| {
                in_group(
                    p.group.kind,
                    ai_view.family(member.template),
                    shouter_family,
                )
            });
        if answers {
            out.push(Effect::NpcAssist { npc: key, target });
        }
    }
}

/// Whether any profile of `content` answers an attack on a member of its group: a `PawnAtack`
/// trigger with a group that can hold another monster (`Family`, `OtherFamily`). The build has none
/// (all 64 `PawnAtack` rows are `NOGroup`), so the tick skips [`join_fight`] there.
pub(super) fn any_group_answerer(content: &Content) -> bool {
    content.ai.iter().any(|p| {
        matches!(
            p.group.kind,
            TagTrigerGroup::Family | TagTrigerGroup::OtherFamily
        ) && p.aggro.as_ref().is_some_and(answers_attacks)
    })
}

/// The `PawnAtack` answer of a group (K205): `by` attacked `struck`. Every other living, idle
/// monster with a `PawnAtack` trigger, hostile to players, whose group holds `struck` inside its
/// `idle_group_radius` and with `by` inside its trigger's distance takes `by`. A monster's answer
/// to an attack on itself is its strike reaction ([`super::strike_reaction`]).
pub(super) fn join_fight(
    view: &InstanceView<'_>,
    ai_view: &AiView<'_>,
    struck_key: NpcKey,
    struck: &Npc,
    by: UnitRef,
    out: &mut Vec<Effect>,
) {
    let Some(attacker) = ai_view.unit(by).filter(is_target) else {
        return;
    };
    let content = view.content();
    let struck_family = ai_view.family(struck.template);
    for (key, member) in view.npcs().iter() {
        if key == struck_key || !member.is_alive() || !member.ai.is_idle() {
            continue;
        }
        let Some(profile) = content.ai.get(member.template) else {
            continue;
        };
        let Some(aggro) = profile.aggro.as_ref().filter(|a| answers_attacks(a)) else {
            continue;
        };
        let position = member.unit.position;
        let family = ai_view.family(member.template);
        let joins = horizontal_cm(position, attacker.position) <= aggro.distance_cm
            && horizontal_cm(position, struck.unit.position) <= profile.group.radius_cm
            && in_group(profile.group.kind, family, struck_family)
            && hostile_to_players(family);
        if joins {
            out.push(Effect::NpcAssist {
                npc: key,
                target: by,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_holds_the_family_its_kind_names() {
        use TagTrigerGroup::{AisId, Family, NoGroup, OtherFamily};
        assert!(in_group(Family, Some(23), Some(23)));
        assert!(!in_group(Family, Some(23), Some(252)));
        assert!(in_group(OtherFamily, Some(23), Some(252)));
        assert!(!in_group(OtherFamily, Some(23), Some(23)));
        for kind in [NoGroup, AisId] {
            assert!(!in_group(kind, Some(23), Some(23)), "{kind:?}: alone");
        }
        for kind in [Family, OtherFamily] {
            assert!(!in_group(kind, None, Some(23)), "{kind:?}: unknown family");
            assert!(!in_group(kind, Some(23), None), "{kind:?}: unknown family");
        }
    }
}
