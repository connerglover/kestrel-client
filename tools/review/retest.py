"""Per-persona comparison of a frozen change list with the previous published verdict."""
import json

import rubric

FIELDS = ("composition", "type", "imagery", "identity", "states", "ease", "navigation",
          "feedback", "customization", "efficiency", "precision", "recovery", "readability")
LABELS = (*rubric.VISUAL, *rubric.CRITERIA[1:])
MATCHES = ("stronger", "comparable", "weaker", "uncertain")
PROMPTS = {
    "basic": "Would a first-time player know what to choose and how to undo a mistake?",
    "advanced": "How much work does repeating the task take? Check whether your choices survive a round trip.",
    "expert": "Compare precise control, keyboard focus and recovery of the exact prior state.",
}


def benchmark(role, client, field, match, note, changes=None):
    check(field in FIELDS and match in MATCHES, "Give a tested --compare-on field and --match verdict.")
    if changes is not None:
        check(any(field in task["fields"] for task in changes.values()),
              "Compare a field covered by an assigned retest.")
    pos = FIELDS.index(field)
    index = max(0, pos - 4)  # All five facets share the overall visual reference.
    values = rubric.ESTIMATES[role][client]
    avg = rubric.public()["competitor"][role]
    return dict(client=client, score=rubric.score(role, values), average=avg["total"],
                field=field, match=match, note=text(note, 400), criterion=rubric.CRITERIA[index],
                estimate=values[index], mean=avg["values"][index])


def check(condition, message):
    if not condition:
        raise ValueError(message)


def text(value, limit=200):
    check(isinstance(value, str) and 12 <= len(value.strip()) <= limit
          and all(ord(c) >= 32 for c in value), f"Use a specific observation of 12 to {limit} characters.")
    return value.strip()


def history(path, role, surface, element):
    """An element may have old verdicts from earlier rubrics. Never convert them."""
    if not path.exists():
        return {}
    results = {}
    with path.open(encoding="utf8") as stream:
        for line in stream:
            if not line.strip():
                continue
            event = json.loads(line)
            if (event.get("role"), event.get("surface"), event.get("element"),
                    event.get("state"), event.get("rubric")) != (role, surface, element, "final", 4):
                continue
            ratings = event["ratings"]
            check(rubric.compose(event["visual"], ratings[1:]) == ratings
                  and rubric.score(role, ratings) == event["score"], "Invalid prior verdict.")
            results[event["revision"]] = event
    return results


def context(root, plan, role, surface, element, revision, against=None, *, writing=False):
    check(role in rubric.ESTIMATES and surface in ("html", "native"), "Unknown review track.")
    check(type(revision) is int and 1 <= revision <= 10000, "Invalid revision.")
    past = history(root / (role + ".jsonl"), role, surface, element)
    if writing:
        check(not past or max(past) < revision, "This reviewer has already finalized this or a newer revision.")
    past = {n: past[n] for n in sorted(past) if n < revision}
    base = past[max(past)] if past else None
    card = json.loads(plan.read_text("utf8")).get("reviewChanges", {}).get(f"{surface}/{element}/{revision}")
    scope = {}
    if base and card:
        check(card["from"] == base["revision"], "Change list points to an outdated verdict.")
        for key, change in card["changes"].items():
            check(key and change["fields"] and set(change["fields"]) <= set(FIELDS),
                  "Each change needs a valid list of affected fields.")
            scope[key] = dict(fields=change["fields"], task=text(change[role], 420))
    prior = base.get("comparison", {}).get("client") if base else None
    client = against or prior or "Lunar"
    check(client in rubric.ESTIMATES[role], "Unknown comparison client.")
    check(not prior or prior == client, "Keep the same client across follow-ups.")
    average = rubric.public()["competitor"][role]
    reference = rubric.ESTIMATES[role][client]
    return dict(role=role, surface=surface, element=element, revision=revision, client=client,
                client_score=rubric.score(role, reference), reference=reference, average=average,
                history={k: v["score"] for k, v in past.items()}, base=base, changes=scope)


