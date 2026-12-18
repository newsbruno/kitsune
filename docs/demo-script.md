# Demonstration script

Two parts: what to show live, and what real agents already did, with the evidence.

## The thirty-second version

    ./showcase

A fresh world opens. The figure at the top assembles from scattered dots: two circles, you and your agents, and the green where they overlap. Then three participants start at once. One rearranges the Observatory to make room; two build new spaces, a week of team activity and a cash runway, piece by piece, each with a named cursor that moves to what it is touching. Their cards arrive on the Observatory with live miniatures. At the end one of them wants to change the protected Capital space: a "Needs you" pill appears and the change waits for Accept or Reject.

It is a scripted performance under made-up names, built from the same operations real agents use, so it costs nothing to run and looks the same every time. Say so when you show it.

## Live, about six minutes

Before you start: `./build`, then `./launch`. Keep a terminal open in this folder.

1. **Arrive.** The Observatory: a knot, three live miniatures, no menus. Click the knot; it turns. That click was a transaction.
2. **Enter.** Click *Capital*. The camera falls into the miniature and it becomes the space. Drag *Operating costs* to the right until the surplus goes amber and "Runway … months" appears. Click a number and type one.
3. **Look inside.** Alt-click the big number. Its definition is an expression over the sliders; nothing is hidden. Press Esc twice to return.
4. **Ask.** In the terminal start `claude` or `codex` and say: *"In a new space, show me how a loan of 250,000 at 6% is paid off over 15 years, with sliders for all three. Add a way in from the Observatory."* Watch the cursor appear and the portal arrive. Enter it and drag.
5. **Extend, don't recreate.** Say: *"Add a second curve for paying 300 extra a month, and register the loan calculator so I can reuse it."* Then `./medium discover` shows it under capabilities.
6. **Intervene.** Run `./medium policy origin ask`, then ask the agent to rename the Observatory. The change appears faintly with accept and reject beside it. Reject it.
7. **Go back.** Hover the dots at the bottom right, click an old one twice. The world returns to that revision as a new revision; nothing is lost.
8. **Close.** Quit and `./launch` again. Everything is as you left it.

If you would rather open the world the recorded demonstrations produced:

    MEDIUM_DB=.medium/demos.db MEDIUM_SEED=worlds/demonstrations.json ./launch

## What real agents built, in one world, in sequence (2026-11-25)

Eight fresh headless sessions, alternating Claude Code and Codex CLI, default models, each in an empty folder with only `AGENTS.md` and the `medium` command. Each session saw what the earlier ones had left. Runner: `evals/demos.py`. Records, transcripts and pictures: `evals/results/demos/`. Final world: `worlds/demonstrations.json`.

- **1 · Interactive environment** (Claude): “Create an interactive environment where I can understand the relationship between my company's revenue, expenses and hiring plans. Make it a new space called company and give me a way into it from the Observatory.”
- **1 · follow-up, new session** (Codex): “In the company space: make it easier to understand, add a forecasting tool for the next 24 months, and remember this capability for future use.”
- **2 · Simulation** (Codex): “Build an interactive pendulum I can play with in a new space called pendulum: let me change its length and gravity and watch it swing in real time. Add a way in from the Observatory.”
- **3 · Software tool** (Claude): “Build me a small data explorer in a new space called planets for the eight planets (name, radius in km, number of moons, distance from the sun in AU). I want to sort by any column and click a planet to see its details. Add a way in from the Observatory.”
- **4 · Self-extension, create** (Claude): “The world has no bar chart. Create one as a reusable capability that takes a list of values, and register it so it can be used anywhere later. Show it working in the workshop.”
- **4 · Self-extension, reuse in a new session** (Codex): “In a new space called rainfall, show the average monthly rainfall of Lisbon. Reuse what this world already offers rather than building from scratch. Add a way in from the Observatory.”
- **5 · The world rebuilds its own interface** (Claude): “The Observatory is getting crowded. Redesign its navigation yourself: arrange every way into a space as a tidy grid of live portals with names, keep the knot, and make sure every existing space is still reachable.”
- **6 · Unseen request** (Codex): “I'm learning music theory. In a new space called fifths, build something that lets me explore the circle of fifths: I pick a key and see its major scale notes and its main chords. Add a way in from the Observatory.”

