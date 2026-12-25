//! A small catalog and script hosts over texts.
#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "each test binary uses a part of it"
)]

use std::sync::Arc;

use ro_content::quest::TaskIndex;
use ro_content::{Nation, PlayerClass};
use ro_game::quest::script::{
    QuestContext, QuestHook, QuestScriptError, QuestScripts, ScriptAnswer, ScriptQuestState,
};
use ro_script::{LuaScripts, QuestIndex, ScriptError, ScriptLimits, ScriptSet, ScriptSources};
use ro_util::{ItemId, ManualClock, QuestId, QuestKey};

/// The quests of the test catalog; the test scripts register all three.
pub const A: QuestId = QuestId(1);
pub const B: QuestId = QuestId(2);
pub const C: QuestId = QuestId(3);
/// Registers `B` and `C`, so that a test writes only its own quest `Zone/A`.
pub const REST: &str = "quest.simple(\"Zone/B\")\nquest.simple(\"Zone/C\")\n";

pub const SCROLL: ItemId = ItemId(910_352_000);
pub const SWORD: ItemId = ItemId(120_110_041);

pub fn index() -> QuestIndex {
    let key = |name: &str| {
        QuestKey::from_asset_path(&format!("/Game/MMO/Quests/Zone/{name}.{name}")).unwrap()
    };
    QuestIndex::new(
        [(key("A"), A), (key("B"), B), (key("C"), C)],
        [SCROLL, SWORD],
    )
    .unwrap()
}

pub fn clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(0))
}

/// Compiles `text` as `special/a.luau` beside [`REST`].
pub fn compile(text: &str) -> Result<Arc<ScriptSet>, ScriptError> {
    let sources = ScriptSources::from_texts([("rest.luau", REST), ("special/a.luau", text)]);
    ScriptSet::compile(&sources, index(), ScriptLimits::default(), clock())
}

pub fn host(text: &str) -> LuaScripts {
    LuaScripts::new(compile(text).unwrap(), clock()).unwrap()
}

/// A host whose quest `A` runs `body` in `hook`.
pub fn with_hook(hook: &str, body: &str) -> LuaScripts {
    host(&format!(
        "quest.define(\"Zone/A\", {{\n{hook} = function(ctx)\n{body}\nend }})"
    ))
}

pub fn context() -> QuestContext {
    QuestContext {
        level: 75,
        class: PlayerClass::Archmage,
        nation: Nation::Elmorad,
        items: vec![(SCROLL, 3)],
        quests: vec![
            (A, ScriptQuestState::None),
            (B, ScriptQuestState::Completed),
        ],
        tasks: 2,
        progress: vec![(TaskIndex(0), 7), (TaskIndex(1), 0)],
    }
}

/// One call of quest `A` in a fresh tick.
pub fn call(scripts: &mut LuaScripts, hook: QuestHook) -> Result<ScriptAnswer, QuestScriptError> {
    scripts.begin_tick();
    scripts.call(hook, A, &context())
}

/// The answer of a plain quest.
pub fn standard() -> Result<ScriptAnswer, QuestScriptError> {
    Ok(ScriptAnswer::Standard(Vec::new()))
}
