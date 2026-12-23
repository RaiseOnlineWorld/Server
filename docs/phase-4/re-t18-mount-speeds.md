# T18 (partial) — mount speeds (DT_MountInfoDB, 2026-12-23)

The mount-speed half of T18, from the pak DataTable `DT_MountInfoDB` (48 rows). Cols include
`Name, mesh, AnimInstance, Speed, ItemNum, Star, NameShow, Image, Status, …`.

## Speed values  [verified]
`Speed` is the mount's movement speed (UE cm/s). Distribution over the 48 mounts:
| Speed | #mounts |
|---:|---:|
| 900 | 24 |
| 920 | 2 |
| 940 | 4 |
| 960 | 4 |
| 980 | 4 |
| 1000 | 4 |
| 1050 | 4 |
| 1100 | 2 |
Min 900, max **1100**. Speed rises with `Star` rating; the fastest (1100) are 4-star mounts
(ItemNum 800450350, 800500030); several 1050 at 4-5 star. Base mounts = 900. Each row keys by
ItemNum 8004500x0 / 800500xx0 and carries the skeletal mesh + anim BP + socket data.

## T18 remainder — Blueprint/level (not DataTable)
"Race mount **top speed**" for the Mount Race event and the **finish box size** are set in the
MountRace level/BP (`L_MountRace`, a gameplay Blueprint — not in zendecoded, binary), not in
this DataTable. The race likely forces a fixed mount or a speed override there. The general
mount-speed table above is the per-mount data the server needs; the race-specific override +
finish-box volume need the MountRace level export (CUE4Parse per-asset, not available this
pass).

## For the server
Mount speed per ItemNum = DT_MountInfoDB.Speed (900-1100). Export with the DataTables if
needed; the server applies the mount's Speed when mounted.

Evidence: `data/database/pak_mmo_datatables.jsonl` DT_MountInfoDB. Mount ids/speeds are game
data; no network addresses / player data / keys.
