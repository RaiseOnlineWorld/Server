# P11 / BATCH21-M hop 2 — +0xF14 writer, TCP family field, 62/63 meaning

## No TCP npc-entry family field exists
login.toml's `npc_family180_hostile` is a **config flag (bool8)** in a server-setting record — "whether a
player treats family-180 NPCs as hostile" — NOT a field of an npc spawn record. There is **no family byte in
a TCP npc-entry record** to put 62/63 into. So the family/type reaches the client only via (i) the client
NpcTable (+0x33, by SSid) or (ii) the npc-init RPC `InitNpcClinet`.

## +0xF14 is read as a DWORD family discriminant; two readers confirm what isGuardTower drives
- `+0xF14` is read as an int and branched on family values 0xB/0xC/0xD (11/12/13), 0x3E/0x3F (62/63),
  0xB4 (180), 0xFC (252) by:
  - **FUN_145845170 (hostility / can-attack)** — decides whether two actors may fight; checks the target's
    `+0xF14 == 62/63` among the family cases. → isGuardTower gates **hostility/attackability**.
  - **FUN_1456c8830 (skill-target range query)** — branches on `+0xF14` family to pick valid targets in
    range. → isGuardTower gates **targeting**.
  So isGuardTower() (family 62/63) drives the client's **hostility + target selection** (what a tower will
  hit / what may hit it); it is a combat/targeting predicate, not a spawn or minimap gate.

## 62 vs 63 is NOT the nation — nation is a separate field (+0x12a7)
In FUN_145845170 the **nation** is a distinct byte at **+0x12a7** (compared `== 1 / == 2`, i.e. the KO-lineage
nation Karus=1 / ElMorad=2), evaluated independently of `+0xF14`. So **62/63 does not encode the nation** —
nation rides +0x12a7 (m_bNation) separately. Therefore **62 vs 63 = two tower KINDS** (e.g. town-side vs
field-side, or defense vs attack), with the tower's nation set orthogonally in +0x12a7. (Which of 62/63 maps
to which kind isn't decided by any client data found; it needs the official NpcTable rows or a recording of
both kinds — the client only treats "62 or 63" uniformly as guard-tower.)

## Which InitNpcClinet byte param writes +0xF14 (3rd vs 7th) — not pinned statically
`InitNpcClinet` exec thunk (Func 0x145641600) unpacks (object, array, byte, int, int, int, byte) and calls
the impl at **vtable+0x1240** on the target. The impl is a virtual; resolving the concrete function (to see
which byte param stores into +0xF14) needs the target class's C++ vtable, which I can't resolve statically
with confidence, and the live client (which would resolve it directly) is closed. The ~16 `0xF14` code sites
in the binary are dominated by readers (hostility/targeting), not the writer. **Deferred to the next live
session** (resolve vtable+0x1240 on the running client, or trace the impl).

### Net actionable guidance for the server
- 62/63 is **not** obtainable from a client NpcTable familyType (values only 0,9..33,180,252) and there is
  **no TCP npc-entry family field** — so send it via the **InitNpcClinet npc-init RPC's family/type byte**
  (one of its two byte params; exact index pending the vtable+0x1240 trace).
- Set the tower's **nation separately** in +0x12a7 (m_bNation = Karus/ElMorad); do not try to encode nation
  in 62/63.
- 62 and 63 are two tower kinds; pick per the official NpcTable tower rows.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
