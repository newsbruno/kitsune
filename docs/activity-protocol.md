# The activity protocol

How a person follows agents in real time. It is deliberately small: one append-only table beside the world, written by the engine itself as a side effect of the ordinary verbs, so an agent cannot forget to report and does not need to learn anything new.

## The record

`activity(id, at, author, kind, space, text)` in the world file. Newest 2,000 lines are kept. It is not part of the world and not part of history: clearing it changes nothing.

| kind | Written when | Text |
|---|---|---|
| `intent` | an agent calls `presence NAME SPACE "..."` | the agent's own words for what it is about to do |
| `read` | any `discover`, `look` or `see` | "getting oriented", "reading plan", "checking how plan looks" |
| `built` | a batch is committed by anyone but the person | what changed, where, and the engine's time: `+24 objects in pulse · 2.7 ms` |
| `refused` | a batch is rejected | the rejection message and its location |
| `proposed` | a batch is held for approval | which proposal is waiting |
| `says` | an agent the window started writes a message | the message, taken from the agent's own event stream (Codex `--json`, Claude `stream-json`) |

Reads carry no author, so they are attributed to the most recently active agent. Repeats of the same line within four seconds are dropped.

## Reading it

- In the window: the **Live** panel at the lower left shows the newest lines with their age, and a header with totals for the last ten minutes (objects built, batches, engine time). Clicking a line goes to the space it happened in; **g** goes to the latest.
- When work is happening in a space other than the one on screen, a live miniature of that space appears at the lower right.
- From a terminal or another program: `./medium stream 30` returns the newest lines as JSON.

## What makes creation visible

1. **Presence** moves a named cursor to whatever the agent last touched, from its first read.
2. **Staged build-up**: when a batch adds objects, the window brings them in one after another in declaration order over at most two seconds, and the author's cursor moves to each as it appears. A batch of forty objects that the engine committed in three milliseconds is shown being drawn. This is presentation, not the engine's speed; the engine's real time is the figure in the stream.
3. **Small batches**: the agent guide tells agents to commit section by section and say what each batch is.
4. **Pulse and ripple** mark objects whose computed values changed.

## Limits

Nothing here is streamed over a socket; clients poll the file (the window does so eight times a second). An agent started outside the window is not tailed, so its `says` lines are missing unless it uses `presence`. The staged build-up applies to the space on screen; the miniature shows the committed state.

## One real run (2026-11-26, Codex, through `./medium ask`)

Request: a tip calculator in a new space, with a way in from the Observatory. 115 seconds from start to finish.

| Time | Kind | Line |
|---:|---|---|
| 4.0 s | says | I’ll build the tip calculator in a new space and add a link from the Observatory. |
| 4.8 s | intent | Building a tip calculator and an Observatory entrance |
| 4.9–21 s | read | getting oriented; reading workshop; reading origin |
| 47.8 s | built | +3 objects in tip · 2.1 ms |
| 47.9 s | built | +6 objects, 26 changed in origin · 4.6 ms (the portal, and room made in the grid) |
| 66.2 s | built | +43 objects in tip · 2.6 ms (the three controls) |
| 97.0 s | built | +33 objects, 11 changed in tip · 2.1 ms (tip, total, per person) |
| 97.1 s | read | checking how tip looks; checking how origin looks |
| 115 s | built | 3 clicks, then 3 changed twice: it tested its own sliders and put the example back |

What this shows. The agent announced itself within five seconds, added the way in before filling the space, built in four visible batches and narrated each one, as the guide asks. The engine spent about 17 ms in total across nine commits; the other 115 seconds were the model thinking. The longest silence was 27 seconds, between its last read and its first batch: the stream shows that nothing is happening then, but cannot make it shorter.
