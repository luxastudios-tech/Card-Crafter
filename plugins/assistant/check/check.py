#!/usr/bin/env python3
"""Checks the assistant against the demo game's own cards.

Every demo card with rules text and abilities is read by the assistant, and
what it makes is compared with the abilities the card really has. Then come
texts written in other words, and texts it must turn down.

Conditions, choices, searching and counting come from shapes.json, which has
the abilities the texts become; Homebrew's tests play some of them.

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
        "health": "health", "life": LIFE, "hand": "hand", "discard": "discard", "play": "field", "deck": "deck",
        "discardName": "Discard pile", "playName": "Battlefield",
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
        def plain(s):
            if s["do"] != "effect":
                branches = {k: [plain(x) for x in s.get(k) or []] for k in ("steps", "then", "else")}
                options = [[plain(x) for x in o["steps"]] for o in s.get("options", [])]
                return [s["do"], branches, options, s.get("cost") or {}, json.dumps(s.get("condition"), sort_keys=True)]
            p = {k: v for k, v in (s.get("params") or {}).items() if k not in ("cap", "zone")}
            if isinstance(p.get("element"), dict):
                # "This card's element"; a card can have several.
                p["element"] = element[0] if isinstance(element, list) else element
            if values and isinstance(p.get("amount"), dict) and "$field" in p["amount"]:
                p["amount"] = values[p["amount"]["$field"]]
            p = {k: v for k, v in p.items() if not (k in ("count", "amount") and v == 1)}
            if "onto" in p:
                p["onto"] = groups.get(p["onto"], p["onto"])
            to = s.get("target")
            return [s["effect"], sorted((k, json.dumps(v, sort_keys=True)) for k, v in p.items()), groups.get(to, to)]

        steps = [plain(s) for s in a["steps"]]
        # The demo's "in your Main phase" is what the app does anyway.
        only = a.get("condition") if values is None else None
        out.append(json.dumps([t, a.get("cost") or {}, only, steps], sort_keys=True, default=list))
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
    (UNIT, "When this enters play, destroy an enemy Unit with 2 or less Attack.", [ab(played, fx("destroy", "t"), targets=[pick("opponent", field={"field": "attack", "comparison": "atMost", "value": 2})])]),
    (SPELL, "Create three Skeletons.", [ab(played, fx("create-token", ME, card=SKELETON, count=3))]),
    (UNIT, "Whenever this deals damage, gain 1 Health.", [ab({"event": "dealsDamage"}, fx("heal", ME, amount=1, resource=LIFE))]),
    (SPELL, "Deal 5 damage to a random enemy Unit.", [ab(played, fx("damage", "t", amount=5, field="health"), targets=[pick("opponent", "random")])]),
    (UNIT, "Pay 2 Fire: this Unit gets +1 Attack this turn.", [ab({"event": "activated"}, fx("modify-value", "this", field="attack", amount=1, duration=eot), cost={"elements": {next(e["id"] for e in items["element"] if e["name"] == "Fire"): 2}})]),
    (UNIT, "When this is destroyed, return it to your hand.", [ab({"event": "destroyed"}, fx("move", "this", to="hand", side="owner"))]),
    (SPELL, "Double the Attack of one of your Units this turn.", []),
]
ELEMENT = {i["name"]: i["id"] for i in items["element"]}
KEYWORD = {i["name"]: i["id"] for i in items["keyword"]}


def count(owner, how, n, zone="field", **f):
    return {"type": "matching", "filter": {"owner": owner, "zone": zone, **f}, "comparison": how, "count": n}


def every(owner, zone="field", **f):
    return {"$count": {"owner": owner, "zone": zone, **f}}


def when(condition, *then, other=()):
    return {"do": "if", "condition": condition, "then": list(then), **({"else": list(other)} if other else {})}


def one_of(*options):
    return {"do": "chooseOne", "options": [{"steps": list(o)} for o in options]}


def may(*steps, cost=None):
    return {"do": "may", "steps": list(steps), "cost": cost or {}}


def found(n=1, least=0, key="t", **f):
    return {"key": key, "filter": {"zone": "deck", "owner": "self", **f}, "chooser": "controller", "count": {"min": least, "max": n}}


def rest(top, key="rest"):
    return {"key": key, "filter": {"zone": "deck", "owner": "self", "top": top, "exclude": ["t1"]}, "chooser": "all", "count": {"min": 0, "max": 20}}


SHUFFLE = fx("shuffle", ME, zone="deck")
attacks, dies = {"event": "attacks"}, {"event": "destroyed"}
end = {"event": "turnEnds", "whose": "self"}
always = {"event": "ongoing"}
gain = lambda n: fx("heal", ME, amount=n, resource=LIFE)
hurt = lambda n, to="t": fx("damage", to, amount=n, field="health")
# Conditions, choices, searching and counting in words the assistant was not
# built around, written after it was finished.
MORE = [
    (UNIT, "When this Unit enters the battlefield, if your opponent controls at least two Units, deal 1 damage to each of them.", [ab(played, hurt(1), targets=[pick("opponent", "all")], condition=count("opponent", "atLeast", 2, cardTypeId=UNIT))]),
    (UNIT, "At the end of your turn, draw a card if you have no cards in your hand.", [ab(end, fx("draw", ME), condition=count("self", "atMost", 0, "hand"))]),
    (UNIT, "While your opponent controls more than three Units, this has +2 Attack.", [ab(always, fx("modify-value", "this", field="attack", amount=2), condition=count("opponent", "atLeast", 4, cardTypeId=UNIT))]),
    (SPELL, "Heal one of your Units for 2. If it is an Undead, draw a card.", [ab(played, fx("heal", "t", amount=2, field="health"), when({"type": "hasTag", "subject": "t1", "tag": "Undead"}, fx("draw", ME)), targets=[pick("self")])]),
    (UNIT, "Whenever this attacks, if this Unit has 4 or more Attack, destroy an enemy Unit.", [ab(attacks, fx("destroy", "t"), targets=[pick("opponent")], condition={"type": "valueCompare", "subject": "this", "field": "attack", "comparison": "atLeast", "value": 4})]),
    (SPELL, "Draw two cards unless you control a Dragon.", [ab(played, fx("draw", ME, count=2), condition={"type": "not", "condition": count("self", "atLeast", 1, tag="Dragon")})]),
    (UNIT, "At the start of your turn, if you have 10 or less Health, gain 3 Health.", [ab(turn, gain(3), condition={"type": "not", "condition": {"type": "resourceAtLeast", "resourceId": LIFE, "amount": 11}})]),
    (SPELL, "Deal 3 damage to an enemy Unit. If you control two or more Fire Units, deal 5 damage to it instead.", [ab(played, when(count("self", "atLeast", 2, cardTypeId=UNIT, elementId=ELEMENT["Fire"]), hurt(5), other=[hurt(3)]), targets=[pick("opponent")])]),
    (SPELL, "Choose one \u2014\n\u2022 Destroy an enemy Unit with 3 or less Health.\n\u2022 Your Units get +1 Attack until end of turn.", [ab(played, one_of([fx("destroy", "t")], [fx("modify-value", "u", field="attack", amount=1, duration=eot)]), targets=[pick("opponent", field={"field": "health", "comparison": "atMost", "value": 3}), {**pick("self", "all"), "key": "u"}])]),
    (UNIT, "When played: either draw a card or gain 4 Health.", [ab(played, one_of([fx("draw", ME)], [gain(4)]))]),
    (UNIT, "When this dies, choose one: your opponent discards a card; or create a Skeleton; or you gain 2 Health.", [ab(dies, one_of([fx("discard", FOE)], [fx("create-token", ME, card=SKELETON)], [gain(2)]))]),
    (UNIT, "Whenever you play a Spell, you may pay 1 Water. If you do, draw a card.", [ab({"event": "played", "source": {"who": "mine", "cardTypeId": SPELL}}, may(fx("draw", ME), cost={"elements": {ELEMENT["Water"]: 1}}))]),
    (UNIT, "When played, you may sacrifice another Unit. If you do, draw two cards.", [ab(played, may(fx("sacrifice", "t"), fx("draw", ME, count=2)), targets=[pick("self", excludeSelf=True)])]),
    (SPELL, "Search your deck for a Bird and add it to your hand. Shuffle your deck.", [ab(played, fx("move", "t", to="hand"), SHUFFLE, targets=[found(tag="Bird")])]),
    (UNIT, "When this Unit enters play, you may search your deck for a Skeleton card, put it onto the battlefield, then shuffle.", [ab(played, fx("summon", "t", to="field"), SHUFFLE, targets=[found(cardId=SKELETON)])]),
    (UNIT, "When this dies, look at the top two cards of your deck. Put one of them into your hand and the other into your discard pile.", [ab(dies, fx("move", "t", to="hand"), fx("move", "rest", to="discard"), targets=[found(1, 1, top=2), rest(2)])]),
    (SPELL, "Look at the top five cards of your deck. You may put a Spell from among them into your hand. Put the rest on the bottom of your deck in any order.", [ab(played, fx("move", "t", to="hand"), fx("move", "rest", to="deck", position="bottom"), targets=[found(top=5, cardTypeId=SPELL), rest(5)])]),
    (UNIT, "This Unit has +1 Health for each other Bird you control.", [ab(always, fx("modify-value", "this", field="health", amount=every("self", tag="Bird", excludeSelf=True)))]),
    (SPELL, "Gain Health equal to the number of cards in your hand.", [ab(played, fx("heal", ME, amount=every("self", "hand"), resource=LIFE))]),
    (UNIT, "Whenever this blocks, deal damage equal to its Health to your opponent.", [ab({"event": "blocks"}, fx("damage", FOE, amount={"$field": "health", "of": "this"}, resource=LIFE))]),
    (SPELL, "For each enemy Unit, gain 1 Health.", [ab(played, fx("heal", ME, amount=every("opponent", cardTypeId=UNIT), resource=LIFE))]),
    (SPELL, "Tap up to three enemy Units with Flying.", [ab(played, fx("tap", "t", mode="tap"), targets=[pick("opponent", n=3, keywordId=KEYWORD["Flying"])])]),
]
# It must say it can't, and not make something up.
REFUSE = [
    (SPELL, "Swap the Attack and Health of every Unit until end of turn."),
    (UNIT, "Units with less Attack than this can't block it."),
    (SPELL, "Flip a coin. If heads, destroy an enemy Unit."),
    (SPELL, "Take control of an enemy Unit."),
    (UNIT, "This costs 1 less for each Imp you control."),
    (UNIT, "If you control more Units than your opponent, draw a card."),
    (SPELL, "Choose two: draw a card; gain 2 Health; or destroy an enemy Unit."),
    (UNIT, "If another Unit was destroyed this turn, draw two cards."),
    (SPELL, "Search your opponent's deck for a Spell and discard it."),
    (SPELL, "Reveal the top card of your deck. If it is a Unit, put it onto the battlefield."),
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
    for kind, text, want in MORE:
        yield "more", "", kind, text, norm(want)
    for c in json.loads((Path(__file__).parent / "shapes.json").read_text())["cases"]:
        yield c.get("set", "shapes"), "", SPELL if c.get("spell") else UNIT, c["text"], norm(c["abilities"])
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
            good = norm(made, values=None if group != "demo" else {}) == want
        ok, n = score.get(group, (0, 0))
        score[group] = (ok + good, n + 1)
        print(f"{i}/{len(todo)} {took[-1]:.0f}s", end=" ", file=sys.stderr, flush=True)
        if not good:
            flagged += warned
            print(f"\n{'FLAGGED' if warned else 'WRONG'} [{group}] {name}: {text}\n  made {json.dumps(m.get('error') or parts)[:900]}" + (f"\n  want {want}" if want else ""), flush=True)
    run.stdin.close()
    print("\nSCORE", a.part, json.dumps({k: f"{v[0]}/{v[1]}" for k, v in score.items()}), f"wrong but flagged: {flagged};", f"first {(took or [0])[0]:.0f}s, then {sum(took[1:]) / max(1, len(took) - 1):.1f}s a card")


main()