def brief(ctx):
    old = ctx["base"]
    label = ctx["element"] or "original HUD"
    client = ctx["client"]
    avg = ctx["average"]
    yield f"{ctx['role'].title()} / {ctx['surface']} / {label} / round {ctx['revision']}"
    yield (f"Estimated references for this player across typical screens: {client} "
           f"{ctx['client_score']:.3f}/10, Competitor {avg['total']:.3f}/10 "
           "(Badlion, Lunar and Feather). These are estimates, not live measurements.")
    yield f"Before testing, picture the steps and result you would expect in {client}. " + PROMPTS[ctx["role"]]
    yield f"After testing, describe the expected {client} path, what you actually did in Kestrel and why the difference mattered to this player. Use uncertain if no fair analogy exists."
    yield "Use --compare-on FIELD --match stronger|comparable|weaker|uncertain --comparison 'Observation and expected difference'."
    yield "Reference estimates never set Kestrel scores. Only observed changes can move a rating."
    yield "100% means sufficient for this player. 80-89 means good with a specific compromise. A score above 89 needs direct stress evidence."
    assigned = {field for item in ctx["changes"].values() for field in item["fields"]}
    yield f"Criterion | Previous | Weight | {client} | Competitor | {'Retest only' if old else 'Comparison fields'}"
    for i, field in enumerate(rubric.CRITERIA):
        value = str(old["ratings"][i]) + "%" if old else "new"
        weight = rubric.WEIGHTS[ctx["role"]][i]
        keys = FIELDS[:5] if i == 0 else [FIELDS[i + 4]]
        scope = ", ".join(k for k in keys if not old or k in assigned) or "fixed"
        yield f"{field} | {value} | {weight}% | {ctx['reference'][i]}% | {avg['values'][i]}% | {scope}"
    if not old:
        yield "First comparable review. Establish a complete v4 baseline through hands-on use."
        return
    yield "Your score history: " + ", ".join(f"R{n} {v:.3f}" for n, v in ctx["history"].items())
    yield f"Previous R{old['revision']} {old['score']:.3f}/10 ({old.get('design') or 'recorded'})"
    yield "Your critique: " + old["note"]
    yield "Previous test: " + old["stress"]
    if old.get("comparison"):
        yield "Previous client comparison: " + old["comparison"]["note"]
        if "field" in old["comparison"]:
            ref = old["comparison"]
            yield f"Prior task judgment vs {client}: {ref['field']} / {ref['match']}"
    if old.get("retest"):
        yield "Previous issues: " + old["retest"]["prior"]
        for field, change in old["retest"]["updates"].items():
            yield f"{field} {change['before']}% -> {change['after']}%: {change['reason']}"
    for name, reason in zip(rubric.CRITERIA, old["reasons"]):
        yield f"- {name}: {reason}"
    yield "Previous visual facets: " + ", ".join(f"{k} {v}%" for k, v in zip(FIELDS, old["visual"]))
    if not ctx["changes"]:
        yield "No changes assigned. Preserve every score. The lead must record changes before a scored follow-up."
    for key, item in ctx["changes"].items():
        yield f"{key} [{', '.join(item['fields'])}] {item['task']}"
    yield "Retest assigned changes. Keep every other rating. Record unrelated findings separately."


def apply(ctx, base_revision, checks, adjustments, disposition, final):
    old, changes = ctx["base"], ctx["changes"]
    check(base_revision == old["revision"], "Read your brief and supply its previous revision with --base.")
    check(changes, "No reviewed change list for this screen and revision.")
    tested = {}
    for key, observation in checks or ():
        check(key in changes and key not in tested, "Unknown or repeated change ID.")
        tested[key] = text(observation, 400)
    check(tested and (not final or tested.keys() == changes.keys()), "Retest each assigned change before finalizing.")
    values = old["visual"] + old["ratings"][1:]
    reasons = old["reasons"].copy()
    updates = {}
    for key, field, percent, why in adjustments or ():
        check(key in tested and field in changes[key]["fields"], "Only the retested fields may change.")
        check(field not in updates, "Rate each field once.")
        pos = FIELDS.index(field)
        value = int(percent)
        check(str(value) == str(percent) and 0 <= value <= 100 and value != values[pos],
              "Supply a changed whole percentage from 0 to 100. Omit unchanged fields.")
        reason = text(why)
        updates[field] = dict(change=key, before=values[pos], after=value, reason=reason)
        values[pos] = value
        if pos >= 5:
            reasons[pos - 4] = reason
    visuals = [f for f in updates if FIELDS.index(f) < 5]
    if visuals:
        reasons[0] = "Retested " + ", ".join(visuals) + ". See each changed facet for its evidence."
    audit = dict(base=base_revision, previous=old["score"], tests=tested, updates=updates,
                 prior=text(disposition, 400) if final else None,
                 tasks={k: changes[k]["task"] for k in tested})
    return values[:5], values[5:], reasons, audit
