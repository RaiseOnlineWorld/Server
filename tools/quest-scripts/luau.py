"""A small reader for our quest scripts: tokens, registrations, item ids and quest keys.

It is not a Luau compiler. It knows comments, strings, numbers and names, which is enough to find
every registration without being misled by a comment or a text. The real syntax check is the host's
own compiler in the CI.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

TOKEN = re.compile(
    r"""
    (?P<space>\s+)
  | (?P<long_comment>--\[(?P<c>=*)\[.*?\](?P=c)\])
  | (?P<comment>--[^\n]*)
  | (?P<long_string>\[(?P<s>=*)\[.*?\](?P=s)\])
  | (?P<string>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)
  | (?P<number>0[xX][0-9a-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)
  | (?P<name>[A-Za-z_]\w*)
  | (?P<mark>\.\.\.|\.\.=|\.\.|==|~=|<=|>=|->|::|[-+*/%^\#&|~<>=(){}\[\];:,.?@])
    """,
    re.VERBOSE | re.DOTALL,
)

OPEN = {"(": ")", "{": "}", "[": "]"}


class ScriptProblem(Exception):
    """A script that cannot be read; the text names the line."""


@dataclass(frozen=True)
class Token:
    kind: str
    text: str
    line: int

    def value(self) -> str:
        """The content of a plain string (our keys and texts hold no escapes that matter)."""
        return self.text[1:-1]


@dataclass(frozen=True)
class Registration:
    key: str
    kind: str  # "simple" or "define"
    line: int


def tokens(source: str) -> list[Token]:
    """All tokens except white space and comments. Raises on an unknown sign or an open bracket."""
    found: list[Token] = []
    stack: list[Token] = []
    position, line = 0, 1
    while position < len(source):
        match = TOKEN.match(source, position)
        if match is None:
            raise ScriptProblem(f"line {line}: cannot read {source[position:position + 20]!r}")
        text = match.group(0)
        kind = next(
            name
            for name in ("space", "long_comment", "comment", "long_string", "string", "number", "name", "mark")
            if match.group(name) is not None
        )
        if kind not in ("space", "comment", "long_comment"):
            token = Token(kind, text, line)
            found.append(token)
            if kind == "mark" and text in OPEN:
                stack.append(token)
            elif kind == "mark" and text in OPEN.values():
                if not stack or OPEN[stack[-1].text] != text:
                    raise ScriptProblem(f"line {line}: {text!r} closes nothing")
                stack.pop()
        line += text.count("\n")
        position = match.end()
    if stack:
        raise ScriptProblem(f"line {stack[-1].line}: {stack[-1].text!r} is never closed")
    return found


def _is(token: Token, kind: str, text: str | None = None) -> bool:
    return token.kind == kind and (text is None or token.text == text)


def registrations(found: list[Token]) -> list[Registration]:
    """Every `quest.simple("key")` and `quest.define("key", ...)`. The key must be written out."""
    result = []
    for i in range(len(found) - 2):
        if not (
            _is(found[i], "name", "quest")
            and _is(found[i + 1], "mark", ".")
            and found[i + 2].kind == "name"
        ):
            continue
        call = found[i + 2]
        if call.text not in ("simple", "define"):
            raise ScriptProblem(f"line {call.line}: quest.{call.text} does not exist")
        rest = found[i + 3 : i + 5]
        if len(rest) < 2 or not _is(rest[0], "mark", "(") or not _is(rest[1], "string"):
            raise ScriptProblem(f"line {call.line}: quest.{call.text} needs the key as a written text")
        result.append(Registration(rest[1].value(), call.text, call.line))
    return result
