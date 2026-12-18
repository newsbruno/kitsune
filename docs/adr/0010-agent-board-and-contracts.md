# ADR 0010 — Agents coordinate through typed records and contracts, not prose

Status: accepted, 2026-11-26. Evidence: `crates/store/tests/approval.rs` (the board test), the contract case in `spec/conformance/06_v2_structure.json`, and the two-agent run in `evals/results/team/`.

## The owner's idea

When several agents build one system, they should not coordinate in natural language. They should use something closer to what machines handle, and the engine should judge right and wrong directly. The owner pointed at TypeSafe's Jev, a "System One" model that answers questions with typed decisions over predefined options instead of generating text.

## What is and is not possible

A non-text channel between Codex and Claude is not possible: they are closed models from different vendors, with no shared internal representation, and both only accept and produce tokens. What is possible is to make every message typed, tiny and anchored to the shared world, and to let the engine decide right and wrong deterministically. That is the part of Jev's idea this engine can use without depending on any outside service.

## Decisions

1. **Contracts in the kernel.** A state may declare a `shape`. The engine checks it on every change with a yes or no, names the exact position that fails, and refuses any batch that would break a shape that was intact. Two agents can then build the half that provides data and the half that uses it without either being able to break the other.
2. **A board beside the world.** Four verbs, each about a subject in the world (`space` or `space/entity`):
   - `claim`: the engine refuses other agents' batches that touch the claimed space or group. The person and granted data are never held back.
   - `release`: gives a claim back.
   - `need`: names an entity and the shape its value must have. The engine marks it met at the moment the world satisfies it, without asking anyone.
   - `done`: says a part is finished.
3. **Compact by construction.** The board is read as `[id, verb, author, subject, status, shape?]`. A need is typically under 150 bytes, where the same request in prose would be a paragraph that the other agent then has to interpret.
4. **Visible to the person.** Claims are drawn as dashed outlines in the owner's colour with a name tag. Board events go into the Live stream: need, met, claim, done.

## Not done here

- A Jev-style fast model inside the world, for typed decisions such as "is this ticket urgent?" or batches of yes/no quality checks. Using TypeSafe's API would send world content off the machine and needs an account; that is the owner's call.
- Selecting and parameterising registered capabilities as typed choices, instead of writing spaces from scratch: the larger speed-up suggested by the measurement that the engine spends milliseconds per build and the models spend minutes.

## First real run (2026-11-26): Codex and Claude build one CRM at the same time

Runner: `evals/team.py`. Records: `evals/results/team/crm-1/` (board, full activity stream, final world, pictures). One run.

Both agents got the same request and the same guide. Codex owned data and logic, Claude owned screens, and they were told to coordinate only through the board. They started within a second of each other in the same folder and world.

| | Codex | Claude |
|---|---|---|
| Finished after | 433 s | 865 s |
| Batches committed | 9 | 12 |
| Claims (all released at the end) | 2 | 6 |
| Needs posted | 3 (to itself) | 17 |
| Refused batches | 0 | 0 |

What happened, from the stream:

- **0–53 s.** Codex claimed `crm/data` and `crm/metrics`, created the space and page, and built customers, deals and tickets, each with a shape.
- **57–72 s.** Claude claimed five groups and the Observatory card, then posted 14 needs in about 15 seconds. These were its own shapes for the three datasets, which differed from Codex's (different field names and lower-case stage names), plus nine metrics.
- **135 s.** Codex **reshaped its data to Claude's contracts** in one batch, and the engine marked nine needs met at the same instant. The remaining needs were met at 190 s and 204 s.
- **214–841 s.** Claude built the screens against data that was now guaranteed to have the shape it asked for. 19 of 20 needs were met. The one left open was Codex using a need as a "tell me when you're done" signal, which is not what needs are for.

The result: one space of 122 entities with 35 shaped states and 30 layout groups. It has four headline figures, a four-stage pipeline with deals under each stage, a filterable support-ticket table and an accounts list, and `audit` reports no problems. No prose was exchanged between the agents; every message was a typed record.

What this does not show: one run, so nothing about reliability. The claims never collided, because the roles were split in the prompt; the refusal path was exercised only in the test suite. Claude also re-posted two needs that were already met.
