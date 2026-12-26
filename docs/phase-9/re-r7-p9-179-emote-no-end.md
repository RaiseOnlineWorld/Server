# R7 / P9-179 — how the client shows an emote entry with "no end" (2026-12-25)

**Question:** how does the client show an emote entry with no end? **Answer: the client's
emote catalog (`EmoteInfoDT`) carries no duration/end field at all — an emote's end is
governed by its animation montage (loop vs one-shot), not by data. A "no-end" emote is a
looping montage the client plays until the player cancels it (moves/acts).** No player data.

## The emote catalog has no end/duration field

The emote DataTable `DT_EmoteInfo` (`/Game/MMO/DataTables/Emote/DT_EmoteInfo`) uses row
struct **`EmoteInfoDT`** (live + SDK):

```
struct EmoteInfoDT : TableRowBase {
    int32  ItemNum;        // 0x08
    int32  EmoteID;        // 0x0C
    FString EmoteName;     // 0x10
    Texture2D* Image;      // 0x20  (slot icon)
    Texture2D* DisableImage;// 0x28 (greyed icon)
}
```

There is **no `Duration`, `EndTime`, `Loop`, or lifetime field** — the catalog is only
`{id, name, icon}`. So the client does not bound an emote by a data value; nothing in the
emote entry encodes an "end."

## The end is montage-driven

Each emote maps to a character animation montage under
`/Game/Characters/REMAKE/Animations/Emote/**` (e.g. `A_CHAR_PM_dance2`,
`AM_Char_PF_victory`, `A_CHAR_LM_Attitude_Walk`, `A_CHAR_LM_Walk_It_Out`,
`A_CHAR_PM_Window_Cleaner_Snoop`). Whether an emote "ends" is a property of that **montage's
play mode**, not the table:

- A **one-shot** emote (e.g. a victory pose) plays its montage once and ends on its own.
- A **"no-end"** emote (a continuous dance / walk-style loop, e.g. the Attitude-Walk /
  Walk-It-Out set) plays a **looping** montage with no intrinsic end — the client keeps it
  playing until the player cancels it by moving, acting, or re-emoting.

So "an emote entry with no end" is shown by looping its montage indefinitely; the UI slot
(icon from `Image`, greyed `DisableImage`) does not display a timer because there is no
duration to show.

## Residual

The exact play call (loop flag / cancel trigger) sits in the emote-play path, which did not
surface as a named function in the char-select game state captured here, and the P9-179
server-research framing may mean a specific social-emote broadcast rather than the local
catalog. The **client-data fact is firm**: `EmoteInfoDT` has no end/duration field, so any
"no end" behaviour is montage-loop-driven, not data-driven. If Phase has a wire capture of
an emote broadcast with a duration field, that would pin the networked side.

**Method:** live `EmoteInfoDT` struct + emote montage packages; SDK `EmoteInfoDT`; filelist
`DT_EmoteInfo`. No player data, no addresses, no keys.
