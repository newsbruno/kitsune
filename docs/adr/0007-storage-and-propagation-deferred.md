# ADR 0007 — Keep whole-world documents and full passes for now

Status: accepted, 2026-11-26. Evidence: measured with the release binary on the development computer, 40 repetitions each, one process per call.

## Question

The limitations list has carried two robustness items since the first kernel: store one document per space instead of rewriting the world on every commit, and propagate changes incrementally inside a space (ADR 0002). Are they needed yet?

## Measurement

| World | Size | Entities | Commit | Outline read | Process start (included in both) |
|---|---:|---:|---:|---:|---:|
| Starter | 77 KB | 357 in 5 spaces | 6.0 ms | 4.6 ms | 2.4 ms |
| After eight agent sessions | 230 KB | 748 in 10 spaces | 8.7 ms | 5.5 ms | 2.4 ms |

The database grew by about 4.6 KB per commit on the starter world and 10.7 KB on the larger one (operation log plus the rewritten head).

## Decision

Neither change is made now. A commit costs under 9 ms on the largest world real agents have produced, which is far below anything a person or an agent can notice, and both changes would touch the storage format and the validation path that the conformance suite currently pins down.

Revisit when a commit on a real world passes 50 ms, or when a world passes about 5 MB. The cheapest first step at that point is per-space head rows; incremental propagation comes after.

## Not measured

Worlds larger than 230 KB. Many clients committing at once. Linux and Windows, which have not been run at all: there is no machine here to run them on, and that remains an open item rather than a decision.
