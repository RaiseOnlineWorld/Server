# B-5 / P9-189 — "Region" in Server_UserItemShowWithRegion + receiver filtering (2026-12-25)

**Question:** what does `Region` in `Server_UserItemShowWithRegion` hold, and does the
receiver filter by it? No player data.

## There is no standalone `Region` field — the scope is `iChatType`

`Server_UserItemShowWithRegion` (`SocialSystemComponent_C` / SocialSystemNativeComponet,
c2s NetReliable|NetServer, sent by the chat input when an item is laid into a chat line —
cooked ChatInput ubergraph 0xEE3) has this **verified** param set (catalog
`udp/rpcs/social_system_component_c.toml`):

`Message` (fstring, the typed line), `ItemId` (i32, item number = InventoryItemStruct.Num),
`ItemCount` (i32, always 1), `ItemDuration`, `ItemRentalTime`, `ItemExpirationTime`,
`ItemFlag` (u8), `RuneDetails` (struct ItemRuinSlot, the rune slots), `iType` (u8, always
**17** = "item line" kind), and **`iChatType`** (u8, the channel).

**No param is literally named `Region`.** The "…WithRegion" in the RPC name is realized by
**`iChatType`** — the EChatChannel the line is posted to:

| iChatType | channel |
|--:|---|
| 16 | say |
| 17 | yell |
| 18 | party |
| 19 | guild |
| 9 | alliance |
| 0 | any other |

So "Region" = the chat channel/scope the item-show rides. The item's full stat block
(ItemId + duration/rental/expiration/flag + rune slots) travels so each receiver can render
the item tooltip inline in that chat line.

## Does the receiver filter by it? — yes, via the chat channel

The server rebroadcasts the item-show line to the audience of `iChatType`, exactly like a
normal chat line in that channel: proximity / same-zone for **say (16)** and **yell (17)**,
and membership-based for **party (18) / guild (19) / alliance (9)** regardless of location
(0 = whatever the "other" routing is). The receiving client shows the item tooltip only for
lines it is a member/recipient of — the filtering is the ordinary chat-channel routing, not
a separate numeric region. "Yell/say = local region, party/guild/alliance = your group" is
the practical meaning of the RPC's "Region".

**Method:** catalog `udp/rpcs/social_system_component_c.toml` (verified param set +
iChatType meanings from the cooked ChatInput). No player data, no addresses, no keys.
