# `socketio-emits`: the Socket.IO events of the client Blueprints

`tools/ro-uexport/socketio_emits.py` reads the Blueprint bytecode that `ro-uexport kismet` exports (`docs/tools/ro-uexport.md` section 12) and lists, per function, the Socket.IO events it emits or binds and the JSON keys it writes and reads. It automates the method of the clan and party socket RE (`docs/phase-9/re-u8-u12-u14-clan-party-socketio.md`, P9-342): the event is the string constant given to `SocketIOClient.Emit`, and the request keys are the `Set*Field` keys of the emitting function. Python 3, no packages; it reads no client file and no key.

## 1. Use

```
ro-uexport kismet --build 2026-12-17 --match "Blueprints/Clan/" --out tmp/match/2026-12-17
python tools/ro-uexport/socketio_emits.py tmp/match/2026-12-17/kismet.jsonl --out tmp/match/2026-12-17/emits.jsonl
python tools/ro-uexport/socketio_emits.py tmp/match/2026-12-17/kismet.jsonl --table
```

The prototype's `cue4parse-export kismet` output has the same record shape and is read too; there a function may appear twice (base and patch container) and the last record wins. Records without `bytecode` (the prototype's error records) are skipped.

## 2. Output

One JSON line per function that calls an `Emit*` or a `Bind*Event*` function, sorted by path and function:

| Key | Meaning |
|---|---|
| `path`, `func`, `outer` | the package, the function (`ExecuteUbergraph_<Class>` is the event graph), its class |
| `emits` | per emit: `function` (`Emit`, `EmitWithCallBack` ...), `event` (the string constant; `eventIsLiteral` false when the name comes from an expression, which is then described, never guessed), `socket` (the object it is called on, e.g. `SocketIOClient_Clan`), `payload` (the payload expression), `namespace` when a constant third argument is given, `statement` / `offset` (top-level statement index and its byte offset), `payloadObjects` and `payloadKeys` (below) |
| `binds` | per bind: `event`, `handler`, `socket`, `statement`: events the server sends to the client |
| `setFields` | every `Set*Field("key", ...)` call of the function: `key`, `kind` (`SetStringField`, `SetNumberField` ...), `object` (the JSON object), `statement` |
| `getFields` | the same for `Get*Field` / `TryGet*Field` / `HasField`: keys of a reply that is parsed |

`--table` prints one Markdown row per emit instead: event, `asset:function`, socket, payload keys, every key set in the function.

## 3. Request keys: what the columns prove

The rule (RE peer, 2026-12-25): the request keys of an event are the `Set*Field` keys in the **same function** as its emit, never the string constants pooled over the asset. A key that only a `Get*Field` reads belongs to the reply (`max_level` of `update-clan` was such a case).

- `setFields` is the complete list of the function. In a small function with one emit (`FuncItemRecoveryEmit`) it is the request.
- `payloadKeys` narrows it for event graphs, which hold many emits in one function: the keys written on the JSON objects the payload is built from. They are found by following the function's local assignments (`EX_Let*`, `Value = Conv(Json)`) backwards from the payload expression, transitively. A value that reaches the payload another way (an out parameter of a call, a member variable set in another function) is not followed: an empty `payloadKeys` beside a non-empty `setFields` means "read the function", not "no keys".

Both are read from the bytecode. A new event is confirmed against a recording before the server relies on it (R-PROTO-1).

## 4. The bytecode shape it reads

CUE4Parse 1.2.2 writes each expression with `Token` (the `EX_*` name); a call (`EX_FinalFunction`, `EX_LocalFinalFunction`, `EX_CallMath`, `EX_VirtualFunction`, `EX_LocalVirtualFunction`) has `Function` (an object reference `{ObjectName, ObjectPath}` or a name) and `Parameters`; `EX_Context` has `ObjectExpression` (the object) and `ContextExpression` (the call on it); a variable has `Variable` (a property path); a string constant has `Value`. The names were read from the converter in the CUE4Parse assembly. A function or variable name is taken from any of these forms (`Function'/Script/X.Y:Name'` gives `Name`). The tree is walked without recursion, so a deep expression does not stop the tool.

## 5. Tests

`python -m unittest discover -s tools/ro-uexport -p 'test_*.py'`: on synthetic bytecode with made-up names (no client data): an emit with its socket, namespace and payload keys; reply keys kept apart; two emits in one event graph keeping their own keys; an event name from a variable; a bind; a function without socket calls; a tree 5,000 levels deep; the last record of a function winning; a broken line named by its number; the JSONL and table output.
