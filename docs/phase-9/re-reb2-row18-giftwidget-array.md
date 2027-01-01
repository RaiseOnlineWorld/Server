# RE-BATCH-2026-12-27b row 18 — ClientGiftsWidget / GiftWidget GiftArray (2026-12-27)

From the `GiftWidget` bp-dump (`/Game/MMO/Blueprints/UserInterface/Event/GiftWidget`). Confirms G4's guess.
No player data.

## GiftArray element type = EventGift (confirmed)
`GiftWidget_C` has:
- **`GiftArray` : `ArrayProperty`, inner = `EventGift`** (`/Script/RiseOnline`) — i.e. `TArray<EventGift>`.
  This confirms the G4 guess in `[[re-g3-g4-luckydraw-spinboard-gifts]]` (the widget's own gift list is
  `EventGift`, not some other struct).
- `GiftItems` : `ObjectProperty` — the child item-row widget (`GiftItems.uasset`) that renders each entry.
- The widget is populated by `ShowWidget(Gift: TArray<EventGift>)` / `GiftWidgetShowWidget(Gift:
  TArray<EventGift>)`.

`EventGift` = `{ ItemId, ItemName, Count, Duration, ExpirationTime, bFlag }` — the universal event-reward
item struct (the very same struct used by `EventRoom_Mount_C.WinGift`/`LostGift`, see
`[[re-g1-mr-mount-race]]`).

## Sender
The gift list reaches the widget via the **`MMOPlayerState_C` s2c gift path** (G4: the PlayerState
replicates `Gift: TArray<EventGift>`, and the client opens the GiftWidget with that array). So
"ClientGiftsWidget" is fed server→client as a `TArray<EventGift>` and shown through
`ShowWidget`/`GiftWidgetShowWidget`. Row resolved: element type = `EventGift` (G4 confirmed), sender = the
MMOPlayerState gift s2c.
