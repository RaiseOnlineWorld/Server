# P11-001 (was P9-008): the native table behind GetOppositeQuestedSkillBySkillNum

Closes the last open part of P11-001. Everything else was settled (dialog 31 sends
`Server_CharacterSkillTransferRequest()` and code 0 replaces `SkillQuest`, `re-quests.md` R8;
`FidTxtArray` done). The remaining item was the native fixed table behind
`MMOUtility.GetOppositeQuestedSkillBySkillNum` (used only by the nation change, G-P4-153).

**Confirmed on build 3794.** `GetOppositeQuestedSkillBySkillNum(SkillNum)` (exec `0x145582B30`)
just forwards to **`FUN_1457d9450(SkillNum)`**, which is a **hardcoded bidirectional
switch** (not a DataTable):

- Base-skill ids in the `0x1CC2038`+ range (e.g. 0x1CC2038, 0x1CC2039, …) map to their
  quested/awakened counterparts in the `0x1CEA629`+ / `0x1CEA758`+ range, and
- every counterpart maps **back** to its base (the function contains both directions), so it
  is symmetric.
- ~70+ entries per direction; **returns 0** for any skill id with no pair.

So the "opposite quested skill" is a fixed compiled table in the client (matching the
re-r16 finding), keyed by skill id, symmetric, 0 = no mapping. The nation change uses it to
swap a character's quest skill to the opposite side's equivalent. No DataTable or server
lookup is involved — the pairing is static in the binary; our server can mirror it from this
table if it ever needs to validate the swap, but the client resolves it itself.

Source: live ue5cedumper (`read_function_code`) + Ghidra decompile of the exec thunk and
`FUN_1457d9450` on the 2026-12-23 binary.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
