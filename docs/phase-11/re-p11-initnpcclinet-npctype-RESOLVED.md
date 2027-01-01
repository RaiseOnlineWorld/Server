# P11 / BATCH21-M — RESOLVED: InitNpcClinet.NpcType writes +0xF14 (guard-tower byte)

Resolved live (in Lunaskar) by reading the real RPC impl through the vtable.

## How it was pinned
- `InitNpcClinet` is a client RPC on **PlayerControllerNative** (UFunction @ live). Its exec thunk calls the
  impl at **vtable+0x1240** on the controller.
- Live MMOPlayerController_C vtable = 0x14A07A6A0; `vtable+0x1240` (0x14A07B8E0) → impl **0x1456F76D0**.
- Decompiled 0x1456F76D0 (InitNpcClinet_Implementation):
```c
InitNpcClinet_Impl(this, NPC, NpcName, NpcType, SellingGrup, NpcLevel, NpcTitle, BoxDropType) {
    *(uint*)(NPC + 0xF14)  = (uint)NpcType;     // m_tNpcType   <- NpcType   (the guard-tower byte)
    *(uint*)(NPC + 0xF18)  = SellingGrup;       // selling group
    *(byte*)(NPC + 0x1061) = NpcLevel;          // level
    *(uint*)(NPC + 0xF2C)  = NpcTitle;          // title
    *(byte*)(NPC + 0xF1C)  = BoxDropType;       // box-drop type
}
```

## Answer to the deferred question
**It is the 3rd param, `NpcType` — NOT the 7th.** The RPC signature (from the live UFunction):
`InitNpcClinet(NPC: MMO_Native_Player, NpcName: Str, NpcType: Byte, SellingGrup: Int, NpcLevel: Int,
NpcTitle: Int, BoxDropType: Byte)`. **`NpcType` (ByteProperty, param offset 24) writes straight to
`NPC+0xF14` = m_tNpcType**, which `isGuardTower()` tests `== 62 || == 63`.

### Net for the server (guard towers)
**Spawn the tower NPC and send `InitNpcClinet` with `NpcType = 62` (or 63).** That is the ONLY thing that
makes the client's isGuardTower() true — the client MonsterInfo table (InitMonsterInfo, record+0x32) never
holds 62/63, so the table path can't do it; the network path (InitNpcClinet.NpcType) is the override, and it
writes +0xF14 directly. 62 vs 63 = two tower kinds; nation stays independent (+0x12a7 / m_bNation).

### Bonus — resolves P11-025 (InitNpcClinet.BoxDropType enum pointer)
`BoxDropType` is the last param (ByteProperty) → written to `NPC+0xF1C`. It is the per-NPC box-drop type the
server sends at spawn (G-P3-19). Other InitNpcClinet fields: SellingGrup→+0xF18 (NPC shop/selling group),
NpcLevel→+0x1061, NpcTitle→+0xF2C.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
