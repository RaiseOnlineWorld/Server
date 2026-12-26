-- Types of the script API for the editor (luau-lsp). Generated from crates/ro-script/src/api:
-- cargo run -p ro-script --example script_api_files
-- The server never loads this file.

export type Who = {
	team: (self: Who) -> number?,
	class: (self: Who) -> number,
	level: (self: Who) -> number,
	nation: (self: Who) -> number,
}

export type Unit = {
	id: (self: Unit) -> number,
	is_boss: (self: Unit) -> boolean,
	group: (self: Unit) -> string,
}

export type Ev = {
	-- The event's code. Hooks: all.
	code: (self: Ev) -> string,
	-- The number of the running stage; nil for an event without stages. Hooks: all.
	stage: (self: Ev) -> number?,
	-- Seconds until the end; nil for an event without a fixed length. Hooks: all.
	time_left: (self: Ev) -> number?,
	-- The score of a team as the hook began. Hooks: all.
	score: (self: Ev, team: number) -> number,
	-- The players inside: of a team, or all of them for 0. Hooks: all.
	players: (self: Ev, team: number?) -> number,
	-- The living monsters of a spawn group of the event. Hooks: all.
	alive: (self: Ev, group: string) -> number,
	-- A number, text or switch of the event's configuration; nil when it is not set. Hooks: all.
	config: (self: Ev, key: string) -> (number | string | boolean)?,
	-- A number kept with ev:set in this run; 0 when none was. Hooks: all.
	get: (self: Ev, name: string) -> number,
	-- Keeps a number for this run, up to 32 of them. An event of a zone has it again after a restart. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	set: (self: Ev, name: string, n: number) -> (),
	-- Adds to the score of a team, or takes from it; it never falls below 0. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	add_score: (self: Ev, team: number, n: number) -> (),
	-- Goes to a stage of the event. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	set_stage: (self: Ev, number: number) -> (),
	-- Calls the hook timer after so many seconds, up to 16 timers at once. The same name starts again. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	timer: (self: Ev, name: string, seconds: number) -> (),
	-- Brings a spawn group of the event. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	spawn: (self: Ev, group: string) -> (),
	-- Takes a spawn group of the event away, without loot. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	despawn: (self: Ev, group: string) -> (),
	-- Shows a text of the event to everybody in it. The numbers stand in the places {1}, {2} of the text. Hooks: all.
	notice: (self: Ev, key: string, ...number) -> (),
	-- Shows a text of the event to one team. Hooks: all.
	notice_team: (self: Ev, team: number, key: string, ...number) -> (),
	-- Ends the run: the team won. The first result counts; what it pays stands in the tables. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	win_team: (self: Ev, team: number) -> (),
	-- Ends the run: the player won. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	win_player: (self: Ev, who: Who) -> (),
	-- Ends the run: nobody was better. Hooks: started, stage, timer, player_entered, player_left, unit_killed, decide.
	draw: (self: Ev) -> (),
}

export type EventDefinition = {
	texts: { [string]: { [string]: string } }?,
	started: ((ev: Ev) -> ())?,
	stage: ((ev: Ev, number: number) -> ())?,
	timer: ((ev: Ev, name: string) -> ())?,
	player_entered: ((ev: Ev, who: Who) -> ())?,
	player_left: ((ev: Ev, who: Who) -> ())?,
	unit_killed: ((ev: Ev, unit: Unit, who: Who?) -> ())?,
	decide: ((ev: Ev) -> ())?,
	ended: ((ev: Ev, result: "team_1" | "team_2" | "player" | "draw" | "nobody") -> ())?,
}

declare event: {
	simple: (code: string) -> (),
	define: (code: string, definition: EventDefinition) -> (),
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
