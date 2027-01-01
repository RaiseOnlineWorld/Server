# E8 — Lucky Draw join emit: `items` element shape, and it sends only the chosen option

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet
(cue4parse-export, usmap Ingame_1701) of `WBP_LuckyDraw_Wnd_Details`. No client.

## Question

A draw offers several entry options and the player joins with one of them (gold or an item).
What does one `items` element of `FuncLuckyJoinEmit` hold, and does the client send **all**
requirements or **only the chosen** one?

## Finding

**`FuncLuckyJoinEmit`** builds the `lucky` socket.io emit:

| field | source |
|-------|--------|
| `action` | string literal `"join"` |
| `id` | `Conv_IntToString(Jucky ID)` — the draw's id |
| `items` | `SIOJsonObject:SetArrayField("items", items)` — the `items` array member |

then `Conv_JsonObjectToJsonValue` → `SocketIOClientComponent:Emit("lucky", …)` on
`SocketIOClient_Clan`.

**One `items` element** is built by the widget's `NewFunction` as a JSON object and appended
with `KismetArrayLibrary:Array_Add(items, …)`:

| element field | source member | type |
|---------------|---------------|------|
| `type`     | `Type_Lucky` (member; "Rewards"-style kind) | `SetStringField` |
| `item_id`  | `Conv_IntToString(ItemIDLucky)` | `SetStringField` |
| `quantity` | `Conv_IntToString(CountLucky)` | `SetStringField` |

So each element = `{ "type": <kind>, "item_id": <id>, "quantity": <count> }` (all strings).
`type` names the requirement kind (distinguishes e.g. gold vs item); `item_id`/`quantity` carry
the specifics. The concrete value set of `type` comes from the option/draw data feeding
`Type_Lucky`, not from this widget.

**Only the chosen option is sent.** `Type_Lucky` / `ItemIDLucky` / `CountLucky` are **single
value** members (not arrays) that hold the currently-picked entry option. The join path in
`ExecuteUbergraph_WBP_LuckyDraw_Wnd_Details`:

1. `KismetArrayLibrary:Array_Clear(items)` — empties the array,
2. sets `Type_Lucky` (and ItemID/Count) from the clicked option,
3. calls `NewFunction` **once** → appends exactly one element,
4. `FuncLuckyJoinEmit` sends `items`.

So although `items` is an array (shape permits several), the join fills it with **exactly one
element — the requirement the player chose**. It does not send every entry option's requirement.

## Answer

- `items` element = `{type, item_id, quantity}` (strings): the kind, item id, and count of the
  requirement the player pays.
- The client sends **only the chosen entry option** (one-element array), not all requirements.
  `items` is cleared and re-filled with one element per join.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
