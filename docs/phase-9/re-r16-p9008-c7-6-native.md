# RE: R16 skill-cooldown RPC · P9-008 opposite-skill table · RE-C7-6 canUse1v1Request

Live client build 3794 (== 2026-12-23 Ghidra image, base 0x140000000). UFunction
native code addrs resolved via ue5cedumper read_function_code, decompiled in Ghidra.
Image-relative addresses only.

---

## R16 (matrix #40) — Client_UpdateSkillCooldownReduceOrAdd

`//Script/RiseOnline/MMO_Native_Player.Client_UpdateSkillCooldownReduceOrAdd`
Client RPC (server->client). Exec thunk at FUN_145569c80.

Params (UFunction child props, props_size 8):

| name | type | offset | width |
|---|---|---|---|
| SkillGroupID | IntProperty (int32, signed) | 0 | 4 |
| Amount | IntProperty (int32, signed) | 4 | 4 |

Thunk reads both int32 params, then calls the _Implementation via the pawn
vtable slot **+0xca8**. On the live ModularPlayerCharacter_C pawn that slot
resolves to FUN_1412b8b10 — a **return-only stub** (identical-code-folded with
~15 asio/io_context symbols, i.e. an empty native body). No Blueprint override
exists (the UFunction is present only on MMO_Native_Player, not on any \*_C class).

**Resolution:** on build 3794 this Client RPC is a **client-side no-op**.
SkillGroupID names a skill *group* id (not an individual skill num); Amount is a
signed delta (negative = reduce cooldown, positive = add). Because the native
_Implementation is empty and nothing else consumes the params client-side, the
unit of Amount is **not determinable from the client** — the cooldown change is
server-authoritative and the skill bar derives remaining cooldown from the skill/
helper component state, not from this RPC. (Same stub pattern as P9-465.)

---

## P9-008 — GetOppositeQuestedSkillBySkillNum (skill <-> opposite-skill table)

`//Script/RiseOnline/MMO_Native_Player.GetOppositeQuestedSkillBySkillNum`
Exec thunk FUN_145582b30 reads one int32 (SkillNum), calls body FUN_1457d9450,
returns int32.

Body is a compiled **bidirectional** switch (if SkillNum is in range A it returns
the range-B mate and vice-versa; returns 0 when the skill has no opposite). It is
a pure static table — no state, no table pointer — so this is the complete map.

- Range A: 0x1cc2038..0x1cc3f38 (30154808..30162744)
- Range B: 0x1cea629..0x1cebffe (30320169..30326782)
- 72 forward pairs (A->B); reverse (B->A) is the symmetric half of the same switch.
- b-a delta is **not** constant (157472..165792) => genuine lookup, not an offset.

The "quested skill" pairing swaps a skill with its mirror variant. Full forward table:

