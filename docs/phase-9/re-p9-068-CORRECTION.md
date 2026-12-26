# P9-068 CORRECTION — the server pushes NO spawn set on 0x03/0x0a; the client pulls actors with 0x03/0x05 (2026-12-25)

**Supersedes the "Answer" of `re-p9-068-actor-setup-complete.md` (929222c73).** That doc
inferred, from the 0x03 channel's handler/sender names, that the server answers
`actor_self_setup_complete` (0x03/0x0a) by pushing the in-range **s2c 0x03 ActorSpawn**
set. Phase 8 checked nine decoded official zone-TCP recordings + the reply plan
(`docs/phase-9/p9-068-setup-complete-recordings.md`, phase-8-ahead `fd6627f24`) and the
recordings overrule the inference. Recordings win (R-PROTO-10); I read none when I wrote
929222c73.

## Corrected answer

- **0x03/0x0a `actor_self_setup_complete` is answered with s2c `0x13/0x02`
  (char_state_attr_delta) alone** — the player's own stat snapshot — **not** a spawn set.
  Confirmed by the recordings (the only server record in the 0x0a reply window is
  0x13/0x02) AND by the catalog's own 0x0a note (`tcp/opcodes/actor.toml`: "answered with
  s2c 0x13/0x02 char_state_attr_delta, the server's next record in six of six logins of
  the official session 2026-12-12").
- **The nearby actors reach the client as answers to its OWN c2s `0x03/0x05`
  `ACTOR_LIST_REQUEST`**, which the client sends *after* 0x03/0x0a, one request per actor
  its UDP interest-management channels name. The server answers each with the
  `0x03/0x05` full record and/or `0x03/0x06` list. Per stream the requests and answers
  are 1:1 (365/365, 56/56, 55/55, 41/41, 36/36, 25/25, 18/18, 12/12, 3/3). A push at
  0x03/0x0a would add a list no request explains; the recordings show none.

So the "stream me who is around" intent in the original doc is real, but the **client
drives it via 0x03/0x05**; the server pushes nothing at 0x03/0x0a beyond the 0x13/0x02.

What stays correct from 929222c73: 0x03 is the actor-spawn/-list channel; the body
readers are `MMOClient_Read0x03FullCharStruct` / `…CompactSpawn`; c2s senders are
`Send0x03ActorList` (the 0x03/0x05 request) and `Send0x03ActorEvent` (the 0x03/0x0a
event). Only the "what answers 0x0a" conclusion was wrong.

## Side finding — the empty 6-byte 0x03/0x06 (client side)

In one official stream, seven 0x03/0x05 requests were answered by a bare 6-byte
`0x03/0x06` with no 0x03/0x05 record. The client-side question (does the client *need*
that empty 0x06?): the 0x03 list handler is `MMOClient_Read0x03ActorSpawn`
(image `0x1456410F0`). The 0x03/0x06 payload is a count-prefixed actor list, so an empty
list (count 0) is structurally benign — the reader takes the count and loops zero times,
leaving no half-consumed bytes. That means the empty 0x06 is a well-formed "your request
matched nothing" acknowledgement, not a parser requirement: the client does not block on
it, but sending it keeps the request/answer stream 1:1 (which the recordings show the
official server mostly maintaining). The exact branch in `0x1456410F0` that distinguishes
"empty list ack" from "drop" could not be decompiled this session (Ghidra bridge was busy
on a long scan); the structural reading above is from the catalog field matrix, not from
reading that loop — flag for a follow-up decompile if Phase 8 wants the precise trigger.

**Method:** deferred to Phase 8's recordings for the answer; catalog `tcp/opcodes/actor.toml`
field matrix for the 0x03 sub-opcode structure. No player data, no addresses (image-relative
code addrs only), no keys.
