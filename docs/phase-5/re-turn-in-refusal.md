# How the official server tells a refused turn-in

Read 2026-12-22 from the cooked blueprint `Blueprints/MMOPlayerCharacter.uexp` (build 2026-12-04) and the
UE 5.8.2 engine source. The session of the same
day holds the record four times (986 bits, status 1) and confirms every byte below. It answers the part of R15 (`re-peer-answers.md`) that was
left to "the server's own `TurnInQuest` body", and RE8-1 for the one kind of text needed here.

## The server body

Two branches of the turn-in event: after `QuestGiveRewardPlusPlayer` (0x33973) and after `QuestGiveItemPlayer`
(0x35cbe). When the native returns false, both run `AddInfoLogWindow(LogString, LogColor)` with a `Select` on
`TurnStatus`, and nothing else:

| Status | Text (as spelled there) | Key |
|---|---|---|
| 0, 6 | empty | |
| 1 | Quest could not be completed. (Your inventory was full) | `F6F1EB9344437A16F277668DFFFD3040` |
| 2 | Your inventory weight has maximum exceeded. | `C66DFDF8424CCD7ADB2639B8F85A6491` |
| 3 | An error has been occured during the quest complete process. Please try again. | `417C54F24B01518FF57E69957637A2DF` |
| 4 | Quest could not be completed. (Invalid reward selection) | `BBFF30A24F9C509F0DFEC5994FF882CF` |
| 5 | This quest is currently deactivated and cannot be completed. | `FF22137541CB7CEE4FF8309D41E10F7B` |

The namespace of all five is empty. The colour is the constant `LinearColor` (1.0, 0.000304, 0.000304, 1.0).

## The client body

`AddInfoLogWindow` (custom event, 0x25b80) passes both parameters to `GameLogsAddToCombatLog`: the line stands in
the combat log, not in the middle of the screen. The record is unreliable (flags 0xD000040).

## The bytes of the text

`FTextProperty` has no net serializer (`Property.cpp:1125`), so `FText::SerializeText` (`Text.cpp:893`) writes the
form of every archive. A text literal comes from `FTextCache::FindOrCache` with `ETextFlag::Immutable` and the
history `Base`:

| Field | Type | Value here |
|---|---|---|
| flags | u32 | 8 |
| history type | i8 | 0 |
| namespace | FString | count 1, terminator alone (`TextKey.cpp:612` counts it, unlike an empty `FString`) |
| key | FString | the key |
| source string | FString | the English text |

An empty text is the parameter's zero value and is not sent (send bit 0). Catalog type: `ftext_source` (shared with the NPC texts of client 17.0.0),
`ro_protocol::ue::SourceText`.

## What our server does

- Statuses 1 to 5: the official line.
- Status 6 (a task, the time, the level): the official line is empty, so the player would read nothing. We send a
  system message of ours instead (`guessed`).
- A busy player and the gold cap: the official statuses have no value for them, only "try again". We send a system
  message that names the reason (`guessed`).