| skill (A) | opposite (B) |
|---|---|
| 0x1cc2038 (30154808) | 0x1cea758 (30320472) |
| 0x1cc2039 (30154809) | 0x1cea759 (30320473) |
| 0x1cc203a (30154810) | 0x1cea75a (30320474) |
| 0x1cc2067 (30154855) | 0x1cea787 (30320519) |
| 0x1cc2068 (30154856) | 0x1cea788 (30320520) |
| 0x1cc2069 (30154857) | 0x1cea789 (30320521) |
| 0x1cc206a (30154858) | 0x1cea78a (30320522) |
| 0x1cc206c (30154860) | 0x1cea78c (30320524) |
| 0x1cc2070 (30154864) | 0x1cea790 (30320528) |
| 0x1cc2089 (30154889) | 0x1cea629 (30320169) |
| 0x1cc208a (30154890) | 0x1cea62a (30320170) |
| 0x1cc208b (30154891) | 0x1cea62b (30320171) |
| 0x1cc208c (30154892) | 0x1cea62c (30320172) |
| 0x1cc208d (30154893) | 0x1cea62d (30320173) |
| 0x1cc2090 (30154896) | 0x1cea630 (30320176) |
| 0x1cc2094 (30154900) | 0x1cea634 (30320180) |
| 0x1cc271a (30156570) | 0x1ceaeba (30322362) |
| 0x1cc271b (30156571) | 0x1ceaebb (30322363) |
| 0x1cc2762 (30156642) | 0x1ceae82 (30322306) |
| 0x1cc2763 (30156643) | 0x1ceae83 (30322307) |
| 0x1cc2765 (30156645) | 0x1ceae85 (30322309) |
| 0x1cc2852 (30156882) | 0x1ceaff2 (30322674) |
| 0x1cc2853 (30156883) | 0x1ceaff3 (30322675) |
| 0x1cc285a (30156890) | 0x1ceaffa (30322682) |
| 0x1cc285b (30156891) | 0x1ceaffb (30322683) |
| 0x1cc285d (30156893) | 0x1ceaffd (30322685) |
| 0x1cc2868 (30156904) | 0x1ceaf88 (30322568) |
| 0x1cc2869 (30156905) | 0x1ceaf89 (30322569) |
| 0x1cc286a (30156906) | 0x1ceaf8a (30322570) |
| 0x1cc2870 (30156912) | 0x1ceaf90 (30322576) |
| 0x1cc28c0 (30156992) | 0x1ceae60 (30322272) |
| 0x1cc28f6 (30157046) | 0x1ceae16 (30322198) |
| 0x1cc28f7 (30157047) | 0x1ceae17 (30322199) |
| 0x1cc28fc (30157052) | 0x1ceae1c (30322204) |
| 0x1cc28fd (30157053) | 0x1ceae1d (30322205) |
| 0x1cc28fe (30157054) | 0x1ceae1e (30322206) |
| 0x1cc3065 (30158949) | 0x1ceb785 (30324613) |
| 0x1cc306b (30158955) | 0x1ceb78b (30324619) |
| 0x1cc308a (30158986) | 0x1ceb62a (30324266) |
| 0x1cc308b (30158987) | 0x1ceb62b (30324267) |
| 0x1cc3092 (30158994) | 0x1ceb632 (30324274) |
| 0x1cc3093 (30158995) | 0x1ceb633 (30324275) |
| 0x1cc3095 (30158997) | 0x1ceb635 (30324277) |
| 0x1cc315f (30159199) | 0x1ceb8ff (30324991) |
| 0x1cc31c5 (30159301) | 0x1ceb765 (30324581) |
| 0x1cc31cc (30159308) | 0x1ceb76c (30324588) |
| 0x1cc31d7 (30159319) | 0x1ceb777 (30324599) |
| 0x1cc31e0 (30159328) | 0x1ceb700 (30324480) |
| 0x1cc31fe (30159358) | 0x1ceb71e (30324510) |
| 0x1cc34de (30160094) | 0x1ceba7e (30325374) |
| 0x1cc3736 (30160694) | 0x1cebe56 (30326358) |
| 0x1cc381e (30160926) | 0x1cebfbe (30326718) |
| 0x1cc3855 (30160981) | 0x1cebff5 (30326773) |
| 0x1cc3856 (30160982) | 0x1cebff6 (30326774) |
| 0x1cc385c (30160988) | 0x1cebffc (30326780) |
| 0x1cc385e (30160990) | 0x1cebffe (30326782) |
| 0x1cc38a1 (30161057) | 0x1cebfc1 (30326721) |
| 0x1cc38c0 (30161088) | 0x1cebe60 (30326368) |
| 0x1cc38c2 (30161090) | 0x1cebe62 (30326370) |
| 0x1cc38c3 (30161091) | 0x1cebe63 (30326371) |
| 0x1cc38c5 (30161093) | 0x1cebe65 (30326373) |
| 0x1cc38fa (30161146) | 0x1cebe1a (30326298) |
| 0x1cc38fb (30161147) | 0x1cebe1b (30326299) |
| 0x1cc398f (30161295) | 0x1cebf2f (30326575) |
| 0x1cc39c6 (30161350) | 0x1cebf66 (30326630) |
| 0x1cc39cf (30161359) | 0x1cebf6f (30326639) |
| 0x1cc3f2d (30162733) | 0x1cea64d (30320205) |
| 0x1cc3f2e (30162734) | 0x1cea64e (30320206) |
| 0x1cc3f30 (30162736) | 0x1cea650 (30320208) |
| 0x1cc3f31 (30162737) | 0x1cea651 (30320209) |
| 0x1cc3f34 (30162740) | 0x1cea654 (30320212) |
| 0x1cc3f38 (30162744) | 0x1cea658 (30320216) |

---

## RE-C7-6 — canUse1v1Request (duel-request gate)

`//Script/RiseOnline/MMO_Native_Player.canUse1v1Request`
Exec thunk FUN_1455c8ef0 (no input params) calls body FUN_14586b8b0, returns bool.

Body:

```c
bool canUse1v1Request(MMO_Native_Player* self) {
    if (self[+0xf9d] == 0 && self[+0xf9e] == 0)
        return self[+0xfb4] == 5;   // player state/mode enum must equal 5
    return false;
}
```

A 1v1 (duel) request may be sent only when **both** native byte flags at +0xf9d and
+0xf9e are clear **and** the state byte at +0xfb4 == 5. The two flags are native
(not UPROPERTY-named at these offsets); by position/behaviour they gate "a request is
already pending / already in a duel". +0xfb4 == 5 is the normal idle/in-town player
state required to initiate. All three are client-side pre-send guards on MMO_Native_Player;
the authoritative check is still server-side.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
