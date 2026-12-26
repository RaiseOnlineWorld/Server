//! NPC and monster templates (`content.npc_template`, Rise `MonsterInfoDb`), the placed actors the
//! server opens at join (`content.map_replicated_actor`), the `InitNpcClinet` values of the seeded
//! NPCs (`content.npc_stat`, `npc_init_seed.md`). The server values of every NPC and monster are
//! in [`crate::NpcStatTable`] (`npc_stat.rs`).

use std::collections::BTreeMap;

use glam::Vec3;
use ro_protocol::enums::Nation;
use ro_util::NpcId;

use crate::ValueStatus;

/// `BoxLife` of a template (`content.npc_template.box_life`: 0, 120 or 180): Rise's loot-box life
/// (`AICharacter_C.BoxLifeTime`), kept as the table number because its unit is open (seconds by
/// magnitude, `fpl` §5.5); 0 = the template sets none. Read by Task 30 under its registered guess.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawBoxLife(pub f32);

/// One NPC or monster template (npc_template.md). Not loaded, because their meaning or unit is
/// unresolved (R-PROTO-1): `Nation` (free-text label), `SSID`, `SITEM`, `NpcRank` (enum link by
/// name only); the skill waits are part of the AI profile ([`crate::AiProfile`]); not needed yet:
/// decal size, mesh offset, material override.
#[derive(Debug, Clone, PartialEq)]
pub struct NpcTemplate {
    /// The MonsterInfoDb row key, the id sent on the wire (never the `SSID` column).
    pub npc_id: NpcId,
    /// Display name; NPCs carry their role in brackets ("[Potion Merchant] Althea").
    pub name: String,
    /// Blueprint class of the actor.
    pub actor_class_path: String,
    /// Skeletal mesh asset.
    pub skeletal_mesh_path: String,
    /// Animation Blueprint class.
    pub animation_instance_path: String,
    /// Collision capsule, UE units (cm).
    pub capsule_height_cm: f32,
    /// Collision capsule radius, UE units (cm).
    pub capsule_radius_cm: f32,
    /// Pawn capsule, UE units (cm).
    pub pawn_capsule_height_cm: f32,
    /// Pawn capsule radius, UE units (cm).
    pub pawn_capsule_radius_cm: f32,
    /// Actor scale X.
    pub scale_x: f32,
    /// Actor scale Y.
    pub scale_y: f32,
    /// Actor scale Z.
    pub scale_z: f32,
    /// Monster family (`MonstersFamilyGroup` where the value is a member; 9, 180 and 252 are not).
    pub family_type: i32,
    /// Title id, sent as `NpcTitle` in `InitNpcClinet`.
    pub npc_title: i32,
    /// The actor cannot be targeted.
    pub is_target_select_disabled: bool,
    /// `BoxLife`: the loot-box life of the template, unit open.
    pub box_life: RawBoxLife,
}

/// Rotation of a placed actor, degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation {
    /// Pitch, degrees.
    pub pitch_deg: f32,
    /// Yaw, degrees.
    pub yaw_deg: f32,
    /// Roll, degrees.
    pub roll_deg: f32,
}

/// Location and rotation of a placed actor in the level (`map_replicated_actor.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Location in the level, UE units (cm); f32 inside the server (spec 6.4).
    pub location_cm: Vec3,
    /// Rotation in the level.
    pub rotation: Rotation,
}

/// A placed level actor the server opens an actor channel for when a player joins the level
/// (`content.map_replicated_actor`). It is exported by path (static NetGUID): its name and class
/// identify it; its position never goes on the wire (spec §17).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelActor {
    /// Actor name in the level, as the network path names it (`SylasSupplyMerchant2`).
    pub actor_name: String,
    /// Class name (`NPC_C`, `ChatAreaMaradon_C`, `WorldSettings`): selects the catalog class.
    pub actor_class: String,
    /// The NPC a placed `NPC_C` stands for (its `SSid`); `None` for the other classes.
    pub npc_id: Option<NpcId>,
    /// `None` only for an actor without a root component (`WorldSettings`).
    pub placement: Option<Placement>,
}

