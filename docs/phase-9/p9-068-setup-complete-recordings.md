# P9-068 / G-P1-31: what the official server sends after c2s 0x03/0x0a (2026-12-25)

c2s 0x03/0x0a `actor_self_setup_complete` is the client's last step of its local pawn setup, sent once with its
own actor id. This note settles what the server answers, from the recordings, and checks the RE peer's answer of
2026-12-25 (phase-4-item `929222c73`, `docs/phase-9/re-p9-068-actor-setup-complete.md` on that branch) against them.

## The RE answer and why the recordings overrule it

The RE answer reads the 0x03 channel's names in the catalog (handler `MMOClient_Read0x03ActorSpawn`, its two body
readers, the c2s sender `Send0x03ActorEvent`) and concludes that the server answers 0x03/0x0a with the in-range
s2c 0x03 spawn set. That is an inference from names; no recording was read. The recordings below show that the
official server pushes no spawn list at 0x03/0x0a. The recordings are what the official server did; the server
follows them (R-PROTO-10, mechanics identical to official Rise), not the inference.

## Evidence

Inputs: the nine decoded official zone TCP streams of the prototype repository (`logs/decoded/official-*-s<n>-
{c2s,s2c}.jsonl`, sessions on ports 22000, 23000, 27000 and 27001), and the prototype's reply plan
`data/tcp-reply-plan.json` (capture `zone-20261204-141121-multi`, reply window 0.12 s). Each s2c 0x04 envelope was
opened (zlib after its 3-byte header) and its inner record counted. Only opcodes and counts were read; no name,
id or address is used here.

1. **One 0x03/0x0a per connection, before every actor request.** Each of the nine streams holds exactly one c2s
   0x03/0x0a, the 7th to 9th c2s record (after 0x01, 0x03/0x03, 0x03/0x01, the first SmoothSync states and a
   0x80 ping). In all nine, the client's first c2s 0x03/0x05 `actor_list_request` comes after it (0 requests
   before, all after).
2. **Every spawn list is an answer.** Per stream, the c2s 0x03/0x05 requests and the s2c 0x03/0x06 lists are equal:
   365/365, 56/56, 55/55, 41/41, 36/36, 25/25, 18/18, 12/12, 3/3. The s2c 0x03/0x05 full lists equal the
   requests in eight streams and are fewer in one (5 of 12: its last seven answers are a 6-byte empty 0x03/0x06
   alone). A push at 0x03/0x0a would add a list that no request explains; there is none.
3. **The record right after it is the stat snapshot.** In the reply plan's capture, the only server record in the
   reply window of the 0x03/0x0a (frame 1611) is s2c 0x13/0x02 (frame 1619); in the official session of
   2026-12-12 the next record is one 0x13/0x02 in six of six logins (Phase 3 Task 22,
   `docs/phase-3/official-session-mining.md`; frame 1083 to 1085).
4. **The prototype agrees.** The Node peer answers 0x03/0x0a only from its reply plan (the 0x13/0x02) and builds
   0x03/0x05 and 0x03/0x06 lists only for a c2s 0x03/0x05 request (`server/components/zone-tcp-server.js`,
   `buildActorListReplies`).

## Answer

c2s 0x03/0x0a is answered with s2c 0x13/0x02 `char_state_attr_delta` alone. The nearby actors reach the client as
the answers to its own c2s 0x03/0x05 requests, which it sends after 0x03/0x0a for the actors its UDP channels
name (interest management opens them on relevancy). The "stream me who is around" of the RE answer is therefore
real, but the client drives it through 0x03/0x05; the server pushes nothing at 0x03/0x0a.

Our server already does exactly this: `zone::tcp_session::replies::setup_complete` answers with the player's
`ability_values` (0x13/0x02) after checking the actor id, and `actor_list` answers 0x03/0x05 within the visible set
and the requester's open UDP channels. Nothing changes in the code. The behaviour is pinned by
`ro-game::remote_tcp`:

- `setup_complete_pushes_no_spawn_set_and_the_client_asks_for_it`: a player in view and an open level NPC; the
  0x03/0x0a gets the 0x13/0x02 only, and the following 0x03/0x05 for both is answered (so the test is not vacuous).
- `a_repeated_setup_complete_is_answered_one_to_one_without_a_spawn_set`: three 0x03/0x0a give three 0x13/0x02
  and nothing else. The answer is one record of fixed size per request, the ratio of the ping echo; the
  connection's inbound rate limit (`ro-net-tcp` `RateLimited`, `Flood`) bounds how many arrive, so a repeat
  cannot flood.
- `a_setup_complete_for_another_actor_is_not_answered`: another actor's id gets no answer and one Low violation.

## Side finding (not P9-068)

In one stream the official server answered seven 0x03/0x05 requests with an empty 6-byte 0x03/0x06 and no 0x03/0x05
list. Ours sends neither list when no requested id yields an entry (`actor_list`: "No entry, no answer"). Whether
the client needs the empty 0x03/0x06 for such a request is open; it is a candidate row for the open list.
