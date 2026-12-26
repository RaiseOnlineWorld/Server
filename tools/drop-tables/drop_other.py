"""What the character got outside a monster's box: gathering, chests and exchanges, quests.

An item counts for the request the client sent just before it. Which request that is stands in the
result; an item without one is listed as "no request". The indexes of the social calls are those of
2026-12-04: the calls of 2026-12-17 that were checked did not move, and a payload must fit to the last bit.
"""

import collections

from layouts import Unresolved, load, read_fields
from zone_udp import Short

SOCIAL, COUNT = "SocialSystemComponent_C", 210
WITHIN = 10.0  # s, guessed: the longest time between a request and what it gives (gathering takes seconds)
SOCIAL_CALLS = ("Client_ExchangeItemRunResult", "Client_CraftSytemXp", "Server_PossesObject", "Client_CrossExchangeResult",
                "Client_CraftExchangeResult", "Server_ExchangeItemRun", "Server_RunCraftingExchange", "Server_CrossExchange")
REQUESTS = {"Server_PossesObject": "gathering", "Server_ExchangeItemRun": "exchange or chest",
            "Server_RunCraftingExchange": "crafting", "Server_CrossExchange": "cross exchange", "TurnInQuest": "quest",
            "ServerBankaIslem": "bank", "ServerBagProcess": "bags", "SendServerShopBuying": "shop"}


def social_names():
    return {r["index"]: r["name"] for r in load("catalog/builds/2026-12-04/udp/rpcs.toml")["rpc"]
            if r["class"] == SOCIAL and r["name"] in SOCIAL_CALLS}


def social_calls(event, layouts, names):
    """[(time, frame, name, values)] of the calls wanted here; what does not fit is left out and counted."""
    out, unread = [], 0
    for index, bits in read_fields(event["bits"], COUNT):
        name = names.get(index)
        if name is None or (layouts.rpcs[SOCIAL, name]["direction"] == "s2c") != event["s2c"]:
            continue
        try:
            out.append((event["t"], event["frame"], name, layouts.params(SOCIAL, name, bits)))
        except (Short, Unresolved, OverflowError):
            unread += 1
    return out, unread


def received(calls, social, requests, nodes, start):
    """[{t, item, amount, cause, node, asked}] of every ClientReceiveLoot outside a box.

    `calls`: the session's calls with amounts already as growth; `requests`: [(time, name)] of the pawn;
    `nodes`: actor -> class name."""
    in_box = {f for _, f, n, _, _ in calls if n == "DropItemSucces"}
    asked = sorted([(t, n, None) for t, n in requests if n in REQUESTS] +
                   [(t, n, v) for t, _, n, v in social if n in REQUESTS], key=lambda x: x[0])
    out = []
    for t, frame, name, v, _ in calls:
        if name != "ClientReceiveLoot" or frame in in_box or not v["NewItem"]:
            continue
        before = [a for a in asked if 0 <= t - a[0] <= WITHIN]
        cause, node, needs = "no request", None, None
        if before:
            _, request, values = before[-1]
            cause = REQUESTS[request]
            node = nodes.get((values or {}).get("PossesObject"))
            needs = (values or {}).get("RequiredItemID")
        out.append({"t": round(t - start, 3), "item": v["NewItem"]["ItemNum"], "amount": v["NewItem"]["Amount"],
                    "cause": cause, "node": node, "asked": needs})
    return out


def attempts(social, nodes):
    """How often each thing was asked for: {cause: {node class or required item: times}}."""
    out = collections.defaultdict(collections.Counter)
    for _, _, name, v in social:
        if name in REQUESTS:
            what = nodes.get(v.get("PossesObject")) if "PossesObject" in v else v.get("RequiredItemID") or v.get("MainItemID")
            out[REQUESTS[name]][str(what)] += 1
    return {k: dict(v) for k, v in out.items()}


def results(social):
    """The server's own answers to exchanges: [(name, required item, item, pieces, result code)]."""
    out = []
    for _, _, name, v in social:
        if name == "Client_ExchangeItemRunResult":
            g = v["ExchangeItemGroup"] or {}
            out.append([name, g.get("RequiredID"), g.get("ItemId"), g.get("ItemCount"), v["ResultCode"] or 0])
    return out
