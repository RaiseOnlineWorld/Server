# P11-019 (was P9-564): the `character-shortcuts` socket emit (keys)

`ClinetGuiInviteUI` is already settled (`ClinetGuiInviteUI(LeaderName, ClanName)`). This
resolves the remaining lead: the socket `character-shortcuts` emit.

**Found in `KarakterMenusuUI_C.LoadType`** (build-3794 paks,
`/Game/MMO/Blueprints/UserInterface/KarakterDialogMenu/KarakterMenusuUI`). It builds a
Socket.IO JSON object and emits it:

```
obj = ConstructJsonObject()
obj.SetStringField("action", <action>)   // e.g. "stats"
obj.SetStringField("type",   <type>)     // e.g. "load" (load/save)
obj.SetStringField("self",   <...>)      // present in the stats/self branch
obj.SetStringField("slot",   <slotNum>)  // the shortcut slot
SocketIOClientComponent.Emit("character-shortcuts", obj, "/")
```

So the `character-shortcuts` event payload is a JSON object with string fields
**`action`, `type`, `slot`** (plus `self` in the stats branch). `LoadType` is a shared
builder that also drives a stats emit (values `"stats"`/`"statsload"`), so the exact value
set per field depends on the load/save branch taken; the field **keys** are as above. The
emit is on a `SocketIOClientComponent` (the character/clan dialog's socket), namespace `/`.

This gives the RE peer the concrete emit site and key names; the exact per-branch values and
the server's reply shape still want a clan-socket recording (G10-Q3).

Source: cue4parse-export kismet of `KarakterMenusuUI` (build-3794 paks + 1701 usmap).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
