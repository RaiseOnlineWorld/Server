# Batch — P9-401 teleport-reject display, P9-163 loot multicast, P9-158 char-info RPCs (2026-12-25)

From the 17.0.1 catalog + ro-pcap decode of session-1 and official-drop-all-MERGED (the two
field-decodable captures). No ids/names/IPs.

## P9-401 — s2c 0x38/0x01 town_teleport_reject display (RESOLVED)
`reject_reason` (catalog `tcp/opcodes/movement.toml`) maps only three values to a specific message:
- **1** = HP too low — "Your HP is not enough for town (%.1f)"
- **2** = recently damaged — "You took damage within %1.f sec. Wait for %.1f sec." (threshold 0x14BEEB554)
- **3** = same message, threshold 0x14BEEB558
- **any other value → generic fallback "An error occurred while teleporting to the town [Err-%d]"**

So the answer to P9-401: the client shows a specific string **only for reasons 1/2/3**; **every other
reason — including anything >14 — falls through to "…[Err-%d]"** with %d = the reason number. There is no
per-reason text beyond 1/2/3, so a reason >14 is indistinguishable to the player from any other unknown
code: `[Err-N]`. (In drop-MERGED, 0x38/0x01 fired 23×; reasons 2/3 are the town-return cooldown path.)

## P9-163 — which loot triggers LootNotificationMultiCast
`LootNotificationMultiCast` is a **multicast** on MMOPlayerCharacter_C (class net cache of
ModularPlayerCharacter_C). In the 383-kill drop capture it **fired 0×** — ordinary loot pickup rides
**`RobItemClinet` (169×), `Loot*` (147×), `LootItem` (9×), `LootBox`/`LootContainer` (15× each),
`LootingOptionsResult`**, never LootNotificationMultiCast. So **ordinary farming loot does NOT trigger
it**; being a multicast (server → all clients), it is a broadcast loot announcement reserved for a special
case (a rare/global drop notice, analogous to the upgrade announce), which did not occur in 383 kills.
Which specific loot triggers it needs a capture containing such a rare-drop broadcast.

## P9-158 — what triggers SendMyInfo + SendSkillPoint
Both are MMOCharacter_C RPCs (present in the class net caches of ModularPlayerCharacter_C and NPC_C).
Checked both field-decodable captures: **SendMyInfo and SendSkillPoint fired 0×** in session-1 and in
official-drop-all-MERGED. So their triggers are **not in these captures** — by their names they are the
character-info sync (SendMyInfo) and skill-point value sync (SendSkillPoint), expected at character
select / login or on the skill window / level-up, none of which is in a mid-session farming capture.
Catalog-defined by reflection; on-wire trigger needs a login/char-select or skill/level capture.

## Net
P9-401 resolved (only reasons 1/2/3 have text; all else incl. >14 → "[Err-N]"). P9-163: ordinary loot uses
RobItemClinet/LootItem, not the multicast — LootNotificationMultiCast is a special/rare broadcast absent
from 383 kills. P9-158: SendMyInfo/SendSkillPoint not fired in the available captures; triggers are
login/char-select/skill-window/level-up events not captured here.
