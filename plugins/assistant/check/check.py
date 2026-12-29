#!/usr/bin/env python3
"""Checks the assistant against the demo game's own cards.

Every demo card with rules text and abilities is read by the assistant, and
what it makes is compared with the abilities the card really has. Then come
texts written in other words, and texts it must turn down.

  check.py <assistant program> <model.gguf> [--part 1/4] [--only words]
"""
import argparse, json, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
demo = json.loads((ROOT / "crates/cardforge-core/demo/demo.json").read_text())
items = {k: [i for i in demo["items"] if i["kind"] == k] for k in ("element", "resource", "keyword", "cardType")}
UNIT = next(t for t in items["cardType"] if t["name"] == "Unit")["id"]
SPELL = next(t for t in items["cardType"] if t["name"] == "Spell")["id"]
LIFE = next(r for r in items["resource"] if r["name"] == "Health")["id"]
SKELETON = next(c for c in demo["cards"] if c["name"] == "Skeleton")["id"]
named = lambda l: [{"id": i["id"], "name": i["name"]} for i in l]


def game(text):
    low = text.lower()
    return {
        "cardTypes": [{"id": t["id"], "name": t["name"], "fights": t["id"] == UNIT, "leaves": "afterPlay" in t["data"]} for t in items["cardType"]],
        "elements": named(items["element"]), "resources": named(items["resource"]), "keywords": named(items["keyword"]),
        "stats": [{"id": "attack", "name": "Attack"}, {"id": "health", "name": "Health"}],
        "health": "health", "life": LIFE, "hand": "hand", "discard": "discard", "play": "field", "discardName": "Discard pile",
        "cards": [{"id": c["id"], "name": c["name"]} for c in demo["cards"] if c["name"].lower() in low][:20],
    }


def norm(abilities, element=None, values=None):
    """What an ability does, without names, prompts, keys and defaults."""
    out = []
    for a in abilities:
        t = dict(a["trigger"])
        if t.get("source", {}).get("who") == "this" or t["event"] in ("played", "destroyed") and "source" not in t:
            t.pop("source", None)
        t = {k: v for k, v in t.items() if v not in (None, False) and not (k == "zone" and v == "field")}
        groups = {}
        for g in a.get("targets", []):
            f = {k: v for k, v in g.get("filter", {}).items() if not (k == "zone" and v == "field") and not (k == "cardTypeId" and v == UNIT)}
            if "tag" in f:
                f["tag"] = f["tag"].lower()
            n = g.get("count", {"min": 1, "max": 1})
            groups[g["key"]] = (g.get("kind", "card"), json.dumps(f, sort_keys=True), g.get("chooser", "controller"), None if g.get("chooser") == "all" else n["max"])
        steps = []
        for s in a["steps"]:
            p = {k: v for k, v in (s.get("params") or {}).items() if k not in ("cap", "zone")}
            if isinstance(p.get("element"), dict):
                # "This card's element"; a card can have several.
                p["element"] = element[0] if isinstance(element, list) else element
            if isinstance(p.get("amount"), dict) and "$field" in p["amount"]:
                p["amount"] = values[p["amount"]["$field"]]
            p = {k: v for k, v in p.items() if not (k in ("count", "amount") and v == 1)}
            if "onto" in p:
                p["onto"] = groups.get(p["onto"], p["onto"])
            to = s.get("target")
            steps.append([s.get("effect", s["do"]), sorted((k, json.dumps(v)) for k, v in p.items()), groups.get(to, to)])
        out.append(json.dumps([t, a.get("cost") or {}, steps], sort_keys=True, default=list))
    return sorted(out)


def fx(effect, target=None, **p):
    return {"do": "effect", "effect": "cardforge." + effect, "params": p, **({"target": target} if target else {})}


def ab(trigger, *steps, targets=(), **more):
    return {"trigger": trigger, "steps": list(steps), "targets": list(targets), **more}


def pick(owner, chooser="controller", n=1, **f):
    return {"key": "t", "filter": {"owner": owner, **f}, "chooser": chooser, "count": {"min": n, "max": n}}


