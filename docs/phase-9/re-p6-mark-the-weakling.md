# Phase-6 — Mark the Weakling ("action 255") + what party members receive (live, 2026-12-25)

## The skill
MAGIC `30161359` (Skill 1088) and `30326639` (Skill 2088), EnName **"Mark the Weakling"**,
MagicIcon 108816, SkillLevel 15, Msp 15, Moral 1, TargetAction 1, Type1 18, Type2 0,
TargetEffect 41039, FlyingEffect 1. Description: *"Detects the player with the lowest physical
defense in 20m radius and marks the player. Party members can see the marked player."*

## "action 255" = MAGIC_TYPE18.skillType
The "255" is the **`skillType`** column of the skill's `MAGIC_TYPE18` row (Type1 18 → MAGIC_TYPE18):
`{iNum:30161359, skillID:108816, skillType:255, lifreTime:0.0, radious:0.0}` (and `30326639` →
`skillID:208816, skillType:255`). So skillType 255 is the mark action; the 20m detection radius is
the skill's behaviour (description), not the TYPE18 `radious` (0 here).

## What party members receive — a minimap marker
The mark reaches the party as a **minimap/HUD marker**, not a buff. On `SocialSystemComponent_C`:
- `CreateMinimapMarker(Location:FVector, ToolTipOnHover:FText, CheckpointState:uint8)` — places the
  marker at the marked player's world `Location`, with a hover tooltip and a `CheckpointState` byte
  (marker kind/state); routed through `MMOUIManager` → HUD root → `ExampleLayout1_C`.
- `ClearMinimspMarker()` — removes it.

So a party member's client, on the mark, gets the marked (lowest-physical-defense) player's world
position + tooltip rendered as a minimap marker; `TargetEffect 41039` is the on-target VFX.

**Method:** MAGIC / MAGIC_TYPE18 from the decrypted game DB; `CreateMinimapMarker` signature from a
live ue5cedumper read (build 3794). Param names only, no values; no addresses.
