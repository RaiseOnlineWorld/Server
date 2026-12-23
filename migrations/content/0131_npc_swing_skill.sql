-- Phase 4 Task 38c: the skill an ordinary monster lands instead of the hit of a swing.
-- Design: docs/data/tables/npc_swing_skill.md. Evidence: docs/phase-4/monster-skills.md section 2.
--
-- Switched on: the three monsters whose skill the official session of 2026-12-12 shows, Lizardman by decision
-- K241 (seen twice, on another player). Every other row is a proposal for the user and is off. Lizardman lands
-- the skill named Seer and not the one named Lizardman, so a matching name proves nothing.
-- No foreign keys: content.npc_template and content.magic are filled by the import, after the migrations.

CREATE TABLE content.npc_swing_skill (
    npc_id         integer NOT NULL,
    magic_id       integer NOT NULL,
    chance_percent smallint NOT NULL,
    is_enabled     boolean NOT NULL,
    row_status     text NOT NULL,
    row_basis      text NOT NULL,
    CONSTRAINT npc_swing_skill_pkey PRIMARY KEY (npc_id, magic_id),
    CONSTRAINT npc_swing_skill_chance_percent_check CHECK (chance_percent BETWEEN 1 AND 100),
    CONSTRAINT npc_swing_skill_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed')),
    CONSTRAINT npc_swing_skill_row_basis_check CHECK (row_basis <> '')
);
COMMENT ON TABLE content.npc_swing_skill IS 'server: new; the skill an ordinary monster lands instead of the hit of a swing';
COMMENT ON COLUMN content.npc_swing_skill.npc_id IS 'server: new; content.npc_template.npc_id';
COMMENT ON COLUMN content.npc_swing_skill.magic_id IS 'server: new; content.magic.magic_id';
COMMENT ON COLUMN content.npc_swing_skill.chance_percent IS 'server: new; unit: percent of the swings (1 to 100)';
COMMENT ON COLUMN content.npc_swing_skill.is_enabled IS 'server: new; false = a proposal that waits for the user, not loaded';
COMMENT ON COLUMN content.npc_swing_skill.row_status IS 'server: new; verified, observed or guessed (R-PROTO-10)';
COMMENT ON COLUMN content.npc_swing_skill.row_basis IS 'server: new; the evidence of the row';