/// The `InitNpcClinet` values of one NPC (`content.npc_stat`, `npc_init_seed.md`): a row is a seed
/// only when every one of these columns but `maximum_mana` is filled.
#[derive(Debug, Clone, PartialEq)]
pub struct NpcInitSeed {
    /// The NPC id (`npc_stat.npc_id`).
    pub npc_id: NpcId,
    /// `NpcName`: the name the server sends.
    pub name: String,
    /// `NpcType` (`NpcTable.m_tNpcType`, plain u8).
    pub npc_type: u8,
    /// `SellingGrup` (`NpcTable.m_iSellingGroup`).
    pub selling_group: i32,
    /// `NpcLevel` (`NpcTable.m_sLevel`).
    pub level: i32,
    /// `NpcTitle` (`NpcTable.m_byTitle`).
    pub title: i32,
    /// `BoxDropType` (plain u8; a non-zero value needs G-P1-04 first).
    pub box_drop_type: u8,
    /// Maximum HP (`NpcTable.m_iMaxHP`): `hp` and `MaxHp` of the NPC_C open and of the TCP 0x03/0x05
    /// spawn entry.
    pub maximum_health: i32,
    /// Maximum MP (`NpcTable.m_sMaxMP`): `mana` and `max_mana` of the TCP 0x03/0x05 spawn entry;
    /// `None` while not observed (`npc_stat.maximum_mana` NULL). Not an `InitNpcClinet` value: a row
    /// is a seed without it.
    pub maximum_mana: Option<i32>,
    /// The weakest status of these values (`npc_stat_value_status`; `maximum_mana` only when filled);
    /// `Guessed` values are listed in the guessed-values register (R-PROTO-10).
    pub status: ValueStatus,
}

/// What a placed NPC tells the client in its open beside its state (`content.map_npc_presentation`),
/// from client build 2026-12-17 on; `None` and `false` are the class defaults, which are not sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NpcPresentation {
    /// Asset path of the window class the NPC opens (`NpcWidget`).
    pub window_path: Option<String>,
    /// The nation the NPC belongs to (`NpcNation`).
    pub nation: Option<Nation>,
    /// The description (`NpcDescriptionMsg`).
    pub description: Option<NpcDescription>,
    /// `isTutorialNpc`.
    pub is_tutorial: bool,
}

/// A text of the client with its localization key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcDescription {
    /// The localization key.
    pub key: String,
    /// The text in the source language.
    pub source: String,
}

/// NPC templates by id, the placed actors per level and the NPC init seeds.
#[derive(Debug, Default)]
pub struct NpcTable {
    templates: BTreeMap<NpcId, NpcTemplate>,
    level_actors: BTreeMap<String, Vec<LevelActor>>,
    init_seeds: BTreeMap<NpcId, NpcInitSeed>,
    /// By level path, then actor name.
    presentations: BTreeMap<String, BTreeMap<String, NpcPresentation>>,
}

impl NpcTable {
    pub(crate) fn new(
        templates: Vec<NpcTemplate>,
        level_actors: BTreeMap<String, Vec<LevelActor>>,
        init_seeds: Vec<NpcInitSeed>,
    ) -> Self {
        Self {
            templates: templates.into_iter().map(|t| (t.npc_id, t)).collect(),
            level_actors,
            init_seeds: init_seeds.into_iter().map(|s| (s.npc_id, s)).collect(),
            presentations: BTreeMap::new(),
        }
    }

    /// The table with the presentation of placed NPCs: `(level_path, actor_name, values)`.
    pub(crate) fn with_presentations(
        mut self,
        rows: impl IntoIterator<Item = (String, String, NpcPresentation)>,
    ) -> Self {
        for (level, actor, values) in rows {
            self.presentations
                .entry(level)
                .or_default()
                .insert(actor, values);
        }
        self
    }

    /// What the placed NPC `actor_name` of `level_path` tells the client beside its state; `None`
    /// when everything is the class default.
    pub fn presentation(&self, level_path: &str, actor_name: &str) -> Option<&NpcPresentation> {
        self.presentations.get(level_path)?.get(actor_name)
    }

    /// Number of placed NPCs with a presentation.
    pub fn presentation_count(&self) -> usize {
        self.presentations.values().map(BTreeMap::len).sum()
    }

    /// The placed actors of `level_path` (`/Game/Maps/Dorion/L_Dorion`) the server opens at join, by
    /// actor name; empty for an unknown level.
    pub fn level_actors(&self, level_path: &str) -> &[LevelActor] {
        self.level_actors.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// The `InitNpcClinet` values of `npc_id`, if the NPC is seeded.
    pub fn init_seed(&self, npc_id: NpcId) -> Option<&NpcInitSeed> {
        self.init_seeds.get(&npc_id)
    }

    /// Number of placed actors over all levels.
    pub fn level_actor_count(&self) -> usize {
        self.level_actors.values().map(Vec::len).sum()
    }

    /// Number of seeded NPCs.
    pub fn init_seed_count(&self) -> usize {
        self.init_seeds.len()
    }

    /// The template of `npc_id`, if it exists.
    pub fn template(&self, npc_id: NpcId) -> Option<&NpcTemplate> {
        self.templates.get(&npc_id)
    }

    /// The templates' ids, ascending.
    pub fn ids(&self) -> impl Iterator<Item = NpcId> {
        self.templates.keys().copied()
    }

    /// Number of templates.
    pub fn len(&self) -> usize {
        self.templates.len()
    }

    /// `true` if no template is loaded.
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }
}
