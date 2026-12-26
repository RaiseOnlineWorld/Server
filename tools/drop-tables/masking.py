"""Texts of a recording are masked where they are read: nothing that uses the readers can print them.

A recording holds account and character names, session keys, shop hashes and tokens (R-SEC-1, K125).
Every text and byte field becomes a `Hidden`: it shows its length only, and can be compared, counted
and searched for, but not turned back into text. The exceptions are named here, by field: numbers and
dates sent as text, and texts of the game itself. A field that is not named is masked.
"""

# Fields whose text is a number, a date or a text of the game, never of a player.
OPEN_FIELDS = frozenset({
    "experience", "loyalty", "gold", "bank_money", "Price",  # numbers
    "free_begin", "premium_begin",  # dates of the assistant
    "event_name", "ZoneName", "MessageFish",  # game texts
})


class Hidden:
    """A text that can be compared and searched for, never shown."""

    __slots__ = ("_secret",)

    def __init__(self, value):
        object.__setattr__(self, "_secret", value.encode("utf8") if isinstance(value, str) else bytes(value))

    def __setattr__(self, *_):
        raise AttributeError("a hidden text does not change")

    def __repr__(self):
        return "<hidden, %d bytes>" % len(self._secret)

    __str__ = __repr__

    def __format__(self, _):
        return repr(self)

    def __len__(self):
        return len(self._secret)

    def __eq__(self, other):
        return isinstance(other, Hidden) and other._secret == self._secret

    def __hash__(self):
        return hash(self._secret)

    def __reduce__(self):
        raise TypeError("a hidden text is not written to a file")

    def found_in(self, data):
        """Whether the bytes hold this text (for a leak scan)."""
        return self._secret in data

    def known(self, texts):
        """The one of these known game texts it equals, or None."""
        return next((t for t in texts if t.encode("utf8") == self._secret), None)


def mask(field, value):
    """The value as a script may see it."""
    if isinstance(value, (str, bytes, bytearray)) and field not in OPEN_FIELDS:
        return Hidden(value)
    return bytes(value).decode("latin1") if isinstance(value, (bytes, bytearray)) else value
