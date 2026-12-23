# C3 — 17.0.0 new-call enum widths + native-reader items (2026-12-23)

Source for enum values: `build17-live/enums.jsonl` (enum name→value, dumped live from the 17.0.0 client). Source for struct-field enum types: `SDK-Ingame_17.h` (struct members) + NEW-CALLS.md. No guessed values.

## New-call EnumProperty widths

Bit width = bits to hold the enum's highest value (`max.bit_length()`); the exact on-wire encoding (e.g. `SerializeInt(max)` vs full byte, whether a `_MAX` sentinel counts) is the serializer's call — the enum + highest value are given so it follows deterministically.

### DEFINITIVE (struct-field enums + the named reason enum)
| Call / struct | field | enum | count | highest value | width |
|---|---|---|---|---|---|
| Server_ClanBankaRequest → `ClanBankaPortalRequest` | Op | **EClanBankaPortalOp** | 10 | 9 | 4 bits |
| Client_ClanBankaResponse → `ClanBankaPortalResponse` | Op | EClanBankaPortalOp | 10 | 9 | 4 bits |
| Client_ClanBankaResponse → `ClanBankaPortalResponse` | Result | **EClanBankaPortalResult** | 20 | 19 | 5 bits |
| Client_ClanBankaClosedByServer | Reason | **EClanBankaCloseReason** | 8 | 7 | 3 bits |
| /playerinfo equipment error answer | (reason) | **EPlayerEquipmentInfoReason** | 9 | 8 | 4 bits |

EClanBankaPortalOp values: Open=0, PutItem=1, TakeItem=2, MoveItem=3, PutGold=4, TakeGold=5, … up to 9. EClanBankaPortalResult: Success=0, Failed=1, Disabled=2, LoadFailed=3, DbError=4, InvalidSlot=5, … up to 19. EClanBankaCloseReason: None=0, LeftClan=1, PremiumExpired=2, SessionExpired=3, Disabled=4, LockLost=…, up to 7. EPlayerEquipmentInfoReason: None=0, AuthorityError=1, InvalidPlayer=2, DistanceError=3, NeedEquipmentViewCoupon=4, … up to 8. (Full lists in enums.jsonl.)

### INFERRED — confirm with one live read_class (EnumProperty PARAMS, not named in the bulk dump)
These are direct UFunction EnumProperty parameters; the bulk object dump does not name a parameter's enum, and I closed the client before this item came in. Their semantics make the enum obvious, but per "no guessing" they are marked to-confirm (next trial17 session, `read_class` walks FEnumProperty.Enum exactly as it did for the struct fields):
| Call | param | inferred enum | inferred width |
|---|---|---|---|
| Server_ClanBankaIslem (c2s) | Type | EClanBankaPortalOp (op type) | 4 bits |
| Client_SendClanBankaIslem (s2c) | Type | EClanBankaPortalOp | 4 bits |
| Client_ClanBankaIslemResult (s2c) | Type | EClanBankaPortalOp | 4 bits |
| Client_ClanBankaIslemResult (s2c) | Result | EClanBankaPortalResult | 5 bits |

### Server_/Client_StatusChangePlayerEquipmentEnabled — NO non-bool field
Per the live read: `Server_StatusChangePlayerEquipmentEnabled` has only `bVal: BoolProperty` (1 bit). No enum/byte field exists on it, so there is nothing further to size. (The /playerinfo error reason above is the related enum, carried by the equipment-info answer, not by this setter.)

## C3 native-reader items (1–4) — still blocked on Ghidra analysis
These need the client's native TCP record table / opcode readers / login writer in Ghidra. They hit the same wall as B2/B5-damage/B6: Ghidra auto-analysis is still churning (function_count fluctuating ~418k–420k, `analyzing:true`), the game's protocol strings are not yet indexed, and the pre-17 anchors are shifted. Byte-pattern + xref work, but locating these cold (no live-resolvable UFunction entry — they are non-reflected native readers) needs the analysis to settle or a fresh anchor. Status:
1. 45 TCP record frame kinds (plain/compressed) — need the client's record-type table/readers. Blocked.
2. Stun record frame kind (TCP_FRAME_TYPE_MAGIC_TYPE3_STUN_ACTOR, s2c 0x25/0x02) — MagicType3DamageEvent is a BP event fired by ProcessEvent from the native s2c dispatch; the opcode lives in that dispatch switch. Blocked (dispatch not anchored).
3. is_clan_premium byte (own spawn / s2c 0x03 / 0x06) + trailing bytes of s2c 0x01 and 0x35/0x01 — native spawn/opcode readers. Blocked. (Note: Client_SendClanBankaList carries `bClanPremium: BoolProperty` + `bCanWithdraw` — the spawn's is_clan_premium likely mirrors clan-premium status, to confirm against the reader.)
4. Writer of the 4 extra c2s 0x01 login bytes (B2) — login-request builder; pre-17 anchor FMMOClinetSocket::HandleLogin shifted. Blocked.

**Unblock:** Ghidra analysis reaching `analyzing:false`, then these are locatable by string/xref; OR specific build-17 anchors if the peer's recordings pin an opcode handler address. The enum portion above needed neither and is done.
