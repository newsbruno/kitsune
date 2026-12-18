# Agency system: how complete is one prompt?

One request (`brief.txt`, 30 separate requirements, `evals/checklists/agency.txt`), one run per target,
graded by using each result on 7 December 2026. Model: Codex `gpt-6-astra`, list prices.

| | Requirements working | Seconds | Cost | Peak memory |
|---|---:|---:|---:|---:|
| Plain HTML, one file | 30 / 30 | 722 | $3.06 | 698 MB |
| Engine, chain as it was (`agency-2026-12-07`) | about 25 / 30 | 404 | $3.96 | 2,328 MB |
| Engine, chain fixed (`agency-2026-12-07b`) | 29 / 30 as built, 30 / 30 with the window fix | 673 | $4.21 | 2,291 MB |

## What went wrong in the first engine build

- One part (the task list and time log of a project) was left empty. Its builder named a neighbour's
  states by guessing, was refused three times, and the region was given up.
- The critic then tried to write that whole part itself and ran out of its 75 seconds, so nothing was
  checked or fixed. Missing: tasks listed per project (8), add a task (9), filter by owner (11), log
  hours (13), and tick done only from the dashboard (10).

## What changed in the engine

- A builder whose program names something that does not exist is shown the real state ids.
- A region left unbuilt gets a second builder after the others finish, with what they built in view.
- The critic checks the request need by need, repairs small things, and lists what is missing; builders
  (one per part) add those. The critic has 135 s when there is a checklist.
- A builder stopped while still writing is asked for a compact program instead of the same one again.
- In the window, a search bar that is a button and an input now takes typing on the first click.

## The rebuilt engine app, item by item

Clicked through in the real window (scripted): add a task, tick it done, filter by owner, log hours (the
project's hours and cost follow), mark a project done, create an invoice from unbilled hours (those hours
become billed, unbilled drops to $0), the invoice's Mark sent control, the dashboard following each change,
overdue and over-budget marks, the three nearest deadlines, search, and everything still there on reopening.

Seen on screen and passed by the engine's behaviour audit (65 controls, none dead) but not clicked by hand:
the add-client form (2), the client status selector (3), add project (5).

As built, the global search opened its panel but did not take typing (27): that was the window's fault, not
the app's, and is fixed in the viewer without touching the app.

## Honest reading

- HTML delivered everything in one prompt and looks more polished (richer dashboard, a budget ring, a
  team page nobody asked for). The engine now also delivers everything, but not faster or cheaper on this
  brief: 673 s against 722 s, $4.21 against $3.06.
- The engine's time went to one region whose builder ran out of time three times (300 s). The compact-retry
  change targets that and has not been measured yet.
- One run each. Differences of a requirement or two, or a minute, are within what a second run could change.

## A second app on the first one's records

In the same world, one more request ("a weekly timesheet for my team; it uses the projects, team and time
entries my agency system already has") built `weekly_timesheet` in 146 s with 7 model calls
(`second-app/`). `./medium records` then lists `projects`, `team` and `time_entries` as used by both apps.
The timesheet opened showing the 3 hours logged in the agency system minutes before; nothing was copied.
