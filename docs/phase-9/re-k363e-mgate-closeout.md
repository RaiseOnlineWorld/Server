# K363 / P8-MGATE-1 — closeout: HP/MP TCP gate + bank/montage meanings (2026-12-26)

Final static pass over the 39 mgate rows. The remaining groups' fields resolve from the names + the cited
RE (re-bank.md, R3-10); the one cross-cutting blocker is named.

## P9-456 — fields resolved; the single blocker is the native 0x84 gate
All P9-456 records (`0x84` actor_hp/mp/res-hp-type/invisibility/player-helper variants, `0x07` hp_set/mp_set,
`0x13` char_state_full_init 53 fields, `0x15` name_message hp/mp) already have **every field meaning in the
catalog**. They share one open question: **what login-time server setting gates the client's `0x84`
writer** (Phase 4 Task 23: the writer returns unless a flag in the client's settings block is on). That flag
is **native** — it is not an SDK property (`ClientSettingsSave_C` is the player's own graphics save, not the
gate), so it needs a Ghidra/live read of the 0x84-writer gate + a recording where the official server turns
it on (the official HP path today is the UDP `hp` property + `0x08`/`0x15` scope-0, never `0x84`). No new
static resolution to add; the fields are build-ready, the trigger is the native flag.

## P9-457 — Task-26 montage/sound/death rows (meanings + one removal)
- `Client_SetAreaMaxHPBonusResult(BonusValue : i32)` — **BonusValue = the area's flat max-HP bonus**, the
  value the client asked for via `Server_SetAreaMaxHPBonus` and the server echoes back (R3-10). (Request
  refused `low`, K219.)
- `ClinetDeatNotice` — all six params already `verified`; the native twin `ClinetNativeDeatNotice` (which we
  send) carried the 14 PvP deaths of D6A; `EDeathNoticeType` = {DeathNotice, DeathNoticeRival,
  DeathNoticeNone}.
- `Multi_PlayMontage(Montage : object)` — **Montage = the animation-montage asset** to multicast-play on the
  actor; `Multi_PlaySound(Sound : object)` — **Sound = the sound asset** to multicast-play. Both are
  cosmetic multicasts, never seen (the client plays these from its own state today).
- `multiCastRunMontage` — **REMOVED from build 2026-12-17** (`ModularPlayerCharacter_C`'s package no longer
  has it); its request `serverRunMontage` is refused `low`. So it is **never_sent for 17.x** — mark it gone,
  not pending (K363: back to the user that this one is removed, not "never sent by choice").

## P9-458 — bank / inventory-move records (R-PROTO-1 meaning fills, from re-bank.md)
- `BankaToBankaMoveClinet(DropBankaSlot : i32, slot : i32, DropSlotInfo : InventorySlotInfo, SlotInfo :
  InventorySlotInfo)` — a **bank→bank** move: `DropBankaSlot` = source bank slot index, `slot` = destination
  bank slot index, `DropSlotInfo`/`SlotInfo` = the `InventorySlotInfo` (item id/count/…) of the two slots
  after the move (re-bank.md: the BP writes both bank slots).
- `ClientBankaToInventory(BankItem : InventorySlotInfo, BankSlotIndex : i32, InventoryItem :
  InventorySlotInfo, InventorySlotIndex : i32)` — a **bank↔inventory** move: writes
  `BankaArray[BankSlotIndex] = BankItem` and `InventoryArray[InventorySlotIndex] = InventoryItem`.
- `UpdateInventoryBanka(ItemsArray : <array>, BankaGold : fstring)` — the **bank-list push**; the client
  self-calls it at login from the `0x31` bank list, writing the filled elements. `ItemsArray` = the bank
  items (array of `InventorySlotInfo`; the inner element type is still `unresolved`/`guessed`), `BankaGold`
  = the bank's gold as a text string.
- `MoveInventoryStackClinet` — inventory stack move; the observed `0x30` moves were answered by the native
  twin `OnClientMoveInventoryStack` (`0x30/0x01`), not this RPC (only empty-slot moves seen).
- `0x34/0x01 item_durability_update_actor` — another actor's item durability (the self path is `0x34`
  `item_durability_update_self`, 2,746× on 2026-12-22); the actor variant was never captured.

All resolved to build; the official server was never observed sending these (the server answers bank moves
with `SendClinetBankaIslem` and durability with the self `0x34`), so each stays recording-gated for the
"sent when" question, with the field meanings above.

## 39-row status
Reviewed all 39. Static resolution added: captcha shape (paramless + `Server_ResponseCpt`), anti-cheat
1:1 exchange, beacon user-info portal-only, one-char kick (`LoginType=3`), ClientSpyMod, ClinetTravelZone
(6 fields), dungeon wait-list, and the P9-457/458 meanings above. The remainder is uniformly gated on the
NEXT-RECORDING captures or a Ghidra/live handler read (the native 0x84 gate; the ClientSpyMod/ClientZblock
handlers; the "sent-when" of the never-seen rows) — none has further SDK/locres resolution to give.
