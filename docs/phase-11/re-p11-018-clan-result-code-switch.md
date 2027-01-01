# P11-018 (was P9-563): Client_ClanNameChangeResult switches on iResultCode (cases 1–4 + default)

Advance on the clan result-code → message question, from the live-build BP graph
(cue4parse-export kismet of `SocialSystemComponent_C`, build-3794 paks). The handlers
are BP events on `SocialSystemComponent_C`; all logic is in
`ExecuteUbergraph_SocialSystemComponent`.

## Client_ClanNameChangeResult(iResultCode, NewClanName, UsedCouponSlot)

The handler is a **`K2Node_SwitchInteger` on `iResultCode`** (not a per-code message
table). Decoded compare chain (ubergraph statements 1396–1403):

```
if iResultCode != 1 … ; if iResultCode != 2 … ; if iResultCode != 3 … ; if iResultCode != 4 …
```

→ **cases {1, 2, 3, 4}**, plus:
- **iResultCode == 0 → success**: `"Name change process has successful."` (and the new
  name is applied).
- **unmatched (default) → generic** `KismetTextLibrary::Format("Clan name change error ({err})", iResultCode)`
  — i.e. the raw numeric code is shown, no friendly text.

The specific case messages drawn in this region (ubergraph statements 1414–1422):
- `"This clan name is already using."`
- `"This clan is not exists. Please Re-login game."`
- `"The clan name length must be in range 4 - 25 characters!"`

This confirms the earlier result (abba3f31e: message pool + case set stand) and pins
the **switch variable (iResultCode) and the case set {1,2,3,4} with 0 = success and a
numeric-format default**. The exact case-number ↔ specific-string pairing still needs
the per-statement jump targets, which cue4parse does not emit (all StatementIndex
offsets are null); that final step is the approved read-only breakpoint session
(K393 (2)) or a bp-dump with real offsets. Best structural inference (UE emits
`K2Node_SwitchInteger` case bodies in pin order after the compare chain): cases
1/2/3 → {already-using, not-exists, length-4-25} in that order, case 4 → a further
branch, default → the numeric format — to be confirmed at the breakpoint.

## Client_UpdateClanNoticeError(errCode) / notice

- Success path: `"Clan announcement updated : {newtext}"` (OnUpdateClanNoticeText).
- Client pre-check before sending: `"You must be a clan leader to change the announcement."`.
- No dedicated per-errCode notice-error strings were found in the SSC ubergraph
  (the `EObjectErrorMessageType` 0–23 switches in this graph belong to the object/Posses
  system — SuccessPosses, InventoryFull, MountError, … — not the clan notice), so the
  notice errCode is likely shown through a shared/generic path; its exact mapping also
  waits the breakpoint session.

So the server side can keep sending the numeric result code; the client shows success
for 0, a couple of specific strings for the low cases, and the raw code otherwise.
Nothing new to build server-side beyond the codes already sent.

Source: cue4parse-export kismet (build-3794 paks + 1701 usmap); live ue5cedumper
(`read_search_objects`, `read_object`, `read_list_enums`) to anchor the classes/enums.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
