# RE-3.3 + RE-1.2 — both server-side: client has UI/data but no handler (routing findings)

**Build:** 2026-12-23 (live client 3794). **Method:** offline SDK header + catalog socketio + the
earlier NFT asset sweep. No client. Both are **negative/routing** results.

## RE-3.3 — gender change: does the official handler reset morph/face/hair, and which fields?

The client has the **request UI** only: `btnGenderChange` / `szb_GenderChange` /
`vbx_SubMenuCharacteGenderChange` (character menu), and a **server** log type
`LogPlayerGenderChange : LogPlayerInfoChangeBase` (with `FPlayerLogPlayerGenderChangeOpen` /
`FServerPlayerGenderChangeLogSendCount` counters). Appearance is stored on the character as
`m_bFace` (`MMO_Native_Player` +0x1290) and `FaceIdx`, with hair/morph in the character-customization
data.

There is **no client-side "reset appearance on gender change" function** — no `ResetAppearance`/
`ResetMorph`/default-face/hair logic tied to the gender-change button. The button just sends the
request; the **server** character-service handler performs the change and the reset.

**Answer:** the reset is **server-side** (the official handler; F 31017 / F 17293 say it resets
appearance to the gender's defaults). The client does not reset morph/face/hair itself. Which exact
fields reset (morph, face, hair) is the **server handler's** decision — enforce/define it there
(WP-3.2). The client-visible appearance fields are `m_bFace`/`FaceIdx` + the customization/morph
data, but the client carries no reset path to confirm the set from the client binary.

## RE-1.2 — NFT costume feature change once a minute: client or server check?

The NFT presence in the client is **costume assets only** (`…/Costumes/…/*_NFT_*` meshes/materials).
There is **no NFT socket.io event**, and **no NFT feature-change timer / cooldown** in the client
(no once-a-minute `UtcNow`/cooldown logic for an NFT feature swap — same kind of negative check as
RE-3.1's skill-bar timer).

**Answer:** the "NFT costume may change its feature once a minute" rule (F 14752) is a **server-side
check** — the client has no NFT feature-change timer. It fits the costume-feature write-back path
(`bonus_place` socket replace, recording-only per P11-056); the server rate-limits it. The client
does not gate it.

## Status note

With these, the cleanly-offline batch items are exhausted. Everything still open in the peer's batch
is either **native-gated** (needs Ghidra xrefs: E7, RE-3.2, RE-3.4, E5 write/read wiring,
G-P3-55/G-P4-90/P11-004) or **server/content** (RE-1.3, RE-2.3, RE-2.4, RE-5.1, RE-5.2, RE-5.5,
E9-server-part, RE-5.4 spin notice). The native set resumes once the 2026-12-23 Ghidra analysis
completes.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