ME, FOE = "controller", "opponent"
played = {"event": "played"}
turn = {"event": "turnStarts", "whose": "self"}
eot = {"type": "endOfTurn"}
# Texts nobody at Homebrew wrote as a card, and what they mean.
OTHER = [
    (SPELL, "Sear a foe's creature for four, then patch yourself up by two.", [ab(played, fx("damage", "t", amount=4, field="health"), fx("heal", ME, amount=2, resource=LIFE), targets=[pick("opponent")])]),
    (UNIT, "Last breath: your opponent throws away two cards.", [ab({"event": "destroyed"}, fx("discard", FOE, count=2))]),
    (UNIT, "Each time you cast a Spell, draw a card.", [ab({"event": "played", "source": {"who": "mine", "cardTypeId": SPELL}}, fx("draw", ME))]),
    (UNIT, "At the end of your turn, you gain 1 Health.", [ab({"event": "turnEnds", "whose": "self"}, fx("heal", ME, amount=1, resource=LIFE))]),
    (UNIT, "When this attacks, it gets +2 Attack this turn.", [ab({"event": "attacks"}, fx("modify-value", "this", field="attack", amount=2, duration=eot))]),
    (SPELL, "Kill two enemy Units.", [ab(played, fx("destroy", "t"), targets=[pick("opponent", n=2)])]),
    (UNIT, "Tap: deal 1 damage to any Unit.", [ab({"event": "activated"}, fx("damage", "t", amount=1, field="health"), targets=[pick("any")], cost={"tap": True})]),
    (SPELL, "Enemy Units get -1 Attack until end of turn.", [ab(played, fx("modify-value", "t", field="attack", amount=-1, duration=eot), targets=[pick("opponent", "all")])]),
    (SPELL, "Take an extra turn after this one.", [ab(played, fx("extra-turn", ME))]),
    (UNIT, "When played, your opponent puts the top 3 cards of their deck into their discard pile.", [ab(played, fx("mill", FOE, count=3))]),
    (SPELL, "Tap an enemy Unit. Draw a card.", [ab(played, fx("tap", "t", mode="tap"), fx("draw", ME), targets=[pick("opponent")])]),
    (UNIT, "Whenever an enemy Unit is destroyed, draw a card.", [ab({"event": "destroyed", "source": {"who": "opponents", "cardTypeId": UNIT}}, fx("draw", ME))]),
]
# Written after the assistant was finished, to see how it does on texts it was
# never adjusted for. Leave them out when improving it, or write new ones.
NEW = [
    (UNIT, "When this Unit blocks, draw a card.", [ab({"event": "blocks"}, fx("draw", ME))]),
    (UNIT, "At the beginning of your turn, each player draws a card.", [ab(turn, fx("draw", "all"), targets=[{"key": "all", "kind": "player", "player": "any", "chooser": "all", "count": {"min": 0, "max": 20}}])]),
    (SPELL, "Destroy each enemy Unit. You lose 3 Health.", [ab(played, fx("destroy", "t"), fx("modify-resource", ME, resource=LIFE, amount=3, mode="subtract"), targets=[pick("opponent", "all")])]),
    (SPELL, "Your Units gain Swift until end of turn.", [ab(played, fx("add-keyword", "t", keyword=next(k["id"] for k in items["keyword"] if k["name"] == "Swift"), duration=eot), targets=[pick("self", "all")])]),
    (UNIT, "Whenever your opponent plays a Spell, deal 1 damage to them.", [ab({"event": "played", "source": {"who": "opponents", "cardTypeId": SPELL}}, fx("damage", FOE, amount=1, resource=LIFE))]),
    (UNIT, "When this enters play, destroy an enemy Unit with 2 or less Attack.", []),
    (SPELL, "Create three Skeletons.", [ab(played, fx("create-token", ME, card=SKELETON, count=3))]),
    (UNIT, "Whenever this deals damage, gain 1 Health.", [ab({"event": "dealsDamage"}, fx("heal", ME, amount=1, resource=LIFE))]),
    (SPELL, "Deal 5 damage to a random enemy Unit.", [ab(played, fx("damage", "t", amount=5, field="health"), targets=[pick("opponent", "random")])]),
    (UNIT, "Pay 2 Fire: this Unit gets +1 Attack this turn.", [ab({"event": "activated"}, fx("modify-value", "this", field="attack", amount=1, duration=eot), cost={"elements": {next(e["id"] for e in items["element"] if e["name"] == "Fire"): 2}})]),
    (UNIT, "When this is destroyed, return it to your hand.", [ab({"event": "destroyed"}, fx("move", "this", to="hand", side="owner"))]),
    (SPELL, "Double the Attack of one of your Units this turn.", []),
]
# It must say it can't, and not make something up.
REFUSE = [
    (SPELL, "Swap the Attack and Health of every Unit until end of turn."),
    (SPELL, "Search your deck for a Unit and put it into your hand."),
    (UNIT, "If you control three or more Undead, draw a card."),
    (SPELL, "Choose one: draw two cards, or deal 2 damage to an enemy Unit."),
    (UNIT, "Units with less Attack than this can't block it."),
    (SPELL, "Flip a coin. If heads, destroy an enemy Unit."),
    (SPELL, "Take control of an enemy Unit."),
    (UNIT, "This costs 1 less for each Imp you control."),
]


