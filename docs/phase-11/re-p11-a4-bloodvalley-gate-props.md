# A4 — Blood Valley gates: per-instance umap props are only GateMesh + GateGUID

**Build:** 2026-12-23. **Method:** offline cue4parse export of `L_BloodValley.umap` actor overrides.
No client. Extends E2 (re-p11-e2-bloodvalley-gates).

## Finding

The two gate actors (`AbysActor_C` `Gate1_0`, `Gate1_1`) carry **only two per-instance property
overrides** in the umap:

- `Gate1_0`: `GateMesh` (its StaticMeshComponent) + `GateGUID = 42F47A26-4C9264AC-DB0BB7BB-804012F5`
- `Gate1_1`: `GateMesh` + `GateGUID = CF7961EA-44942059-352A9F94-78644579`

**`GateName` and `GatePlayetTown` are NOT serialized on the instances** — they stay at the
`AbysActor_C` class/CDO default, so the umap gives no per-gate destination. (`GetTeleportZoneIndex`
matches `GateName`→`GatePlayetTown` at interact time, per E2, but those values aren't placed
statically on these two instances.)

## Answer

The per-instance static data that distinguishes the two gates is just **`GateGUID`** (the two GUIDs
above) plus the mesh — **not** `GateName`/`GatePlayetTown`. So each gate's monument mapping can't be
read from the umap; it is established at runtime (`GateInit` populates `GatePlayetTown`, keyed by the
gate — likely the `GateGUID` or the server's gate registration). To map Gate1_0/Gate1_1 to their
monuments concretely, read the live instances' `GateName`/`GatePlayetTown` while in Blood Valley
(dumper, when that map is loaded), or take it from the server's gate config. Note (from E2) there are
exactly **two** gate actors, not three, so the left/central/right framing maps to 2 gates + the GUIDs
above.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
