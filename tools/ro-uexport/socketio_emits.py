#!/usr/bin/env python3
"""Socket.IO events of the client Blueprints, read from the bytecode export of `ro-uexport kismet`.

Input: a `kismet.jsonl` (`docs/tools/ro-uexport.md` section 12): one line per Blueprint function,
`{path, func, outer, offsets, bytecode}`, the bytecode as CUE4Parse's expression tree (`Token` = `EX_*`).
The prototype's `cue4parse-export kismet` output has the same shape and is read too (a path may repeat
there: the last record of a function wins).

For every function that calls a Socket.IO `Emit*` or binds an event (`Bind*Event*`), one output line:

- `emits`: the event name (a string constant, or the expression that gives it), the socket object, the
  payload expression, and the JSON keys written into the payload object (`payloadKeys`, see below);
- `binds`: the events the function binds to a handler (server-to-client events);
- `setFields` / `getFields`: every `Set*Field` / `Get*Field` call of the function with its key and the JSON
  object it is called on, in statement order.

Rule (RE peer, 2026-12-25): the request keys of an event are the `Set*Field` keys of the emitting function,
not the string constants pooled over the whole asset; `Get*Field` keys parse a reply. `payloadKeys` narrows
this further: the keys written on the JSON objects the payload is built from, found by following the local
assignments (`EX_Let*`) of the function backwards from the payload expression. An event graph
(`ExecuteUbergraph_*`) holds many emits in one function, so `payloadKeys` is the column to read there;
`setFields` stays as the complete list. Both are derived from the bytecode: confirm a new event against a
recording before the server relies on it.

usage:
    python tools/ro-uexport/socketio_emits.py <kismet.jsonl> [--out <file.jsonl>] [--table]

`--table` prints one Markdown row per emit instead of the JSON lines. Reads no client file and no key.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from typing import Any, Iterable, Iterator

CALL_TOKENS = frozenset(
    {"EX_FinalFunction", "EX_LocalFinalFunction", "EX_CallMath", "EX_VirtualFunction", "EX_LocalVirtualFunction"}
)
CONTEXT_TOKENS = frozenset({"EX_Context", "EX_Context_FailSilent", "EX_ClassContext"})
VARIABLE_TOKENS = frozenset(
    {"EX_LocalVariable", "EX_InstanceVariable", "EX_LocalOutVariable", "EX_DefaultVariable", "EX_ClassSparseDataVariable"}
)
STRING_TOKENS = frozenset({"EX_StringConst", "EX_UnicodeStringConst", "EX_NameConst"})
LET_TOKENS = frozenset(
    {"EX_Let", "EX_LetBool", "EX_LetObj", "EX_LetWeakObjPtr", "EX_LetDelegate", "EX_LetMulticastDelegate", "EX_LetValueOnPersistentFrame"}
)

EMIT = re.compile(r"^Emit")
BIND = re.compile(r"^Bind\w*Event")
SET_FIELD = re.compile(r"^Set\w*Field$")
GET_FIELD = re.compile(r"^(Get|TryGet)\w*Field$|^HasField$")
WRAPPED = re.compile(r"^[A-Za-z0-9_]+'(.*)'$")


def leaf_name(text: str) -> str:
    """`Function'/Script/SIOJson.SIOJsonObject:SetStringField'` -> `SetStringField`."""
    m = WRAPPED.match(text)
    if m:
        text = m.group(1)
    for sep in (":", "."):
        if sep in text:
            text = text.rsplit(sep, 1)[1]
    return text


def name_of(value: Any) -> str | None:
    """The name of a function or property reference, in any of the forms CUE4Parse writes."""
    if isinstance(value, str):
        return leaf_name(value) if value else None
    if isinstance(value, list):
        names = [n for n in (name_of(v) for v in value) if n]
        return names[-1] if names else None
    if isinstance(value, dict):
        for key in ("Path", "ObjectName", "Name", "ObjectPath", "New", "Old"):
            if key in value:
                found = name_of(value[key])
                if found:
                    return found
    return None


def function_name(call: dict) -> str | None:
    for key in ("Function", "VirtualFunctionName", "StackNode", "FunctionName"):
        if key in call:
            found = name_of(call[key])
            if found:
                return found
    return None


def string_value(expr: Any) -> str | None:
    if isinstance(expr, dict) and expr.get("Token") in STRING_TOKENS:
        value = expr.get("Value")
        if isinstance(value, str):
            return value
        return name_of(value)
    return None


def describe(expr: Any) -> str:
    """A short text for an expression: a string constant quoted, a variable by name, a call as `Name(...)`."""
    if not isinstance(expr, dict):
        return "?"
    token = expr.get("Token", "?")
    text = string_value(expr)
    if text is not None:
        return json.dumps(text, ensure_ascii=False)
    if token in VARIABLE_TOKENS:
        return name_of(expr.get("Variable")) or token
    if token == "EX_Self":
        return "self"
    if token in CONTEXT_TOKENS:
        return f"{describe(expr.get('ObjectExpression'))}.{describe(expr.get('ContextExpression'))}"
    if token in CALL_TOKENS:
        return f"{function_name(expr) or '?'}(...)"
    return token


def variables_in(expr: Any) -> set[str]:
    """Every variable an expression reads (anywhere in its tree)."""
    found: set[str] = set()
    for node, _ in walk(expr):
        if node.get("Token") in VARIABLE_TOKENS:
            name = name_of(node.get("Variable"))
            if name:
                found.add(name)
    return found


def children(node: dict) -> Iterator[Any]:
    for key, value in node.items():
        if key == "Token":
            continue
        if isinstance(value, dict) and "Token" in value:
            yield value
        elif isinstance(value, list):
            for item in value:
                if isinstance(item, dict) and "Token" in item:
                    yield item


def walk(root: Any) -> Iterator[tuple[dict, str | None]]:
    """Every expression under `root` with the object it is called on (`ctx.Call()`), without recursion."""
    if not isinstance(root, dict):
        return
    stack: list[tuple[dict, str | None]] = [(root, None)]
    while stack:
        node, target = stack.pop()
        yield node, target
        if node.get("Token") in CONTEXT_TOKENS:
            obj = node.get("ObjectExpression")
            inner = node.get("ContextExpression")
            if isinstance(inner, dict):
                stack.append((inner, describe(obj)))
            if isinstance(obj, dict):
                stack.append((obj, None))
            continue
        kids = list(children(node))
        for kid in reversed(kids):
            stack.append((kid, None))


def let_parts(node: dict) -> tuple[str | None, Any]:
    target = node.get("Variable")
    value = node.get("Expression", node.get("Assignment"))
    if isinstance(target, dict) and "Token" in target:
        name = name_of(target.get("Variable")) if target.get("Token") in VARIABLE_TOKENS else None
    else:
        name = name_of(target)
    return name, value


def analyse(record: dict) -> dict | None:
    """The Socket.IO view of one function record; None when it neither emits nor binds."""
    bytecode = record.get("bytecode")
    if not isinstance(bytecode, list):
        return None
    offsets = record.get("offsets")
    emits: list[dict] = []
    binds: list[dict] = []
    set_fields: list[dict] = []
    get_fields: list[dict] = []
    sources: dict[str, set[str]] = {}

    for index, statement in enumerate(bytecode):
        offset = offsets[index] if isinstance(offsets, list) and index < len(offsets) else None
        where = {"statement": index}
        if isinstance(offset, int):
            where["offset"] = offset
        for node, target in walk(statement):
            token = node.get("Token")
            if token in LET_TOKENS:
                name, value = let_parts(node)
                if name:
                    sources.setdefault(name, set()).update(variables_in(value))
            if token not in CALL_TOKENS:
                continue
            fname = function_name(node)
            if not fname:
                continue
            params = node.get("Parameters") or []
            params = params if isinstance(params, list) else []
            first = params[0] if params else None
            if EMIT.match(fname):
                emit = {
                    "function": fname,
                    "event": string_value(first) if string_value(first) is not None else describe(first),
                    "eventIsLiteral": string_value(first) is not None,
                    "socket": target,
                    "payload": describe(params[1]) if len(params) > 1 else None,
                    **where,
                }
                if len(params) > 2 and string_value(params[2]) is not None:
                    emit["namespace"] = string_value(params[2])
                emit["_payloadVars"] = sorted(variables_in(params[1])) if len(params) > 1 else []
                emits.append(emit)
            elif BIND.match(fname):
                binds.append(
                    {
                        "function": fname,
                        "event": string_value(first) if string_value(first) is not None else describe(first),
                        "socket": target,
                        "handler": string_value(params[1]) if len(params) > 1 and string_value(params[1]) is not None else (describe(params[1]) if len(params) > 1 else None),
                        **where,
                    }
                )
            elif SET_FIELD.match(fname) and string_value(first) is not None:
                set_fields.append({"key": string_value(first), "kind": fname, "object": target, **where})
            elif GET_FIELD.match(fname) and string_value(first) is not None:
                get_fields.append({"key": string_value(first), "kind": fname, "object": target, **where})

    if not emits and not binds:
        return None

    for emit in emits:
        objects = closure(set(emit.pop("_payloadVars")), sources)
        keys: list[str] = []
        for field in set_fields:
            if field["object"] in objects and field["key"] not in keys:
                keys.append(field["key"])
        emit["payloadObjects"] = sorted(objects)
        emit["payloadKeys"] = keys

    out = {"path": record.get("path"), "func": record.get("func")}
    if record.get("outer") is not None:
        out["outer"] = record.get("outer")
    out.update({"emits": emits, "binds": binds, "setFields": set_fields, "getFields": get_fields})
    return out


def closure(start: set[str], sources: dict[str, set[str]]) -> set[str]:
    """The variables `start` is built from, following `name = f(vars...)` assignments transitively."""
    seen = set(start)
    todo = list(start)
    while todo:
        name = todo.pop()
        for source in sources.get(name, ()):
            if source not in seen:
                seen.add(source)
                todo.append(source)
    return seen


def read_records(lines: Iterable[str]) -> list[dict]:
    """The function records of a kismet export; the last record of a (path, func, outer) wins."""
    records: dict[tuple, dict] = {}
    for number, line in enumerate(lines, 1):
        line = line.strip()
        if not line:
            continue
        try:
            record = json.loads(line)
        except json.JSONDecodeError as e:
            raise SystemExit(f"line {number}: not JSON ({e.msg})")
        if not isinstance(record, dict) or "bytecode" not in record:
            continue  # an error record of the prototype exporter
        key = (record.get("path"), record.get("func"), record.get("outer"))
        records.pop(key, None)
        records[key] = record
    return sorted(records.values(), key=lambda r: (str(r.get("path")), str(r.get("func")), str(r.get("outer"))))


def table(results: list[dict]) -> str:
    rows = ["| event | emitted by | socket | payload keys | keys set in the function |", "|---|---|---|---|---|"]
    for result in results:
        all_keys: list[str] = []
        for field in result["setFields"]:
            if field["key"] not in all_keys:
                all_keys.append(field["key"])
        for emit in result["emits"]:
            event = f"`{emit['event']}`" if emit["eventIsLiteral"] else f"({emit['event']})"
            asset = str(result["path"]).rsplit("/", 1)[-1]
            rows.append(
                "| {} | `{}:{}` | {} | {} | {} |".format(
                    event,
                    asset,
                    result["func"],
                    emit["socket"] or "",
                    ", ".join(f"`{k}`" for k in emit["payloadKeys"]),
                    ", ".join(f"`{k}`" for k in all_keys),
                )
            )
    return "\n".join(rows) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("kismet", help="kismet.jsonl of `ro-uexport kismet`")
    parser.add_argument("--out", help="write the JSON lines here instead of standard output")
    parser.add_argument("--table", action="store_true", help="print a Markdown table of the emits instead")
    args = parser.parse_args(argv)
    with open(args.kismet, encoding="utf-8") as f:
        records = read_records(f)
    results = [r for r in (analyse(rec) for rec in records) if r is not None]
    if args.table:
        text = table(results)
    else:
        text = "".join(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n" for r in results)
    if args.out:
        with open(args.out, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    else:
        sys.stdout.write(text)
    emits = sum(len(r["emits"]) for r in results)
    print(f"[socketio-emits] {len(records)} functions read, {len(results)} with Socket.IO calls, {emits} emits", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
