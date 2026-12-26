# Batch 1e — Snowball event (P9-129 / P9-120 / P9-130) (official 17.0.1) (2026-12-25)

From the drop-session capture (official-drops-20261225-185119). The capture ended mid-event (memory reap
~19:1x, before the user left ~19:20), so the entry + play are captured but the exit/result/restore are
not. SocialSystemComponent_C / ModularPlayerCharacter_C over the zone UDP. No ids/names/IPs.

## Event room (P9-120 / P9-130)
- **`TeleportUserSucces` ZoneID 18501, ZoneKanalID 6** → **`SetZoneName` "SnowWar-18501" ZoneNumber
  18501**, isEventZone false. So the Snowball event map = **zone 18501 "SnowWar", channel 6** (the
  teleport carries ZoneID/port 18501 + kanal 6; the zone name packet is "SnowWar-18501").

## Loadout (P9-129)
- **Snow Ball ammo (the "9999" stack)** is a normal inventory stack that **decrements per throw via
  `UpdateInventoryNativeRobItemClinet(slot = <active-ammo slot, not sent>, Amount, IsRemove = false)`** —
  Amount ticked 9999 → 9998 → 9997 → … one per Snow Ball thrown. So 9999 is a real consumable stack; the
  throw spends 1 via the rob-item (quantity-change) RPC. The throw itself = MAGIC `30075619` ("Snow Ball",
  FlyingEffect 11101 / TargetEffect 11102); Snowball Explosion = magic `29951060`.
- **Candy Cane** (the 2 in hand) = ITEMBASE items `810470000` + `810480000` (Kind 11), from the 17.0.1 data.
- **Inventory swap / empty bag**: the capture shows the ammo decrement but no single full-inventory
  "replace/clear" RPC near the entry — the real-bag suppression + event loadout appear to be applied
  server-side (the client simply isn't sent the real inventory in the event zone). Not a client RPC here.

## Not captured (event ended after the reap)
The **score/result, the reward, and the real-inventory + appearance RESTORE** after the event are not in
this capture (it stopped mid-event). The **event costume slots/items** (appearance override) and the
**skill whitelist** ("every skill fails, only Snow Ball works") are also not isolated here: skill casts
ride the zone TCP (0x19), not the UDP RPC stream, so the refusal is a TCP/client-lock path, out of this
UDP walk. A fresh capture of a full Snowball round (entry → play → result → exit) would complete these.

## Net
Snowball event = UE RPCs on the zone stream: teleport to zone 18501 "SnowWar" ch6; the Snow Ball ammo is
a 9999 stack decremented by UpdateInventoryNativeRobItemClinet per throw. Loadout items: Candy Cane
810470000/810480000, Snow Ball magic 30075619.
