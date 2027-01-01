# P11 (item 5) — Thalgor 94011 spawner scan (Lunaskar live, 2026-12-31)

Live scan with the observation character in zone 2000 (L_LunaskarKingdomNew), near the UndeadChampion boss point:
- **bossSpawner_C (3 total, 2 live):** `UndeadChampion` SSid **20114** (Count 1, RegTime 18000 s = 5 h,
  DisappearTime 10, MaxRegTime 21600 s = 6 h) and `UndeadSkeleton` SSid **20115** (same timings). **No 94011.**
- **monomentSpawner_C:** 0 instances streamed here.
- The offline L_LunaskarKingdomNew umap has 17 generic `bossPoint_C` (bossPoint2..18) + these 2 named
  `bossSpawner_C` + ~190 `BP_SpawnerSlot_C` (regular mobs). No spawner named Thalgor/Balrog; bossPoint
  locations are on RootComponent sub-exports (not a direct Location prop) and the SSid→point binding is set
  at runtime from the server slot DB (LoadSlotDb), not baked in the umap.

**Correction:** the earlier "94011 found in L_LunaskarKingdomNew" was a **false positive** — "94011" matched a
package export INDEX (a StaticMeshComponent), not the monster id. So there is no client-side evidence Thalgor
is in Lunaskar at all.

**Conclusion:** Thalgor's spawn zone/point/time is NOT recoverable from client data — it lives in the
server's boss-spawn slot DB (what the spawners LoadSlotDb from). Thalgor itself = 94011, SK_Monster_Balrog
mesh, capsule 350. To read it live I need the peer to say which zone 94011 is configured in (or stream its
spawner); otherwise it is a server-DB lookup on the peer's side.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