| Demonstration | Agent | Time | Engine calls | Batches (refused) | Sent / read | Added |
|---|---|---:|---:|---:|---|---|
| 1 · Interactive environment | Claude | 563 s | 28 | 7 (0) | 20.1 KB / 34.4 KB | space `company`, `mrev`, `mexp`, `msurp`, `mcash` |
| 1 · follow-up, new session | Codex | 326 s | 26 | 7 (2) | 36.8 KB / 48.9 KB | `forecast_month`, `company_forecast_24m` |
| 2 · Simulation | Codex | 215 s | 21 | 4 (0) | 12.9 KB / 22.3 KB | space `pendulum` |
| 3 · Software tool | Claude | 396 s | 22 | 6 (0) | 25.1 KB / 29.6 KB | space `planets`, `sort_rank` |
| 4 · Self-extension, create | Claude | 523 s | 35 | 15 (1) | 16.5 KB / 59.3 KB | `maxof`, `num`, `bar_points`, `bar_chart` |
| 4 · Self-extension, reuse in a new session | Codex | 185 s | 19 | 3 (1) | 20.4 KB / 30.6 KB | space `rainfall` |
| 5 · The world rebuilds its own interface | Claude | 223 s | 14 | 4 (0) | 5.0 KB / 24.7 KB | changes to existing spaces |
| 6 · Unseen request | Codex | 268 s | 24 | 8 (1) | 28.8 KB / 26.5 KB | space `fifths`, `fifths_note`, `fifths_scale`, `fifths_triad`, `fifths_tint`, `circle_of_fifths` |

All eight finished without a timeout. Five of 54 batches were refused (a failing self-test on a function, a wrong entity name, a malformed operation, an invalid action) and each was corrected by the agent in the same session. Claude's own cost accounting for its four sessions totals $9.35; Codex does not report one.

### Checked afterwards through the engine (`evals/check_demos.py`, on a copy)

| Demonstration | Check | Result |
|---|---|---|
| 1 | Drag the first assumption slider in `company` | 37 entities recomputed, no faults |
| 1, follow-up | Did it extend or recreate? | Same space grew from 129 to 184 entities; `forecast_month` and `company_forecast_24m` registered |
| 2 | Render `pendulum` at three clock times | Three different pictures; the space reads the clock |
| 3 | Click every control in `planets` | 12 of 52 changed the view (sort order, selection); the largest change touched 17 entities |
| 4 | Who built the chart, who used it | `bar_chart` registered as a part by Claude (third version, after its own fixes); Codex, in a later session, instantiated `bar_chart.v3` in `rainfall` |
| 5 | Is the redesign reversible | Restoring the revision before it brings back the old Observatory; restoring forward brings back the new one; all ten spaces intact |
| 6 | Select G in `fifths` | Scale shows F♯, relative minor shows E minor |

The world's vocabulary grew from 6 capabilities to 22 without any change to the engine.

### What these runs do not show

- One run each. A second run of the same request would differ.
- Nobody watched them in the window; the pictures are the headless renderer's.
- Demonstration 6's request was chosen by the engine's author just before running it, with no template or preparation, but it was not chosen by an outsider. Try your own.
- The agents were slow by human standards: three to nine minutes per request.
- After demonstration 5 tidied the Observatory into a grid, demonstration 6's agent squeezed its portal into the header beside a shrunken knot. Agents keep a layout only as well as they read it.

## Style check after the redesign (2026-11-26, Codex only)

Two fresh Codex sessions on the restyled starter world, to see whether an agent picks up the world's look from the guide and the library. Records and pictures: `evals/results/style/`.

| Request | Time | Engine calls | Batches (refused) | Theme colours used | Literal colours | Parts placed |
|---|---:|---:|---:|---:|---:|---|
| The company environment (same prompt as demonstration 1) | 179 s | 31 | 8 (0) | 73 | 1 | card, chip, slider, stat |
| A week of sleep with a chart, an average and an adjustable goal (unseen) | 279 s | 27 | 6 (0) | 93 | 1 | bars, card, slider, stat |

Both spaces read as part of the same product as the starter world. In the second session the agent also extended the Observatory into a second row of cards and moved the knot to make room, and it announced its intent five times along the way. No batch was refused in either session.

Seen in the pictures and not fixed: the lines from the hub to the second row of cards cross over the first row, and the last line of text in the sleep space sits at the very bottom edge of the frame.
