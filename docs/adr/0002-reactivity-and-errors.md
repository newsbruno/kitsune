# ADR 0002 — Reactivity: topological order with a reverse index; faults are values; cycles are rejected statically

Status: accepted, 2026-11-25. Evidence: `experiments/b_reactive/` (`out/results.jsonl`).

## Question

When a field changes, how do dependents update, what happens on a cycle, and what happens when an expression faults at run time?

## Candidates

- **Full pass**: re-evaluate every field in dependency order (the Python prototype does a memoised version of this on every read).
- **Incremental**: keep a reverse-dependency index; re-evaluate only reachable dependents in rank order, and stop along any branch whose value did not change.

## Results (release build, ms per update, mean of 20)

| Scenario | Fields | Full pass | Incremental | Fields recomputed |
|---|---:|---:|---:|---:|
| One parameter drives everything (Orbit) | 1,000 | 0.029 | 0.088 | 1,000 |
| | 10,000 | 0.27 | 0.86 | 10,000 |
| | 100,000 | 1.82 | 7.37 | 100,000 |
| Small independent models (a finance panel in a big world) | 1,000 | 0.011 | 0.0004 | 3 |
| | 10,000 | 0.072 | 0.0001 | 3 |
| | 100,000 | 0.62 | 0.0002 | 3 |
| Dependency chain as deep as the world | 100,000 | 0.64 | 2.40 | 100,000 |

Building the index from scratch: 4–11 ms per 100,000 fields. The two strategies were asserted to produce identical values in every run.

Python prototype on the same shapes: 27.5 ms for 4,000 fan-out fields and 14.5 ms for 4,000 sparse fields, about 7 µs per field against roughly 0.02 µs here.

## Reading

- Evaluation cost is not the bottleneck at any size the renderer can show. A full pass over 100,000 fields is under 2 ms.
- Incremental wins by three orders of magnitude when an edit is local, and loses by 3–4× when everything changes, because of queue bookkeeping.
- The index is needed regardless of speed: it gives cycle reports, "what depends on this" for the inspector and for agents, and the exact set of changed entities for repainting and for incremental observations.

## Decision

1. The kernel keeps a dependency graph with a topological rank and a reverse index, maintained on each commit.
2. Propagation is incremental with value cutoff; if the dirty set passes a quarter of all fields it switches to a full pass. Both paths exist and are cross-checked in tests.
3. **Cycles are static errors.** A commit that creates one is rejected and the error names the fields in the cycle.
4. **Run-time faults are values.** Division by zero and similar produce an error value on that field, which flows to its dependents and nowhere else, is shown at the entity, and heals as soon as an input is corrected. A human dragging a slider can therefore never be refused, and never brick a world.
5. **`if` is lazy.** Only the selected branch is evaluated, so a guard works. Its dependencies are still recorded for both branches (conservative).
6. Results do not depend on declaration order.

All six behaviours are asserted at the end of the experiment binary.

## Not answered

Expressions here are small numeric trees. List-valued expressions (a path with 150 computed points) and text formatting cost more per field and are measured when the kernel implements them.
