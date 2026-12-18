# Quality benchmark

Six reference interfaces, each built by Codex alone from one paragraph, each on its own fresh world: a product dashboard, a data table, a kanban board, a month calendar, a settings screen and a pipeline diagram. The same six requests are run after each engine milestone. Harness: `evals/quality.py`. Pictures, worlds and agent logs: `evals/results/quality/<label>/`.

What is compared is the pictures. The numbers below are context.

## Before and after layout, repetition and graphics (2026-11-26)

"Before" is the engine as it stood before ADR 0008: absolute coordinates, one entity per thing. "After" adds layout groups with real text measurement, repeated groups over data, and gradients, shadows and smooth curves. Both runs used frozen copies of the binary and starter world. One run per cell.

| Interface | | Time | Stored entities | Size | Layout groups | Templates | Output tokens |
|---|---|---:|---:|---:|---:|---:|---:|
| Dashboard | before | 237 s | 172 | 22.7 KB | 0 | 0 | 14,142 |
| | after | 184 s | 68 | 10.4 KB | 24 | 5 | 10,307 |
| Data table | before | 432 s | 270 | 44.4 KB | 0 | 0 | 26,444 |
| | after | 183 s | 46 | 9.3 KB | 15 | 3 | 10,756 |
| Kanban | before | 329 s | 323 | 53.7 KB | 0 | 0 | 18,842 |
| | after | 257 s | 64 | 10.8 KB | 21 | 4 | 14,136 |
| Calendar | before | 335 s | 172 | 26.7 KB | 0 | 0 | 20,145 |
| | after | 235 s | 56 | 10.0 KB | 24 | 5 | 14,247 |
| Settings | before | 392 s | 118 | 23.9 KB | 0 | 0 | 22,612 |
| | after | 301 s | 83 | 14.7 KB | 32 | 4 | 16,086 |
| Pipeline | before | 249 s | 166 | 29.2 KB | 0 | 0 | 13,507 |
| | after | 292 s | 74 | 13.0 KB | 22 | 6 | 16,554 |
| **All six** | before | 1,974 s | 1,221 | | | | 115,692 |
| | after | 1,453 s | 391 | | | | 82,086 |

All twelve runs produced their space without a timeout. Across the six, the new engine took 26% less time, stored 68% fewer entities and used 29% fewer output tokens. The pipeline diagram is the exception on time and tokens: it took longer on the new engine. `audit` reports no problems on the three "after" spaces it was run on (calendar, settings, pipeline).

## Reading the pictures

- **The agent adopted the new vocabulary at once**, from the guide alone: every "after" space is built from layout groups and templates, none from hand-placed coordinates.
- **Table.** Before: a credible table, already sortable and filterable, built from 270 separate entities. After: the same function from 46, and visibly richer for it: per-team counts in the filter, initials beside each name, coloured team tags, a selected-row treatment. The work the agent no longer spent placing 12 rows by hand went into the design.
- **Kanban.** After: four columns of cards with ticket ids, priority tags, owner initials, per-column counts, a progress bar and an undo. It reads as a product screen.
- **Calendar.** After: a month grid with weekday headers, events coloured by category on their days, today marked, and a side panel with the selected day's events and times.
- **Pipeline.** After: eight stage nodes in four labelled columns joined by labelled arrows, headline metrics, and a detail panel for the selected stage with a small throughput chart.
- **Dashboard.** Before was already good. After is comparable in look, built from 40% of the entities in 78% of the time, and uses a smooth gradient area chart.

## What this does not show

- One run per cell: differences of tens of seconds are noise.
- The "before" engine was better than the author had claimed: Codex produced credible screens on it. The clearest gain is not that bad screens became good, but that the same or better screens cost a fifth of the entities and about half the time, and that the saved effort shows up as detail.
- Nobody has clicked through these in the window. Function was not checked here beyond the agent's own verification.
- The benchmark ran on the engine before the kit parts of step 5 (field, toggle, segmented, chart) existed.
