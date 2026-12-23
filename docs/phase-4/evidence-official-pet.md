# The pet on the official server (capture 2026-12-22, build 2026-12-17; decoded to the last bit by a3caf18a6825fce73)

A. UDP actor. Pet_C derives from BP_NPC_Base_C in our class data: the monster's handles apply, the new build moved none. All 9 opens (344 bits) hold only:
- 5 RemoteRole 1; 13 Owner = NetGUID of its AI controller (actor + 2, never opened as a channel); 14 Role 3
- 15 Instigator = the OWNER'S player pawn, already open (the owner link)
- 19 Controller = same as Owner; 35 bProxyIsCharacterMovementActive true; 36 ReplicatedMovementMode 1 (3 = falling once, corrected 1.4 s later)
- 56 IRep = the TCP actor id (tie between UDP actor and TCP unit)
- 63 hp 6, 64 MaxHp 6; 70 SpawnSSid = pet number: 100031 Otto, 100211 Kitty, 100019 Puppy
Not sent: OwnerPlayer, PetName, m_unitType, LootRadius. Later 31-bit blocks = handles 5 and 14 again; the 25-bit one = handle 36.
Sub-object BehaviorComponent (actor + 4) with an EMPTY block (0 bits), as with monsters.

B. TCP unit. After the open the client asks c2s 0x03/0x05 (kind 1, id = IRep); answer s2c 0x03/0x05 with one entry: selector 1, unit_type 3, HP 6/6, mana 2000/2000, nation 0, level 50, box_drop_type 0, clan -1, inner_sub 3. Name text = "<" + owner's character name + ">", not the pet's name. An empty 0x03/0x06 list follows.
Movement: s2c 0x02/0x02, actor_kind 1, median 277 ms apart (10-90 %: 187-317), the monster's flags (43, 171, 235, 163, 35), mode 1.
Owner's teleport: s2c 0x05 for the player and, 0-0.4 s later, s2c 0x05 with actor_kind 100, the PET's id, the owner's target position (5 of 6 matched moves by kind 1/3).

C. Summon (7 times): c2s 0x19 phase 1, cast_mode 2, skill = pet skill (30076581 "Otto", 30076603 "Kitty Type5"; magic type 18, ReCastTime 2.0), position 0,0,0. s2c 0x19 same skill (18-96 ms), s2c 0x20 success (46-96 ms), UDP open 0.15-0.30 s after the request. No 0x14, 0x23, 0x33, no "spawn" push on TCP.
Place: 200 cm straight BEHIND the player in 5 of 7 (others 468 and 51 cm, also behind, player position may be old).

D. Dismissal (6 times): the SAME skill cast again (toggle), same two answers, the channel closes "Destroyed" 0.36-0.44 s after the request; no TCP record. Leaving view: "Relevancy".

E. Range: 6,000 cm in the client's GetLootNpc (re-mount-pet.md section 8); largest seen 5,412 cm (from the pet).

F. Looting (194 own pick-ups): no client request; speed to a box 600 cm/s, following ~750 (404-1,182); nearest box to the pet first, one after the other; pick-up at median 304 cm (95 % <= 504, max 591), after 0.18 s when already within 350; death to pick-up median 3.8 s; boxes with nothing the filter allows are left; items by ClientReceiveLoot to the owner.

Not in the recording: owner's death, logout, zone change; which bytes of the type-18 row say "pet".
