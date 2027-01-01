# P11 section A — meteor timer/area + OnClientEventNotify block (offline kismet)

## Meteor timer + area (BP_PortalGate, static kismet)
- **Meteor Area** BoxComponent: RelativeLocation **Z = +7927** (high above the gate), RelativeScale3D
  **{100, 100, 50}** (default 32-unit box × scale ≈ a 3200×3200×1600 volume above the portal — meteors fall
  from it down onto the gate footprint). BoxExtent not overridden (default × the scale).
- CDO meteor params: **FxExplosionCount 4**, **SmokeCount 7**, **isMeteorSpawn true**,
  MeteorSpawnActor = BP_MeteorSpawn_C, MeteorAreaLocation/MeteorAreaSize = {0,0,0} (filled at runtime in
  SpawnInit from the live Meteor-Area transform).
- **MeteorSpamnTimer**: the ubergraph arms timers via `K2_SetTimerDelegate` with periods **0.1 s** and
  **3.0 s** (the 3.0 s is the recurring meteor-spawn tick; 0.1 s is the fast sub-tick). Other time consts in
  the graph: 2000, 300, 100, 5, 3, 2, 1.6, 0.66, 0.2, 0.1, 0.02.
- **RegionSkillTimes**: seeded in the ubergraph as `RegionSkillTime` structs; `GetRegionSkill` walks them vs
  GetTimeSeconds to pick the current timed skill. Int seeds seen: 1, 12, 46 (the schedule indices/counts).
  Marked **partly**: the exact per-entry {time → skill} mapping needs the full ubergraph flow trace; the
  mechanism (timed region-skill schedule driving MeteorSpawn) is confirmed.

## OnClientEventNotify block (what can stop the join window) — MMOPlayerState_C
Flow (confirmed): `OnClientEventNotify(EventId, FinisMinutes(seconds), EventName)` → `CreateEventWidget`,
which calls (in order): `GetEventWidgetById(EventId)` → `IsValid` → `EqualEqual_IntInt`/`NotEqual_IntInt`
(the EventId/terminal compare) → `MMOUIManager:Get` → **`GetHUDRoot`** → `PanelWidget:AddChild` of EventJoin_C.
- **The gate on the window**: the join widget is only added when the **HUD root is obtained** via
  `MMOUIManager:Get → GetHUDRoot`, which requires a valid local MMOPlayerController_C / its HUD. If the local
  controller/HUD isn't ready (a transition, no HUD), GetHUDRoot yields nothing and the window is NOT added —
  i.e. an event notice that arrives before the HUD/controller is up is dropped (not queued). That is the
  "MMOPlayerController_C check that can block the join window."
- Plus the EventId dedupe: if a widget for that EventId already exists, `IsValid`+`RemoveFromParent` removes
  it and the int gate re-creates only when the notice is active (a `-1`/terminal FinishTime closes it without
  re-creating; an open window ignores later notices — per the dumper live read, phase-11/notice-fix).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
