# Guessed values of Phase 11 BATCH25-R (the castle lever, the castle war's nameless chat)

Branch `phase-11/b25-castle` (2027-01-01). Row P11-100 of `open-list.md`; what the RE answers (RE 2e2d35b8d and
195fdbf56 on phase-4-item: `docs/phase-11/re-p11-100-castle-lever-objetrigger.md`,
`docs/phase-11/re-p11-100-castlewar-chat-names.md`) leave to us is listed here (R-PROTO-10).

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| A lever is pressed within 2,000 cm of its door's body | `ro_game::event::castle_war::gates::LEVER_REACH_CM` | the trigger names the door, not the lever; the lever's `DoorLever_Box` stands at its door, whose `PawnBoundSize` is 1,000; the box's extent is not read | the box extent of `BP_CastleDefenseWarInteractableDoorLever` (static RE), or an official recording of a press |
| A refused press answers `Client_ObjectEventLogMessage`: `PossesDistanceError` too far, `BusyOrDead` dead or leaving, else `ObjectHasBeenDestoreyed` | `LeverRefusal::code` | the codes of the client's `EObjectErrorMessageType` that fit; no official refusal of a lever is recorded | an official recording of a refused press |
| Only Say and Yell lines go nameless in the castle war; party, clan, alliance, global lines and whispers keep the name | `ro_social` `chat/lines.rs` `hides_the_name` | RE 195fdbf56 says the server must blank the name, not of which channels; Say and Yell are the lines of the place (the coordinator's rule for an RE that names none) | an official recording of chat inside the castle war |
| A nameless line keeps its sender's id (`PlayerID`) and everything else | `outgoing` | only the name is shown (RE: the widget renders `PlayerName`); whether the official server blanks the id too is not known | the same recording |
| The nameless instances are the open rooms of the castle war events' zones, refreshed every 5 s; the preparation counts as the war | `ro_server::nameless_chat` | the war is fought in a room of its own that lives only for the war (K399 (1)); World knows rooms, not their events | the same recording (whether names show during the preparation) |
