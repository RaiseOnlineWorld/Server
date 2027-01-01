# RE-2.2 — create-clan `application_type` values (Request / Join / Decline)

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet + property export
(cue4parse-export, usmap Ingame_1701). No client, no debugger.

## Question

The create-clan window has a join-rule combo box; `catalog/socketio/events.toml` records
`application_type` as "the join rule chosen in the combo box of the window; which value names
which rule is not known." RE-2.2 asks which numeric value names which rule.

## Finding — the value is the combo's zero-based selected index, as a string

Asset `MMO/Blueprints/UserInterface/ClanSystem/ClanCreate` (`ClanCreate_C`).

**Combo widget `ComboBoxFindType_Application`** — static UMG `DefaultOptions` (no kismet
`AddOption`; the list is designer-set):

| index | option label | default |
|------:|--------------|---------|
| 0 | `Join`    | |
| 1 | `Request` | ← `SelectedOption` (the box opens on this) |
| 2 | `Decline` | |

**`CreateClanEmitServer`** assembles the `create-clan` socket.io payload with
`SIOJsonObject:SetStringField`. The `application_type` field is:

```
ComboBoxFindType_Application -> ComboBoxString:GetSelectedIndex
  -> KismetStringLibrary:Conv_IntToString
  -> SIOJsonObject:SetStringField("application_type", <that string>)
```

i.e. the **zero-based selected index converted to a decimal string**. The whole emit (in order):

| field | source |
|-------|--------|
| `name` | `ClanNameeditableTextBox` text |
| `symbol` | `Conv_IntToString(Index)` (emblem number) |
| `description` | `MultiLineEditableText_0` text |
| `application_type` | `Conv_IntToString(ComboBoxFindType_Application.GetSelectedIndex())` |
| `min_point` | `BPeditableTextBox_2` text |
| `min_level` | `LeveleditableTextBox_3` text |

then `SIOJLibrary:Conv_JsonObjectToJsonValue` → `SocketIOClientComponent:Emit("create-clan", …)`
on `SocketIOClient_Clan`.

## Answer

`application_type` is a **string of the combo's zero-based index**:

- `"0"` = **Join** (open — join without approval)
- `"1"` = **Request** (apply, leader approves — the window's default)
- `"2"` = **Decline** (closed — no applications)

(Labels are the client's own; "Join"=free join, "Request"=apply+approve, "Decline"=closed.
The index→label mapping is the authoritative wire fact; the gameplay meaning of each label is
the client's naming.)

`catalog/socketio/events.toml` `application_type` "which value names which rule is not known"
can be replaced with the table above. Resolves RE-2.2; unblocks WP-2.4 (clan application modes).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
