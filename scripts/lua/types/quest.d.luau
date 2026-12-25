-- Types of the script API for the editor (luau-lsp). Generated from crates/ro-script/src/api:
-- cargo run -p ro-script --example script_api_files
-- The server never loads this file.

export type Ctx = {
	-- The player's level. Hooks: all.
	level: (self: Ctx) -> number,
	-- The player's class, a value of Class. Hooks: all.
	class: (self: Ctx) -> number,
	-- The player's nation, a value of Nation. Hooks: all.
	nation: (self: Ctx) -> number,
	-- Whether the inventory holds at least that many of the item. Hooks: all.
	has_item: (self: Ctx, id: number, count: number?) -> boolean,
	-- The state of a quest. Hooks: all.
	quest_state: (self: Ctx, key: string) -> "none" | "accepted" | "completed",
	-- The counter of a kill task of this quest; the first task is 0. Hooks: all.
	progress: (self: Ctx, task: number) -> number,
	-- Gives an item with the accept (only if the player holds none) or the turn-in. If it does not fit, neither happens. Hooks: accepted, turned_in.
	give_item: (self: Ctx, id: number, count: number?) -> (),
	-- Takes an item with the accept or the turn-in. If the player holds fewer, neither happens. Hooks: accepted, turned_in.
	take_item: (self: Ctx, id: number, count: number?) -> (),
	-- Raises the counter of a kill task of this quest, up to its target. Hooks: accepted, killed.
	add_progress: (self: Ctx, task: number, n: number) -> (),
	-- Counts a task of this quest as done for this turn-in; its item is not taken. Hooks: can_turn_in.
	waive_task: (self: Ctx, task: number) -> (),
	-- Sends the player a system message. Hooks: accepted, killed, turned_in.
	say: (self: Ctx, text: string) -> (),
	-- Refuses the accept or the turn-in and tells the player why; the first call counts. Hooks: can_accept, can_turn_in.
	refuse: (self: Ctx, text: string) -> (),
}

export type QuestNeeds = {
	items: { number }?,
	quests: { string }?,
}

export type QuestDefinition = {
	needs: QuestNeeds?,
	can_accept: ((ctx: Ctx) -> ())?,
	accepted: ((ctx: Ctx) -> ())?,
	killed: ((ctx: Ctx) -> ())?,
	can_turn_in: ((ctx: Ctx) -> ())?,
	turned_in: ((ctx: Ctx) -> ())?,
}

declare quest: {
	simple: (key: string) -> (),
	define: (key: string, definition: QuestDefinition) -> (),
}

declare Nation: {
	Karus: number, -- 1
	Elmorad: number, -- 2
}

declare Class: {
	LunaskarWarrior: number, -- 101
	LunaskarRogue: number, -- 102
	LunaskarMage: number, -- 103
	LunaskarPriest: number, -- 104
	Warrior: number, -- 105
	Warlord: number, -- 106
	Rogue: number, -- 107
	BountyHunter: number, -- 108
	Magician: number, -- 109
	Archmage: number, -- 110
	Priest: number, -- 111
	Paladin: number, -- 112
	ProteanWarrior: number, -- 201
	ProteanRogue: number, -- 202
	ProteanMage: number, -- 203
	ProteanPriest: number, -- 204
	ProteanWarriorNormal: number, -- 205
	ProteanKnight: number, -- 206
	ProteanRogueNormal: number, -- 207
	ProteanBountyHunter: number, -- 208
	ProteanMagician: number, -- 209
	ProteanArchmage: number, -- 210
	ProteanPriestNormal: number, -- 211
	ProteanPaladin: number, -- 212
}