INSERT INTO content.npc_swing_skill (npc_id, magic_id, chance_percent, is_enabled, row_status, row_basis) VALUES
    (70002, 29979225, 20, true, 'observed', 'official session 2026-12-12: 46 of its 237 swings landed Curse I instead of a hit (19.4 percent; the statistics tool counts 46 of 224, 20.5)'),
    (70003, 29979224, 20, true, 'guessed', 'official session 2026-12-12: 4 of its 25 swings landed Curse II instead of a hit: the skill is observed, the chance is guessed'),
    (70020, 29951106, 20, true, 'guessed', 'official session 2026-12-12: 2 swings of a Lizardman at another player landed the skill named Seer: the skill is observed, the chance is guessed; switched on by the user (K241)'),
    (40004, 29979316, 20, false, 'guessed', 'proposal, Troll Chieftain: a fighter: a strong stroke by level'),
    (40005, 29979644, 20, false, 'guessed', 'proposal, Poisonous Scorpion: poisonous by name: a poison by level'),
    (40006, 29979644, 20, false, 'guessed', 'proposal, Pit Scorpion: poisonous by name: a poison by level'),
    (40010, 29979644, 20, false, 'guessed', 'proposal, Red Scorpion: poisonous by name: a poison by level'),
    (40017, 29979315, 20, false, 'guessed', 'proposal, Goblin Warrior: a fighter: a strong stroke by level'),
    (40019, 29951158, 20, false, 'guessed', 'proposal, Giant Hornet: the skill of its own name'),
    (40030, 29979314, 20, false, 'guessed', 'proposal, Barbarian Orc: a fighter: a strong stroke by level'),
    (40032, 29979218, 20, false, 'guessed', 'proposal, Poisonous Skeleton: poisonous by name: a poison by level'),
    (40041, 29979300, 20, false, 'guessed', 'proposal, Beastman Mage: a caster of the lightning kind, or a soul: Stun has the shape of the Oracle row'),
    (40042, 29979610, 20, false, 'guessed', 'proposal, Axe Brute: a fighter: a strong stroke by level'),
    (40044, 29979610, 20, false, 'guessed', 'proposal, Giant Troll: a fighter: a strong stroke by level'),
    (40047, 29951108, 20, false, 'guessed', 'proposal, Oracle: the skill of its own name'),
    (40048, 29979213, 20, false, 'guessed', 'proposal, Cyclops: a giant or golem: a heavy blow by level'),
    (40049, 29979213, 20, false, 'guessed', 'proposal, Dread Cyclops: a giant or golem: a heavy blow by level'),
    (40050, 29979218, 20, false, 'guessed', 'proposal, Snake Queen: poisonous by name: a poison by level'),
    (40053, 29979213, 20, false, 'guessed', 'proposal, Fat Ogre: a giant or golem: a heavy blow by level'),
    (40056, 29979225, 20, false, 'guessed', 'proposal, Harpy: a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind'),
    (40058, 29979225, 20, false, 'guessed', 'proposal, Scavenging Harpy: a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind'),
    (40059, 29951107, 20, false, 'guessed', 'proposal, Soothsayer: the skill of its own name'),
    (40060, 29979225, 20, false, 'guessed', 'proposal, Ravenous Harpy: a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind'),
    (40061, 29979224, 20, false, 'guessed', 'proposal, Harpy Queen: the strongest harpies: Curse II as Cunning Harpie (observed)'),
    (60006, 29979212, 20, false, 'guessed', 'proposal, Cyclops: a giant or golem: a heavy blow by level'),
    (60007, 29979212, 20, false, 'guessed', 'proposal, Dread Cyclops: a giant or golem: a heavy blow by level'),
    (60009, 29979229, 20, false, 'guessed', 'proposal, Black Mummy: the skill of its own name'),
    (60010, 29979224, 20, false, 'guessed', 'proposal, Diviner: undead: a curse by level; one player names the Undead King beside the harpies'),
    (60012, 29979225, 20, false, 'guessed', 'proposal, Scavenging Harpy: a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind'),
    (60013, 29979225, 20, false, 'guessed', 'proposal, Ravenous Harpy: a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind'),
    (60016, 29979223, 20, false, 'guessed', 'proposal, Undead King: undead: a curse by level; one player names the Undead King beside the harpies'),
    (60017, 29979223, 20, false, 'guessed', 'proposal, Deathlord: undead: a curse by level; one player names the Undead King beside the harpies'),
    (60019, 29951108, 20, false, 'guessed', 'proposal, Oracle: the skill of its own name'),
    (60020, 29951107, 20, false, 'guessed', 'proposal, Soothsayer: the skill of its own name'),
    (60025, 29979300, 20, false, 'guessed', 'proposal, Soul: a caster of the lightning kind, or a soul: Stun has the shape of the Oracle row'),
    (70004, 29979225, 20, false, 'guessed', 'proposal, Crimson Harpie: a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind'),
    (70005, 29979224, 20, false, 'guessed', 'proposal, Wingrend: the strongest harpies: Curse II as Cunning Harpie (observed)'),
    (70006, 29979229, 20, false, 'guessed', 'proposal, Black Mummy: the skill of its own name'),
    (70007, 29979224, 20, false, 'guessed', 'proposal, Overseer: undead: a curse by level; one player names the Undead King beside the harpies'),
    (70010, 29979223, 20, false, 'guessed', 'proposal, Undead King: undead: a curse by level; one player names the Undead King beside the harpies'),
    (70011, 29979217, 20, false, 'guessed', 'proposal, Venom Golem: poisonous by name: a poison by level'),
    (70015, 29951105, 20, false, 'guessed', 'proposal, Stinger: the skill of its own name'),
    (70019, 29979212, 20, false, 'guessed', 'proposal, Runic Golem: a giant or golem: a heavy blow by level'),
    (70021, 29979212, 20, false, 'guessed', 'proposal, Ogre: a giant or golem: a heavy blow by level'),
    (70025, 29979222, 20, false, 'guessed', 'proposal, Lord of the Undead: undead: a curse by level; one player names the Undead King beside the harpies'),
    (70034, 29979300, 20, false, 'guessed', 'proposal, Soul: a caster of the lightning kind, or a soul: Stun has the shape of the Oracle row');