# Read word for word, these say something else than the demo card does:
# Fireball's own ability only hits enemy Units.
LITERAL = {"Fireball": [ab(played, fx("damage", "t", amount=3, field="health"), targets=[pick("any")])]}


def cases():
    seen = set()
    for c in demo["cards"]:
        v = c["values"]
        text = v.get("text", "")
        if v.get("abilities") and text and text not in seen:
            seen.add(text)
            yield "demo", c["name"], c["cardTypeId"], text, norm(LITERAL.get(c["name"], v["abilities"]), v.get("element"), v)
    for kind, text, want in OTHER:
        yield "other", "", kind, text, norm(want)
    for kind, text, want in NEW:
        yield "new", "", kind, text, norm(want)
    for kind, text in REFUSE:
        yield "refuse", "", kind, text, None


def main():
    p = argparse.ArgumentParser()
    p.add_argument("program"); p.add_argument("model")
    p.add_argument("--part", default="1/1"); p.add_argument("--only", default=""); p.add_argument("--json")
    a = p.parse_args()
    which, of = map(int, a.part.split("/"))
    todo = [c for c in cases() if a.only.lower() in (c[0] + " " + c[1] + " " + c[3]).lower()][which - 1 :: of]
    run = subprocess.Popen([a.program], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def ask(i, method, params):
        run.stdin.write(json.dumps({"id": i, "method": method, "params": params}) + "\n"); run.stdin.flush()
        for line in run.stdout:
            m = json.loads(line)
            if m["id"] == i and "progress" not in m:
                return m
        sys.exit("the assistant stopped")

    ask(0, "hello", {"downloads": {"model": a.model}})
    types = {t["id"]: t["name"] for t in items["cardType"]}
    score, flagged, took = {}, 0, []
    for i, (group, name, kind, text, want) in enumerate(todo, 1):
        t = time.time()
        m = ask(i, "text.toAbilities", {"text": text, "cardName": name, "cardType": types[kind], "game": game(text)})
        took.append(time.time() - t)
        parts = m.get("result", {}).get("parts", [])
        made = [x["ability"] for x in parts if x.get("ability")]
        warned = any(x.get("problem") or x["notes"] for x in parts)
        if want is None:
            good = not made
        else:
            good = norm(made) == want
        ok, n = score.get(group, (0, 0))
        score[group] = (ok + good, n + 1)
        print(f"{i}/{len(todo)} {took[-1]:.0f}s", end=" ", file=sys.stderr, flush=True)
        if not good:
            flagged += warned
            print(f"\n{'FLAGGED' if warned else 'WRONG'} [{group}] {name}: {text}\n  made {json.dumps(m.get('error') or parts)[:900]}" + (f"\n  want {want}" if want else ""), flush=True)
    run.stdin.close()
    print("\nSCORE", a.part, json.dumps({k: f"{v[0]}/{v[1]}" for k, v in score.items()}), f"wrong but flagged: {flagged};", f"first {took[0]:.0f}s, then {sum(took[1:]) / max(1, len(took) - 1):.1f}s a card")


main()
