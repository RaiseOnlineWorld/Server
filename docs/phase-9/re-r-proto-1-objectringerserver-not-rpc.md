# RE: R-PROTO-1 — ObjecTringerServer is NOT a net RPC (corrects re-g5e-q1)

Live read-only, build 3794, via ue5cedumper read_list_functions (raw function_flags) +
read_class (params). Corrects the "Run-on-Server RPC" claim in
`[[re-g5e-q1-castle-door-f-toggle-rpc]]`. No PII.

## 1. FunctionFlags — FUNC_Net is NOT set

`ObjecTringerServer` exists on two classes, identical flags:

| class | func_addr | function_flags | num_parms | parms_size |
|---|---|---|---|---|
| EventActionInterface_C | (BP base) | **201457664 = 0x0C020000** | 1 | 8 |
| MMOPlayerController_C   | (controller) | **201457664 = 0x0C020000** | 1 | 8 |

0x0C020000 = **FUNC_BlueprintCallable (0x04000000) | FUNC_BlueprintEvent (0x08000000) |
FUNC_Public (0x00020000)**. **FUNC_Net (0x40) is NOT set; FUNC_NetServer (0x200000) is NOT set.**

So despite the name, `ObjecTringerServer` is a **BlueprintImplementableEvent**, not a
replicated RPC. (The peer was right that a BP function here wouldn't normally be an RPC.)
`ObjectTringerLocal` is likewise a plain BP event. **Do not code ObjecTringerServer as a wire
RPC** — nothing in this BP pair crosses the network by itself.

## 2. Net cache impact — no net-function entry

Because `ObjecTringerServer` lacks FUNC_Net, it is **not** entered into the class net cache
(UE only caches FUNC_Net functions). So the door's net cache is **properties only** — DoorStatus
remains the last/only own replicated entry (CW-DOOR's count stands; there is **no 191st
net-function entry**, no size change, no RPC index to assign).

## 3. Params

`ObjecTringerServer`: num_parms = **1**, parms_size = **8**, ReturnValueOffset = 0xFFFF (**no
return value**). The single param is **TringerPlayer : ObjectProperty → MMO_Native_Player***.
No other param.

## So how does the F toggle actually reach the server?

Open. Since neither the door/lever BP functions nor ObjecTringerServer are FUNC_Net, the
client→server transport for the door toggle must be **native** (a replicated function on
PlayerControllerNative / MMO_Native_Player / a native component, or the server authoritative
flips DoorStatus from its own game logic after a native interact message). That native path is
not pinnable by BP/flag inspection; it needs a breakpoint on the DoorStatus write (held while the
user plays) or native-caller RE. The BP side only does the LOCAL visual (ObjectTringerLocal →
DoorOpenAnim) and the BP event ObjecTringerServer is invoked in-process (server-side after the
native message, or locally), not sent as an RPC.

**Net:** the holder's F does not send a dedicated door BP RPC. DoorStatus (replicated RepNotify
bool) is the only networked piece on this class; its server-side setter is native, TBD.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
