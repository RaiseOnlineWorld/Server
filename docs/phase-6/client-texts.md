# Phase 6: texts of the client the plan relies on

Read on 2026-12-22 from the cooked Blueprint assets of the client build of **2026-12-04** (`zendecoded/Content/MMO/Blueprints/UserInterface/<asset>.uexp` in the prototype directory): the serialized texts and the text literals of the bytecode. A value of Phase 6 that names no row here and no official text is registered as `guessed`. The current build was not at hand; the check against it is open.

| No | Asset | Text key | Text |
|---|---|---|---|
| C1 | `ClanSystem/ClanCreate` | `47A17AE14B7C364631D62E863D4B4ED2` | Create (1.000.000 gold ) |
| C2 | `ClanSystem/ClanCreate` | `DCBE23054686D48EB7FD1AB1D95EB950` | Between 3 and 21 letters. |
| C3 | `ChatBlockList/ChatBlockList` | `245277AB42F31B1100A5DDB7DEAD06F8` | You can add a maximum of 50 users. |
| | same asset | `65BF7B8E4FE6A1867D582EA6537B7D28`, `F38B59294EC465B93AC524B265C74D56`, `1634AEF746F331CADBB68DA0DF0A2175`, `CF901999443B5A73F1E8A186C44B1098`, `647FA24943455EB02AA696AC4793C412` | the kinds: all chats, private msg, trade, party, duel. "Merchant", which the plan lists as well, was not found among the texts of the asset |
| C4 | `PartySekking/SekkingParty` | `5CD2C0EF4AC15D677230C28820785FC0` | What kind of party/party members you're looking for (Max 40 characters) |
| C5 | `OfflineStore/AuctionHouse` | `2110DF7F45D40877E3E184BD04C8FB2F` | First, you need to get the products from the My Orders section. |
| C6 | `OfflineStore/AuctionHouse` | `D42D5A294ADA1DC17303689EC61F62FC` | Tax price(2%) won't be received. Are you sure? |
| C7 | `OfflineStore/AuctionHouse` | `EF2AF55A49FA2AFF054645B605E3FA39` | You will pay a ({2}%) tax price. Are you sure? |
| C8 | `SellingPazar/SellingPazar` | `F395F09C43ED91C8F15CAD9FED211F80` | Hire an NPC to sell your items for a small tax rate. |
| C9 | `SellingPazar/SellingPazar` | `1084B8744BAAE012C9C5038D17DD8DE5` | You cannot put items for more than 2.100.000.000 |
| C10 | `SellingPazar/SellingPazar` | `01306D4C48AEAFC11364F5B3D34581D2` | You can't have the same items with different prices on your merchant. |
| C11 | `SellingPazar/BuyingPazar` | `2F7247BE48FE70F3751AD19ECE5E1126` | There is a character around, try a different place. |
| C12 | `PartySekking/SekkingParty` | `4BAACDC5433BDAB030D869A664541E1D` | You cannot use this function. Because you are already in a party! |
| C13 | `ClanSystem/Buildings/ClanBluildingShop` | `86D681E2416C891767C744993B022E16` (the text's own key) | Only clan leader can buy items from the clan shop. Purchased items are added to the Warehouse. |
| C14 | `ClanSystem/Buildings/ClanBluildingBuy` | `9C4247914C4570795C095085C2FF454D` | Your donation will be added to your clan's warehouse. You can't get your materials back. |
| C15 | `ClanSystem/ClanManage` | `23D8C6604BCDDF7D073ABCAF160A12F8`, `06E214B14C77F1BAC9FA11A7FF6D4FC2`, `DC116CE54E639732A557A8A5EF526CA8`, `B725FD5947BFC89D1C45B38E4AB740E7`, `AE2B589F408CDF3F542902B2198C9D08`, `4D3F7F1A4F38301593FC3DA9842023E7`, `9CF09EA34CBB066D37BEE2B653CC2327`, `978112024BC238DA2A9CBA8CE694F1E7`, `2C47476248CA4EB88AAD149E572B9280`, `389756504ED2FA6B52F97CB6CD44CD48`, `76422DE44020C3931487DAA9EF334623`, `D2FFA191468511F58FAB649405BD51C3`, `B5AB32064080F309CF44F4BB3A8AAE11` | the rights, in this order: Accept / Reject Clan Requests; Change Member Roles; Change Clan Message & Description; Clan Bank - Deposit Items; Clan Bank - Withdraw Items; Warehouse - Deposit Items; Warehouse - Withdraw Items; Clan Buildings Upgrade / Repair / Stop Construction; Rally For Clan Boss; Change Clan Name / Symbol / Cloak; Disband Clan; Change Title; All Chat. The columns of the window are Leader, Assistant and Member |

## Found beside them

| Asset | Text key | Text | Used for |
|---|---|---|---|
| `OfflineStore/AuctionHouse` | `3173A288483492AD5C5F0580DAB879AB` | Item Name (min. 3 char.) | the search takes 3 letters: the client agrees with PN 9.5.0 |
| `OfflineStore/AuctionHouse` | `3B62B26244FC0DCF2DE600A6FF652CDA` | This merchant is not in your current map. | purchase at a merchant |
| `SellingPazar/SellingPazar` | `2AC4B1474960915ED136B3ADC58A27CB`, `778F9A1244ACC2E94071678203989010` | Tax (0%): / Tax ({1}%): | no tax at a stall the player stands behind |
| `SellingPazar/SellingPazar` | `36B279B349BE9BFF9FF7BEB03354F273` | Your character stands by your stall, you can't do anything else. Your items will also be listed on Marketplace | **the goods of an attended stall are listed in the marketplace too** |
| `SellingPazar/SellingPazar` | `2E2CE95B47E8C784731F1CBFD03CA706` | Your character stands by your stall, you can't do anything else. Create buy orders on Marketplace | the attended buy stall makes orders of the marketplace |
| `SellingPazar/BuyingPazar` | `50B0E9454C0966BF215E4E9EFAA17258` | Adding item failed because of reaching max slot count. | the buying window has 20 places (`BuyingPazarSlot` to `BuyingPazarSlot_19`) |
| `SellingPazar/BuyingPazar` | `C73241B7481C581668A0A995E3F8512E`, `830C01CC41E2F19FE61E7F8C14009D11` | Rune has been added to your item / You cannot add runes to this item | a buy order can ask for runes |
| `PartySekking/SekkingParty` | `631621E14FB2D9E2FCAF7D9FDE8CCD2E` | {1}/8 | a party has 8 members |
| `ClanSystem/ClanDonate` | `84C09EF643E9142CA2261D8DEE76B97F`, `15162E80469BC658617C6E86B2EEFB5A`, `B8B42C37418293946F282BAEB8F2D766` | Gold: {1} / Battle Point: {1} / Rise Cash: {1} | what the window donates; action points are not in it |

## Merchant window

The number of lines of the **selling** window is a property (`SlotCount` of `SellingInventory_C`) that was not read; the buying window has 20. The highest order limit is 20 as well, so container 100 (128 slots) holds both many times over.
