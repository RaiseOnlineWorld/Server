# 03 — Game Runtime and Operations: Rust Technology Choices

> Research date: **2026-12-06**. Versions and dates were pulled from the crates.io API (`max_stable_version` and the version's `created_at` field) on the same day. Maintenance assessments are based on crates.io version history, GitHub READMEs and docs.rs. Because the GitHub API was rate-limiting at the time, the "last commit" date could not be verified for some repos; in those cases the latest crates.io release was used as the basis.
>
> **Context summary:** Rust rewrite of the UE5.8 MMORPG server emulator. Single process, modular structure, target 3,000–5,000 CCU. Each map instance is an async task with a fixed tick. Game state is kept in typed arenas (`Arena<PlayerId, Player>`, `Arena<NpcId, Npc>`, a shared `Unit` core). The tick has two phases: a read-only computation produces `Effect` commands, which are then applied. Replication is done with per-actor dirty tracking. Quest/NPC/event scripts will be written in Lua; the reference is ~600 Knight Online NPC scripts. Scripts must be hot-reloadable.
>
> **Platform decision (finalized):** Production **Linux**, development **Windows 11**. The code must build and run on both platforms. Linux-specific choices are acceptable in production, but they must have a fallback in the Windows dev environment.
>
> Reference Rust version: stable **1.100.0** (November 12, 2026). Some of the crates below have a high MSRV: 1.97 for wasmtime 51, 1.95 for parking_lot 0.13, 1.95 for bevy_ecs 0.20. Pinning the toolchain with `rust-toolchain.toml` is recommended.

---

## 1. Lua embedding (quest / NPC dialog / event scripts)

### Candidates

| Candidate | Version | Latest release | Maintenance | Strengths | Weaknesses | OS note |
|---|---|---|---|---|---|---|
| **mlua** (umbrella crate) | 0.12.3 | 2026-11-22 | Very active. The 0.12.x series shipped a release every 1–2 months between Jul–Nov 2026. | Support for Lua 5.1/5.2/5.3/5.4/**5.5**, LuaJIT and **Luau** through a single API. Compiles the C source itself with `vendored`. Has `async` (coroutine ↔ Future), `send`, `serde`, `#[derive(UserData)]`, `set_memory_limit` and `used_memory`. In Luau there are `sandbox()`, `set_interrupt` and `set_interrupt_oneshot`. | Contains a lot of `unsafe`; the README says "we do not provide absolute safety". 0.x releases bring breaking changes: in 0.12.2 conversion from fractional numbers to integers is rejected, in 0.12.3 Luau `integer64` was removed. | Fine with `vendored` on Windows MSVC and Linux. Only module mode requires `lua5x.dll`; this does not affect our embed scenario. |
| mlua + **Luau** backend (`luau0-src` 0.24.1, Luau 0.748) | — | 2026-11-22 | Actively developed by Roblox; mlua updates Luau with every release. | One of the fastest interpreters; Luau's own claim is that it is significantly faster than Lua 5.x. **Built-in sandbox**: globals and stdlib are read-only, `io`/`package`/`dofile`/`load`/`string.dump` removed. **Interrupt** fires on function calls and loop iterations, suitable for breaking infinite loops. Optional type checking (`luau-analyze`) and optional native codegen (`luau-jit`) available. | A dialect based on Lua 5.1. No `goto`; it has `continue` instead. No 5.3+ integer semantics (numbers are doubles). No default memory limit; the host has to set it (mlua `set_memory_limit` covers this). `__gc` not supported. | Fine on x64 Windows and Linux. |
| mlua + **Lua 5.4 / 5.5** (`lua-src` 551.1.1) | — | 2026-11-22 | Official PUC-Rio Lua. | Reference semantics; KO scripts (5.1/5.2 era) run almost as-is. An instruction-count limit can be applied with `set_hook`. 5.4+ has a generational GC. | No ready-made sandbox; a restricted `_ENV` table has to be set up by hand. The slowest of these three backends. | Fine. |
| mlua + **LuaJIT** (`luajit-src` 210.7.5) | — | 2026-11-15 | LuaJIT itself is published as a rolling release (v2.1). | Highest raw speed with the JIT. About 4–5x faster than Lua 5.4 in one community measurement. | **Count hooks are not called in JIT-compiled traces** (Mike Pall's explanation). A reliable time limit requires turning the JIT off (`jit.off()`), which eliminates the JIT's advantage. No ready-made sandbox. FFI must be disabled. | Fine. |
| **piccolo** | 0.3.3 | 2024-06-16 | Experimental. The README says "expect frequent API breakage", "still WIP". | Pure Rust. Thanks to the stackless VM design, preemption and fuel come naturally. | Large parts of the stdlib are missing (`string`, `table` partial). No `__gc` or weak tables, no debug library. The VM is not optimized; the README itself says it is slower than PUC-Rio. | — |
| **rhai** | 1.27.0 | 2026-10-21 | Active. | Pure Rust; very easy integration with Rust. Strong sandbox with `max_operations`, `on_progress` and memory/depth limits. | Not Lua, so the 600 KO scripts would be rewritten. Being an AST interpreter, it is significantly slower than Lua VMs. | Fine. |
| **rune** | 0.14.2 | 2026-05-22 | Slow pace (1–2 releases a year). | Native async, Rust-like syntax. | Not Lua. Small ecosystem, 0.x API. | Fine. |
| **wasmtime** (+ WASM script) | 51.0.1 | 2026-12-04 | Bytecode Alliance; monthly major releases. | Strongest isolation. Offers fuel and epoch interruption, deterministic limits. | Poor experience for the script author (compile step, language choice). Hot reload and dialog flow (yield/resume) are cumbersome. Brings MSRV 1.97 and a large dependency tree. | Fine. |

### Recommendation

**mlua 0.12 + Luau backend.** Recommended feature set: `luau`, `vendored`, `async`, `macros`, `serde`. `luau-jit` can be enabled later if needed. `send` should be added only if needed (see below).

Rationale:
1. **Guarantee of not blocking the tick.** The Luau interrupt fires on every function call and loop back-edge. The host sets a deadline at the start of each script call (e.g. 0.5–2 ms). If the time is exceeded, the interrupt returns `Err` and terminates the script, or makes it yield. LuaJIT cannot provide this reliably, because hooks are not called in JIT code. In Lua 5.4 this can be done with `set_hook(count)`, but it is a coarser mechanism.
2. **The sandbox comes ready-made.** `Lua::sandbox(true)` makes the stdlib and globals read-only and gives each script a separate global table. Scripts cannot corrupt each other's globals. Getting the same result in Lua 5.4 requires setting up `_ENV` whitelisting by hand.
3. **Performance.** Luau is currently the fastest "safe" interpreter. Quest and dialog scripts are not CPU-intensive anyway; the real cost arises at the Rust↔Lua boundary.
4. **Hot reload.** The source is recompiled and reloaded each time (Luau `loadstring` does not accept bytecode). This is both safe and simple. Compiling all 600 scripts typically takes under a second, but this should be verified with our own measurement.
5. **Dialect compatibility.** KO scripts are largely 5.1-style code using `if/else`, function calls and tables. Compatibility with Luau is high. Scripts that use `goto` or integer division semantics should be identified with a one-time scan.

Design notes (architecture, not code):
- **VM granularity:** One `Lua` state per map instance (async task). This removes the need for the `send` feature and locks; the Lua state belongs to the task and can be `!Send`. In this case the instance task should be run with `spawn_local` or a `LocalSet`, or instances should be pinned to their own threads. If `spawn` is to be used with tokio work-stealing, the `send` feature is mandatory (`Lua: Send + Sync`, with a reentrant mutex inside).
- **Dialog flows:** NPC dialogs flow as "wait until the player makes a choice". For this, each conversation should be opened as a Lua coroutine (`create_thread`). When the script calls `SelectMsg(...)` it yields; when the player's response packet arrives, the coroutine is resumed. This is more readable than KO's event-id/state-machine model. If KO compatibility is the priority, the event-id model can also be kept.
- **Fit with the two-phase tick:** Scripts must not mutate world state directly. The script API (`GiveItem`, `ChangeZone`, `ShowEffect`…) should produce `Effect` commands; these should be processed in the apply phase. Read APIs should work off the tick snapshot.
- **Hot reload:** Script files should be watched with `notify`, or reload should be triggered by a GM command. The new chunk should be compiled and the module table swapped atomically. Open coroutines (half-finished dialogs) complete with the old function references; this is acceptable.
- **Static checking:** `luau-analyze` and a lint step should be run in CI. If `.d.luau` type definitions are generated for the script API, authors get IDE support (luau-lsp).

### Risks
- mlua 0.x brings breaking changes; the version should be pinned as `=0.12.x` and upgrades should be planned.
- Luau dialect differences: no `goto`, no integers. A scan is needed if the existing KO scripts are to be ported one-to-one.
- The interrupt cannot break a single long-running Rust callback. Script API functions on the Rust side should be kept O(1) or of bounded cost.
- The memory limit is applied per VM. One VM per instance means one limit per instance.

### Sources
- https://github.com/mlua-rs/mlua (README, feature list, Luau sandbox)
- https://github.com/mlua-rs/mlua/blob/main/CHANGELOG.md
- https://docs.rs/mlua/latest/mlua/struct.Lua.html (`set_interrupt`, `set_hook`, `sandbox`, `set_memory_limit`)
- https://luau.org/sandbox and https://luau.org/performance
- https://github.com/kyren/piccolo
- LuaJIT hook limitation: https://lua-users.org/lists/lua-l/2009-12/msg00996.html, https://wiki.facepunch.com/gmod/debug.sethook
- Lua 5.4 vs LuaJIT comparison (unofficial): https://www.cnblogs.com/yjbjingcha/p/18994340
- https://crates.io/crates/rhai, https://crates.io/crates/rune, https://crates.io/crates/wasmtime

---

## 2. Entity storage (typed arenas)

### Candidates

| Candidate | Version | Latest release | Maintenance | Strengths | Weaknesses |
|---|---|---|---|---|---|
| **slotmap** | 1.1.1 | 2025-12-06 | Mature. Two years passed from 1.0.7 to 1.1; stable and widespread (~49M downloads/90 days). | **Typed keys** (`PlayerId`, `NpcId`) with `new_key_type!` and ABA safety thanks to generations. `SlotMap`, `HopSlotMap` (fast iteration), `DenseSlotMap` (packed data) and `SecondaryMap`/`SparseSecondaryMap` (side tables: AOI sets, dirty flags). **`get_disjoint_mut([k1, k2, …])`** and `get_disjoint_unchecked_mut` available. | Key is 8 bytes (u32 index + u32 version). Slow release pace, but that is a sign of maturity. |
| thunderdome | 0.6.1 | 2023-06-25 | Stagnant (no release for 3+ years). | Compact `Index` (u32+u32), `get2_mut`. | No typed index (a newtype is needed). `get2_mut` panics if given the same index. No N-way disjoint access. |
| generational-arena | 0.2.9 | 2023-05-22 | Effectively unmaintained. | Simple API. | No typed keys, no development. |
| typed-generational-arena | 0.2.9 | 2025-05-26 | Low activity (GitLab, ~12K downloads/90 days). | Typed index. | Small user base. |
| hecs (as storage only) | 0.11.2 | 2026-10-04 | Active. | Archetype-based ECS; `query_one_mut`, multiple queries. | Conflicts with our typed struct + arena model: `Player` and `Npc` get scattered into components, and the "entity serializes its own packet" idea in the two-phase tick becomes harder. |
| bevy_ecs | 0.20.1 | 2026-10-28 | Very active. | Scheduler, change detection. | Heavy; MSRV 1.95. Does not match the chosen architecture. |
| std (`Vec` + our own generation) | — | — | — | Zero dependencies. `<[T]>::get_disjoint_mut` and `HashMap::get_disjoint_mut` are stable since Rust 1.86. | Generation, free-list and typed key have to be rewritten. |

### Recommendation
**slotmap 1.1.** The defaults should be `SlotMap<PlayerId, Player>` and `SlotMap<NpcId, Npc>`. For collections that are iterated very often and rarely removed from (NPCs), `HopSlotMap` or `DenseSlotMap` should be compared with a benchmark. Side data (AOI visibility sets, replication dirty bits, script coroutine handles) should be kept in a `SecondaryMap` so it does not bloat the main struct.

- **Disjoint access:** For two-entity effects in the apply phase, such as "A hit B", `get_disjoint_mut([a, b])` should be used. Since Player and Npc are in separate arenas, `players.get_mut(p)` and `npcs.get_mut(n)` can be borrowed at the same time. The disjoint API is needed only for pairs within the same arena.
- Since the compute phase of the two-phase tick works with `&World`, there are no borrow checker issues. The apply phase applies `Effect`s one by one in order; this also minimizes the need for disjoint access.
- Keys **must not be sent** to the client over the network, nor taken from the client and used directly. A separate "net id" (u32) should be kept in the wire protocol and mapped with a `HashMap<NetId, PlayerId>` or a `SecondaryMap`. This way the client cannot access another entity by guessing a generation.

### Risks
- slotmap's release pace is slow. Not a risk today; if needed, forking is easy since the API surface is small.
- `DenseSlotMap` access adds an indirection. Which variant to choose should be decided by measurement.

### Sources
- https://docs.rs/slotmap/latest/slotmap/struct.SlotMap.html (`get_disjoint_mut`)
- https://docs.rs/thunderdome/latest/thunderdome/struct.Arena.html
- https://crates.io/crates/generational-arena, https://crates.io/crates/typed-generational-arena, https://crates.io/crates/hecs
- https://doc.rust-lang.org/std/primitive.slice.html#method.get_disjoint_mut

---

## 3. Spatial indexing / Interest Management (AOI)

### Candidates

| Candidate | Version | Latest release | Maintenance | Strengths | Weaknesses |
|---|---|---|---|---|---|
| **Our own uniform grid** | — | — | Us | Cell size ≈ view radius. Insert, remove and move are O(1). The 3×3 (or 5×5) neighbor query is cache-friendly. Rebuilding the whole zone is cheap. Hysteresis and a priority budget can be added easily. | At very dense spots (city, PvP) the per-cell list can grow long; an extra distance filter is needed. |
| rstar | 0.14.0 | 2026-11-01 | Active (georust). In 0.14, `remove` now works in place without allocating. | `locate_within_distance`, k-NN, `bulk_load(_parallel)`. Very good for static data. | Removing+inserting hundreds of moving objects every tick is expensive compared to a grid. MSRV 1.90. |
| kiddo | 6.3.2 | 2026-11-25 | Active. | Fast KD-tree, k-NN. | Designed for static point clouds; dynamic updates are costly. |
| flat_spatial | 0.6.1 | 2024-07-18 | Stagnant. | Offers a ready-made grid and AABB grid. | No release for 2 years. Our own grid is ~200 lines anyway. |
| broccoli | 6.3.1 | 2025-11-25 | Low usage. | Broad-phase collision. | Offers nothing AOI-specific. |
| bvh | 0.13.0 | 2026-10-12 | Active. | Ray and AABB queries. | Heavier than needed for AOI. |

### Recommendation: **our own uniform grid**, **rstar** for static content

The literature (Boulanger et al. 2006) shows that cheap tile/grid-based AOI approximates ideal visibility at low cost. This is also the common practice in MMO servers.

- **Structure:** A `Vec<Cell>` per zone. Each cell holds a `SmallVec<[EntityRef; N]>`. The entity stores its cell coordinate in its own struct. When it moves and changes cell, only the lists of two cells are updated.
- **Cell size:** If the view distance is R, cell size R with a 3×3 query should be chosen; alternatively R/2 with a 5×5 query (fewer false positives). The two should be compared with a benchmark.
- **Hysteresis:** Enter radius `R_enter`, leave radius `R_leave = R_enter + δ`. This prevents a spawn/despawn packet storm for an entity going back and forth at the boundary.
- **Visibility diff:** For each player, the previous and new visible sets should be kept as sorted `Vec<NetId>`; `enter`, `leave` and `stay` lists should be derived with a merge-diff. These should be tied to replication's dirty tracking: only dirty fields are sent for `stay`, a full snapshot for `enter`.
- **Crowd management:** A per-player cap on visible entities (e.g. 100–150) and distance-based priority should be applied. The update frequency of distant entities should be lowered (e.g. once every 2–4 ticks).
- **Place within the tick:** The grid update should be done at the end of the apply phase, and the AOI computation in the next compute phase (read-only). Since the computation is independent per player, it can be parallelized with `rayon` if needed.
- **Where rstar fits:** `bulk_load` should be used for rarely changing data such as spawn regions, trigger volumes and static objects.

### Risks
- Vertical layers (bridges, dungeon floors) can get mixed up in a 2D grid. A "layer" dimension should be added to the cell key, or Z distance should be filtered.
- Cell size and the crowd threshold should be tuned with load testing (see §9).

### Sources
- https://www.sable.mcgill.ca/~clump/papers/boulanger-06-comparing.pdf
- https://www.dcs.gla.ac.uk/~trinder/papers/Survey_camera_ready.pdf
- https://github.com/georust/rstar/blob/master/rstar/CHANGELOG.md
- https://crates.io/crates/kiddo, https://crates.io/crates/flat_spatial

---

## 4. Navmesh and pathfinding (later phase)

### Candidates

| Candidate | Version | Latest release | Maintenance | What it does | Weaknesses |
|---|---|---|---|---|---|
| **rerecast** | **1.0.0** | 2026-11-15 | Active (janhohenheim). | Pure-Rust port of Recast: navmesh generation from geometry. Its core is separate from Bevy. | **No Detour**: landmass or vleue_navigator is used for queries and paths. Low-level API. |
| **waymark** (+ `landmark`, `waymark-crowd`, `waymark-tilecache`) | 0.2.0 | 2026-11-18 | A one-person "weekend" project (wowemulation-dev/recast-rs). | Pure-Rust port of Recast **and Detour**: `NavMeshQuery`, A*, multi-tile, crowd, tilecache. Its output is verified against C++ with the same parameters. | 0.x, few users (13 stars). C++ Detour `.bin` compatibility is not stated in the README. MSRV 1.98. |
| recastnavigation-sys | 1.0.3 | 2024-01-11 | Stagnant. | FFI for the original C++ Recast/Detour. Reads Detour's binary format exactly. | No updates for 2+ years. Requires a C++ build toolchain. No safe wrapper; `unsafe` is needed. |
| landmass | 0.9.3 | 2026-10-11 | Active. | Agent navigation: path, steering, avoidance. Engine-agnostic core; has a `landmass_rerecast` integration. | Its own navmesh format; does not read the Detour tile format. |
| polyanya | 0.18.0 | 2026-10-27 | Active (vleue). | Any-angle optimal paths on a navmesh. Supports multiple layers (bridge, floor). | Does not generate navmeshes; expects edge and polygon input. |
| oxidized_navigation | 0.12.0 | 2024-12-25 | Stagnant. | Runtime tile generation for Bevy. | Tied to Bevy, no release for a year. |
| pathfinding | 4.17.0 | 2026-11-30 | Active. | General A*, Dijkstra and flow algorithms. | No navmesh; suitable for a grid or waypoint graph. |

### Loading UE5 Recast data
- Epic does not officially support using the navmesh in a non-Unreal server. The staff answer on the forum is along the lines of "dig into the engine source and extract the Recast data yourself".
- UE5's `dtNavMesh` is a Detour modified by Epic. Tile data may contain fields that differ from standard Detour (e.g. 64-bit poly refs, extra link/area fields). Therefore it should not be assumed that **UE's raw tile byte array** can be read with vanilla Detour or waymark.
- Practical paths (in order of preference):
  1. **Geometry export + re-bake on the server.** Collision/nav geometry is exported as OBJ from the UE editor (community plugins exist for this: ue4-export-nav-data, "Out Recast Actor" on Fab (UE 5.3–5.7)). The server or an offline tool generates the navmesh with rerecast or waymark/landmark using **the same values as the Recast parameters in UE** (cell size/height, agent radius/height/climb, max slope). The result is stored in our own format. This is the most controlled path.
  2. **Serializing `dtNavMesh` with an editor plugin.** Detour's own save format is used and read on the server with waymark or recastnavigation-sys. Because of format differences, verification (comparing paths at the same points) is mandatory.
- **From an anti-cheat standpoint** full paths are not needed. In the first stage the queries "is the point on the navmesh?" (`findNearestPoly` + height tolerance) and "is the raycast between two points unobstructed?" (Detour `raycast`) are enough. A* for NPC AI paths is added later.

### Recommendation
Keep it a stub for now. For Phase 2, the pure-Rust path of **waymark (Detour queries) + landmark/rerecast (offline bake)** should be prototyped. There are two fallbacks: (a) FFI to C++ Detour via recastnavigation-sys, or (b) a waypoint graph with `pathfinding` for NPCs and a coarse heightmap for anti-cheat. As a first step, an OBJ should be exported from a UE5 map and path and raycast consistency between the same points should be measured with waymark.

### Risks
- waymark's bus factor is 1. If it is used, be ready to fork it.
- Small differences between the UE and server navmeshes can flag legitimate players as "cheating". Tolerances should be kept wide and violations should initially only be logged (shadow mode).

### Sources
- https://github.com/janhohenheim/rerecast, https://crates.io/crates/rerecast
- https://github.com/wowemulation-dev/recast-rs, https://docs.rs/crate/waymark/latest
- https://github.com/andriyDev/landmass, https://github.com/vleue/polyanya
- https://crates.io/crates/recastnavigation-sys
- https://forums.unrealengine.com/t/how-can-i-use-navmesh-data-in-server-side/318281
- https://www.github.com/hxhb/ue4-export-nav-data, https://www.fab.com/listings/1c96cfca-9e48-44e4-a521-d9266299d103, https://github.com/darkwere/ServerRecast

---

## 5. Global allocator

### Candidates

| Candidate | Version | Latest release | Maintenance | Strengths | Weaknesses | OS support |
|---|---|---|---|---|---|---|
| **tikv-jemallocator** (+ `tikv-jemalloc-ctl`, `jemalloc_pprof`) | 0.8.0 | **2026-12-06** | Active. Upstream jemalloc had been archived in June 2025; **Meta reopened the repo on March 2, 2026 and took over maintenance.** | Low fragmentation in long-running servers. Has **heap profiling** (`profiling` feature + pprof output with `jemalloc_pprof` 0.9, live leak analysis). Runtime statistics can be fetched with `jemalloc-ctl` and exported to metrics. | Requires C compilation. Upstream's future release pace has only just restarted. | Linux and macOS full. **Windows MSVC not supported** (only `windows-gnu`). The README also uses `cfg(not(target_env = "msvc"))`. |
| **mimalloc** | 0.1.52 | 2026-05-22 | Active (Microsoft C library). The crate uses **mimalloc v3** by default; `v2` is optional. | Fast, small, works on all platforms. `secure` mode (~10% cost). | Heap profiling tools are not as mature as jemalloc's. | Windows, Linux, macOS. |
| snmalloc-rs | 0.7.6 | 2026-10-02 | Active (Microsoft Research). | Strong in cross-thread free (producer/consumer) patterns. | Requires cmake or `build_cc` to build. Less widespread. | Windows, Linux. |
| System | — | — | — | Zero dependencies. | glibc malloc is known for fragmentation and RSS growth in multi-threaded long-running services. | — |

### Recommendation (production = Linux)
- **Production (Linux): `tikv-jemallocator` 0.8** (with the `profiling` + `stats` features, profiling enabled at runtime via env), alongside **`tikv-jemalloc-ctl`** (memory metrics) and **`jemalloc_pprof`** (taking a heap profile from an admin endpoint). In a 5,000 CCU process that stays up for days, fragmentation control and live leak diagnosis are a decisive advantage.
- **Dev (Windows): `mimalloc`.** Should be selected with `#[cfg(target_env = "msvc")]`. It should also be possible to switch to mimalloc on Linux via a cargo feature.
- The decision should be verified with load testing: on Linux the same bot scenario should be run with jemalloc and mimalloc v3, comparing p99 tick time, RSS growth and CPU. If the difference is negligible, the "mimalloc everywhere" simplification is also reasonable.

### Risks
- When dev and prod use different allocators, memory behavior diverges. Performance measurements should be done only on Linux.
- jemalloc's upstream future depends on Meta's commitment. mimalloc should remain in the codebase as a ready Plan B.

### Sources
- https://github.com/tikv/jemallocator, https://crates.io/crates/tikv-jemallocator, https://crates.io/crates/jemalloc_pprof
- https://engineering.fb.com/2026/03/02/data-infrastructure/investing-in-infrastructure-metas-renewed-commitment-to-jemalloc/
- https://phoronix.com/news/meta-renewing-jemalloc
- https://github.com/purpleprotocol/mimalloc_rust
- https://crates.io/crates/snmalloc-rs

---

## 6. Hashing

### Candidates

| Candidate | Version | Latest release | Maintenance | Speed | HashDoS resistance |
|---|---|---|---|---|---|
| std `RandomState` (SipHash-1-3) | — | — | std | Slowest | **Yes** (random 128-bit key). |
| **foldhash** | 0.2.0 | 2025-08-23 | Mature; hashbrown's **default hasher**. | Very fast. `HashMap<u32,u32>` is 40 bytes. | **"Minimal"**: has a random seed, but the README explicitly says it "does not provide resistance against interactive attackers". |
| rustc-hash (FxHash v2) | 2.1.4 | 2026-12-04 | Active (rust-lang). | In the fastest class for integer keys. | **None.** Fixed, deterministic. |
| ahash | 0.8.16 | 2026-12-05 | Active again (several releases in Nov–Dec 2026). | Fast; uses AES-NI. | Claims reasonable resistance with a random key. Larger map size (64 bytes). |
| fxhash | 0.2.1 | 2017-07-29 | **Abandoned.** | — | None. Should not be used; use rustc-hash instead. |
| rapidhash | 4.5.1 | 2026-07-03 | Active. | Very fast, high quality. | Minimal (seeded). |
| nohash-hasher | 0.2.0 | 2020-02-17 | Stagnant. | Zero cost for already well-distributed integer IDs. | None. |

### Recommendation
- **Default: `foldhash`.** Should be used via type aliases: `type FastMap<K, V> = HashMap<K, V, foldhash::fast::RandomState>`. Suitable for server-generated IDs, item/skill table IDs and internal indices.
- **Client-controlled keys** (character and guild names, chat channel names, free-form strings from the client, IDs that can take an unbounded number of distinct values): **std `RandomState` (SipHash)**. These paths are not hot (login, guild operations), so the cost is negligible. This is the only practical attack surface for HashDoS.
- For tables keyed by internal IDs such as `u32` in the hot loop, `rustc-hash` can be measured as an alternative, but most of these tables are already covered by slotmap/`SecondaryMap`.
- Additional rule: every collection filled with client data should have a **size limit** (e.g. "recent messages" per player). This is a much more realistic DoS vector than HashDoS.

### Sources
- https://docs.rs/crate/foldhash/latest (README: "minimally DoS-resistant", "does not provide resistance against interactive attackers")
- https://crates.io/crates/rustc-hash, https://crates.io/crates/ahash, https://crates.io/crates/fxhash, https://crates.io/crates/rapidhash

---

## 7. Observability (logging, metrics, tracing)

### Candidates

| Candidate | Version | Latest release | Maintenance | Note |
|---|---|---|---|---|
| **tracing** | 0.1.44 | 2025-12-18 | Active (tokio-rs). | Ecosystem standard. Disabled callsite cost ~1 ns; compile-time filtering: `release_max_level_*`. |
| **tracing-subscriber** | 0.3.23 | 2026-03-13 | Active. | `EnvFilter`, JSON formatter, `reload` layer (to change the log level at runtime). |
| **tracing-appender** | 0.2.5 | 2026-04-17 | Active. | Time-based rotation (MINUTELY…WEEKLY), `max_log_files`, `latest_symlink`. The non-blocking writer is **lossy** by default: it drops lines when the buffer fills up. **No size-based rotation.** |
| logroller | 0.1.12 | 2026-07-01 | Active. | Size- **and** time-based rotation, compression. Fills tracing-appender's gap. |
| **metrics** | 0.25.1 | 2026-12-01 | Active. | Facade. If handles (`Counter`/`Gauge`/`Histogram`) are registered once and stored, they cost an atomic operation on the hot path. |
| **metrics-exporter-prometheus** | 0.19.0 | 2026-11-30 | Active. | `/metrics` HTTP endpoint or push gateway. |
| prometheus-client | 0.26.0 | 2026-11-11 | Active (official Prometheus). | OpenMetrics. Used directly without a facade. |
| opentelemetry / -otlp | 0.33.1 | 2026-10-09 | Active. Metrics and Logs **Stable**, Traces **Beta**, Prometheus exporter **Beta**. | For distributed tracing (if the architecture becomes multi-service). |
| tracing-opentelemetry | 0.34.0 | 2026-09-23 | Active. | Bridges tracing spans to OTel. |
| fastrace | 0.7.19 | 2026-07-31 | Active. | Very low-cost spans; an alternative to tracing. |
| tokio-console / console-subscriber | 0.1.14 / 0.5.0 | 2025-10-30 | Moderate. | Async task diagnostics (stuck tasks, long polls). Very useful in dev. |

### Recommendation
- **Logging:** `tracing` + `tracing-subscriber`. In production, **JSON** format and `EnvFilter`; the level should be changeable via an admin command through `reload`. For writing to files, `tracing-appender` `RollingFileAppender` (daily + `max_log_files`) and `non_blocking` should be used. On Linux, writing to stdout and leaving it to journald/Vector/Loki is even simpler; then the OS handles rotation. `logroller` if a size limit is needed.
- **Hot path discipline:** No per-entity `info!` inside the tick. One summary span per tick is enough. In release builds, `trace!` macros should be compiled out with the `tracing/release_max_level_debug` (or `info`) feature.
- **Metrics:** `metrics` + `metrics-exporter-prometheus`. Recommended core metrics: per-instance tick duration histogram (p50/p99), tick overrun counter, CCU, per-instance entity count, packets in/out (bytes and count), AOI enter/leave counts, Lua call duration and interrupt count, DB queue depth, jemalloc statistics. Handles should be obtained once when the instance is created and kept in the struct.
- **OpenTelemetry:** **Not needed** for now in a single-process architecture. If separate services such as login/world are split out later, `tracing-opentelemetry` + OTLP is added; keep in mind that Traces is still Beta.
- In dev, `console-subscriber` should be enableable behind a feature.

### Sources
- https://docs.rs/tracing-appender/latest/tracing_appender/rolling/struct.Builder.html
- https://docs.rs/tracing-appender/latest/tracing_appender/non_blocking/struct.NonBlockingBuilder.html
- https://github.com/open-telemetry/opentelemetry-rust (status table)
- https://crates.io/crates/metrics, https://crates.io/crates/metrics-exporter-prometheus, https://crates.io/crates/logroller, https://crates.io/crates/fastrace

---

## 8. Profiling

### Candidates

| Tool | Version | Latest release | Type | Windows | Linux | Note |
|---|---|---|---|---|---|---|
| **Tracy** (`tracy-client` 0.19.1, `tracing-tracy` 0.12.0) | Compatible with Tracy **v0.15.0** | 2026-11-27 | Instrumentation + sampling, frame-based | Yes | Yes | The best for game server tick analysis: frames, zones, plots, locks. Should be enabled conditionally with the `enable` feature (it broadcasts discovery on the LAN; see the security note). **The crate version must match the Tracy GUI version.** |
| puffin (+ puffin_http) | 0.20.0 | 2026-03-18 | Instrumentation | Yes | Yes | 50–200 ns per scope, ~1 ns when disabled. Release pace has slowed (first release after 2024 was 2026-03). MSRV 1.92. |
| **samply** | 0.13.1 | 2025-02-01 | Sampling, Firefox Profiler UI | Yes (ETW) | Yes (perf events) | Fast CPU profiling with no setup required. Should be used with a `profiling` cargo profile that has `debug = true`. |
| pprof-rs | 0.15.0 | 2025-05-27 | Sampling (SIGPROF) | **No** (Unix signals) | Yes | For getting flamegraphs from an HTTP endpoint in production. Can be used now that Linux prod is final. |
| Superluminal | commercial | — | Sampling | Yes (main platform) | **Beta** | An excellent UI on Windows dev; licensed. |
| perf + inferno / flamegraph | inferno 0.12.8, flamegraph 0.6.15 | 2026 | Sampling | — | Yes | Standard on Linux prod. |
| dhat | 0.3.3 | 2024-02-04 | Heap profile | Yes | Yes | For allocation-counting tests. |

### Recommendation
- **Tick analysis: Tracy** (with `tracing-tracy`, existing `tracing` spans become Tracy zones). Should be behind a `profiling` cargo feature and must not go into the production build. The Tracy GUI version and the crate version should be pinned together.
- **CPU hotspots (dev, Windows):** samply; Superluminal if there is a license.
- **Production (Linux):** `perf` / samply. If continuous profiling is wanted, a `pprof-rs` endpoint attached to the admin port (`cfg(unix)` only). `jemalloc_pprof` for memory.

### Sources
- https://github.com/nagisa/rust_tracy_client (version compatibility table)
- https://github.com/EmbarkStudios/puffin
- https://github.com/mstange/samply
- https://crates.io/crates/pprof
- https://superluminal.eu/rust/, https://superluminal.eu/applications/linux/

---

## 9. Testing and benchmarking

### Candidates

| Tool | Version | Latest release | Maintenance | Use |
|---|---|---|---|---|
| **cargo-nextest** | 0.9.152 | 2026-11-13 | Very active. | Parallel and isolated test runner, retries, JUnit output. Works on Windows and Linux. Note: does not run doctests (`cargo test --doc` must be run separately). |
| **insta** | 1.49.0 | 2026-10-03 | Active. | Snapshot tests. There is `assert_binary_snapshot!` for **golden packet** tests, but it is still "experimental". Storing a hex dump or `Debug` output with `assert_snapshot!` is more stable. `cargo insta review`. |
| **proptest** | 1.12.0 | 2026-10-10 | Active. | Round-trip properties for the codec (`decode(encode(x)) == x`), the parser not panicking on malformed packets, inventory and economy invariants. |
| **criterion** | 0.8.2 | 2026-02-04 | Active (now under the `criterion-rs` org). | Statistical micro-benchmarks, HTML reports. |
| divan | 0.1.21 | 2025-04-10 | **Slowed down**: no release for 1.5 years, 50 open issues. | Ergonomic `#[divan::bench]`, allocation counting. The CodSpeed compatibility fork (`codspeed-divan-compat` 6.1.0) is active. |
| gungraun (formerly iai-callgrind) | 0.20.1 | 2026-11-28 | Active. | Valgrind-based **instruction counting**. Noise-free regression detection in CI. **Linux only.** |
| goose | 0.19.2 | 2026-11-15 | Active. | Load testing, but **HTTP-focused**. Not suitable for our custom TCP/UDP protocol. |

### Recommendation
- **Test runner:** cargo-nextest, plus `cargo test --doc` in CI.
- **Protocol:** Golden packets with insta. Real packets captured from the UE5 client should be stored as fixtures, decoded and snapshotted as `Debug`; the encode output should be kept as a hex snapshot. Codec round-trip and fuzz-like "never panic" tests should be written with proptest. `cargo-fuzz` (Linux/nightly only) can be added if needed.
- **Simulation:** Since the two-phase tick is deterministic, `World` + input sequence → `Effect` list snapshot tests (insta) are very valuable.
- **Benchmarking:** **criterion** (active, works on both platforms) is the primary choice. An instruction-count regression gate with gungraun should be added in Linux CI. divan only as secondary due to its maintenance uncertainty.
- **Load testing / bot client:** A separate `bot-client` binary should be written. It should **share** the server's protocol crate (codec, packet types); open thousands of lightweight sessions on tokio and behave scenario-based: login → select character → walk randomly → attack → chat → NPC dialog. To be measured: the server's tick p99 duration, bytes sent/player, AOI crowding. Some of the bots should **deliberately cheat** (speed, range, cooldown violations) so that anti-cheat is validated. Target: staying under 50% of the tick budget with 5,000+ bots on Linux.

### Sources
- https://crates.io/crates/cargo-nextest
- https://docs.rs/insta/latest/insta/macro.assert_binary_snapshot.html
- https://crates.io/crates/proptest, https://crates.io/crates/criterion
- https://github.com/nvzqz/divan, https://crates.io/crates/gungraun, https://crates.io/crates/goose

---

## 10. Error handling and others

| Area | Candidate | Version | Latest release | Assessment |
|---|---|---|---|---|
| Error types (library) | **thiserror** | 2.0.21 | 2026-09-23 | Standard. Enums for domain errors (e.g. `PacketError`, `ScriptError`). |
| | snafu | 0.9.2 | 2026-07-21 | Strong context selectors, but an extra learning cost for the team. Not needed. |
| Errors (application/tools) | **anyhow** | 1.0.105 | 2026-11-23 | For `main`, startup, CLI tools and the bot client. Should not be used on the hot path of game logic. |
| | eyre / color-eyre | 0.6.14 / 0.6.5 | 2026-08 / 2025-05 | color-eyre's maintenance is slow. anyhow is enough. |
| Math | **glam** | 0.34.3 | 2026-11-08 | SIMD `Vec3`/`Quat`; polyanya and landmass also use glam. Being 0.x, a breaking release comes out every few months; should be pinned. **Note: UE5 uses `double` (f64) with Large World Coordinates.** glam has `DVec3`. Whether to choose f32 or f64 should be decided based on the wire format and world size (see below). |
| Time | **jiff** | **1.1.0** | 2026-12-02 (1.0.0: 2026-11-15) | The API became stable with 1.0. Time zones and DST are handled correctly (daily reset, "event every day at 20:00", etc.). `jiff-sqlx` 1.0.0 available. |
| | chrono | 0.4.45 | 2026-06-04 | Still maintained, but jiff is the better choice for new code. If the sqlx or ORM layer only supports chrono, conversion can be done at the boundary. |
| | std `Instant` / tokio `time::interval` | — | — | Monotonic clock for **tick scheduling** and cooldowns. jiff/chrono only for wall-clock time. |
| Locks | std `Mutex`/`RwLock` | — | — | Futex-based and fast since 1.62. This should be the default. |
| | parking_lot | 0.13.0 | 2026-10-21 | No poisoning; offers a `deadlock_detection` feature, upgradable reads and mapped guards. **MSRV 1.95.** Should be used if a real need arises (e.g. deadlock detection in dev). Locks should be rare in the instance task model anyway. |
| Hot-reloading static content | **arc-swap** | 1.9.5 | 2026-11-09 | `ArcSwap<GameData>` (item, skill and NPC tables). **`load_full()` once at the start of the tick** and the same snapshot used for the whole tick; no inconsistency mid-tick. Reload: the new tables are loaded and validated, then `store`. |

### Recommendation
`thiserror` (crates' domain errors) + `anyhow` (binaries and tools), `glam`, `jiff` (wall clock) + `Instant` (tick), std locks (parking_lot optional), `arc-swap` for static content.

### Sources
- https://crates.io/crates/thiserror, https://crates.io/crates/anyhow, https://crates.io/crates/snafu, https://crates.io/crates/eyre
- https://crates.io/crates/glam
- https://crates.io/crates/jiff, https://crates.io/crates/jiff-sqlx, https://www.80aj.com/2026/11/17/rust-jiff-1-0-release/
- https://crates.io/crates/parking_lot, https://crates.io/crates/arc-swap

---

## Summary: recommended stack

| Category | Choice | Note |
|---|---|---|
| Scripting | **mlua 0.12 + Luau** (`vendored`, `async`) | One VM per instance, coroutine-based dialogs, time budget via interrupt, `sandbox()`. |
| Entity storage | **slotmap 1.1** (+ `SecondaryMap`) | `get_disjoint_mut`. A separate NetId on the wire. |
| AOI | **Our own uniform grid** + hysteresis + priority budget; rstar for static content | |
| Navmesh (Phase 2) | **waymark / landmark** (pure-Rust Detour/Recast) or offline bake with **rerecast**; fallback recastnavigation-sys | The UE5 navmesh should not be read directly; geometry export + re-bake with the same parameters. |
| Allocator | **Linux prod: tikv-jemallocator** (+ ctl, pprof); **Windows dev: mimalloc** | A comparative benchmark against mimalloc should be done on Linux. |
| Hash | **foldhash** by default; **SipHash** for client-controlled string keys | fxhash should not be used. |
| Observability | **tracing + tracing-subscriber (JSON) + tracing-appender; metrics + Prometheus exporter** | No OTel for now. |
| Profiling | **Tracy** (behind a feature), samply; perf/pprof-rs on Linux prod | |
| Test / bench | **nextest, insta, proptest, criterion**; gungraun in Linux CI; a custom bot client | |
| Other | **thiserror + anyhow, glam, jiff 1.x, std locks, arc-swap** | |

---

## Decisions for the user

1. **Lua dialect: Luau or Lua 5.4/5.5?** The recommendation is Luau (sandbox, interrupt, speed). However, if the existing ~600 KO scripts use `goto` or 5.3+ integer semantics, or if script authors expect "pure Lua", Lua 5.4/5.5 + `set_hook` + a hand-built `_ENV` sandbox can be chosen. A compatibility scan should be done on a sample of the KO scripts.
2. **Script model: KO-style event-id/state machine, or coroutine-based dialogs?** The coroutine model is more readable. Porting the KO scripts one-to-one, however, requires the event-id model.
3. **Execution model of instance tasks:** For the `!Send` Lua VM, will instances be pinned to threads (`LocalSet` or a runtime per thread)? Or work-stealing `spawn` + the mlua `send` feature (some extra cost)? This decision should be made together with the runtime decision in the other research files.
4. **Coordinate precision: f32 (`Vec3`) or f64 (`DVec3`)?** UE5 uses double with LWC. The world size and the wire format (the type the client sends, quantization) need to be clarified.
5. **Navmesh path (Phase 2):** (a) geometry export from UE + bake on the server side in pure Rust (recommended), (b) a UE `dtNavMesh` dump plugin + FFI/Detour. This choice determines whether an editor plugin needs to be written.
6. **Allocator simplification:** jemalloc's heap-profiling advantage on Linux, or the simplicity of the same allocator (mimalloc) everywhere? The recommendation is jemalloc (prod) + mimalloc (dev); to be finalized after load testing.
7. Will a **Superluminal license** be purchased (for CPU profiling on Windows dev), or are the free samply + Tracy enough?
8. **Log target:** File rotation (tracing-appender/logroller), or stdout + journald/Vector/Loki? Also, will a central metrics/log infrastructure (Prometheus + Grafana) be set up?
9. **Anti-cheat thresholds and policy:** What will be done about violations? First logging only (shadow mode), then correction/pullback (rubber-band), then kick/ban. Tolerances should be calibrated with real latencies in load testing.
