# Plan: the mirror

Written 2026-11-26. Status: a plan. Nothing in it is built unless the "Where we are" section says so.

## 1. The outcome

A person describes what they want. Agents build a real, usable application in the world, in view, and the person can keep shaping it by pointing at parts and saying what they should do. Parts of that application can themselves hand work to an AI harness (Codex, Claude, or another) while it runs. The engine sits between the two: it shows the person what the agents are doing and gives the agents an exact, fast surface to work on.

Three tests decide whether we got there. Each is a request typed into the window, with no hand-editing afterwards.

| Proof | Request | It passes when |
|---|---|---|
| A. App builder | "Build an app builder like Lovable" | Typing a prompt in the built app starts a real build in another space, and the preview region shows that space filling in live |
| B. Coding agent | "Build a coding agent for a folder I choose" | Sending a message runs a harness in that folder; its steps, file changes and final message stream into the conversation; Stop works |
| C. Chat workspace | "Build a team chat workspace" at the fidelity of the reference screenshots (sidebar with folders and chats, composer with a plus menu and model picker, side panel with tools) | Every visible control does something; sending a message gets a real reply; it fills the window at any size |

## 2. Where we are

Built and tested (commit `14e852e`):

- Kernel: entities with expression fields, layout groups (row, column, grid), repetition, behaviours (`action`, `drag`, `edit`, `tick`), contracts (`shape`), `show` for screens, `scroll` regions, list and text operators, `find`, conditional actions.
- Store: one SQLite file with the operation log, snapshots, presence, proposals, the board (claims are enforced), an activity table, file grants.
- `medium` CLI and MCP server; `crew` (typed plan, engine-made frame with exact region boxes, up to eight parallel builders, closing audit, optional fixer); `edit_target` routing.
- Viewer: winit and Vello, live stream panel, staged build-up, job pills with Stop, portals, wheel scrolling, click bubbling.
- Harness plumbing that the plan reuses: `extra::command(agent, prompt, log, schema)` starts `codex exec` or `claude -p`; `extra::tail_spoken` reads the harness's event stream; `extra::structured` reads a typed answer.

Measured on the app-builder request, Codex only: 163 s, 137 s, 113 s over three runs. Planning is about 40 s of that, each builder 25 to 40 s, the engine itself milliseconds.

### Progress, 2026-11-26

Phases 1 and 2 are built, as far as their command-line trials go:

- **Visible work.** A request creates its space and Observatory card within milliseconds, showing the request and a live clock while the planner works. Each region then shows a placeholder with its builder's latest step in plain words, until the region has content of its own.
- **Workers.** The worker kind, `run` and `stop`, member states, a background runner (`medium work`), Allow and Deny in the window, and live progress that is never written to history. Steps of a `do` in a click now run in order.
- **Proof A, headless with Codex.** "Build an app builder like Lovable" took 98 s with no layout problems, and the planner gave it a build worker. Pressing its Build app button built a separate class-booking app in 185 s, shown live in the preview. An answer worker appended a reply to a chat in 6 s.
- **Not yet done.** The window's Allow card has been drawn but not pressed by a person. The skeleton-first planner call is still to do. Folder mode and threads are phase 3.

### Progress, phase 3

- **Folder workers.** `mode: "folder"` runs the harness with its own tools in a folder the person allows. Each new folder asks again, and `/` or the home folder is refused. `thread: "keep"` resumes the same Codex or Claude session on every run. Steps name the files read and edited, and `id.files` lists changed files live.
- **Choosing a folder.** `["choose", "folder", state]` opens the system picker from the window.
- **Records from text answers.** A text answer aimed at a list of message records is placed into a record by the engine.
- **Proof B, headless with Codex.** A folder worker fixed a bug and ran the file to check in 15 s. A second message resumed the same session and remembered the first fix. Through the crew, "Build a coding agent…" produced Codebench in 107 s with no layout problems. Its Send button made Codex fix a bug, write tests and run them in 24 s, and the steps showed in the app's Activity panel. A rerun wired the folder picker; a follow-up message resumed the session, and the reply record carried its changed files.

### Progress, phase 4

- **Roles.** Parts can declare `role`; button, input, list, nav and menu are checked, and any other word is allowed. Actions and parts are described in plain words (`describe_action`, `describe_part`).
- **Behaviour audit.** `audit SPACE --behaviour` presses every control and types into every input on a copy of the world. Across three generated apps (56 controls) it found the two buttons that really fault, with no false alarms after two fixes. It is part of the crew's closing look, and the fixer gets its list.
- **Intent editing.** `intend SPACE ID "sentence"` answers with a typed decision, instant or worker, plus the operations; the engine checks them on a copy, presses the part, and holds the change as a proposal with a one-line note. On a to-do space, "remove all finished tasks" became a filter action in 7 s, and "write a one-line summary under the list" created a worker, a state and a text in 13 s; both worked when pressed. The inspector in the window now leads with what the part is and a "What should this do?" field.

### Progress, phase 5

- **Fill the window.** `["window", "w"]` and `["window", "h"]` read the viewer's window in space units (one unit per point, shrunk only below 900 × 540; 900 × 540 everywhere else). The layout audit checks a filling space at 900 × 540, 1280 × 800 and 1600 × 1000. The crew's root takes the window's size, and each region is pinned to `a + b × window`, measured from two layouts, so builders still get exact boxes. `see --window WxH` makes pictures at any size.
- **Icons.** Kind `icon`: 178 Lucide icons (ISC, 22 KB of path data, `crates/kernel/src/icons.txt`), validated by name and listed in `discover`.
- **Pointer states.** `["hover"]`, `["pressed"]` and `["focus"]` are true for the part named and every group around it, and for everything inside the control it belongs to. The viewer re-projects when they change; `see --hover ID` and `--focus ID` record them.
- **Popovers.** A group with `over` floats beside its anchor (`side`), is kept inside the window, takes no room where it is declared, is drawn and hit last, and closes on an outside click or Escape by setting the state its `show` reads.
- **Keys and typing.** `keys` on a part runs it from the keyboard. Tab moves between inputs. In-place editing has a caret (arrows, word and line jumps, Home and End) and multiple lines (Shift+Return). Clicking away keeps a field's text but does not run an edit behaviour.
- **Curves.** `smooth` paths were already cubic Béziers; icons use full SVG paths with arcs. Images followed after phase 6 (below).
- **Tests.** Kernel: fill at three sizes, hover reaching the whole control, popover placement and clamping, keys and icon validation, icon data. Viewer: caret editing.
- **Trials.** A hand-built chat app (sidebar, model menu, composer): 0 layout problems at three sizes, 0 behaviour problems, with pictures at rest, hovered, focused and with the menu open, plus a real-window self-check frame. A Codex crew built "a notes app: folders in a sidebar, a note list, and an editor with a formatting menu" in 99 s with 8 agents: 0 layout problems at three sizes, 39 controls with 0 not working, and on their own 29 icons, 29 hover states, 3 popovers and 4 shortcuts.
- **Not done.** A focus ring or keyboard pressing for controls without `keys`. Hover transitions. Text selection other than all of it. A person has not yet used any of this in the window.

### Progress, phase 6

- **One program per builder** (`crates/medium/src/deep.rs`). A builder runs no commands: it answers with its whole region as one batch of operations, under an output schema. The engine checks the batch on a copy in milliseconds:
  - every id carries the region's prefix;
  - everything sits inside the region;
  - the batch applies, nothing in it faults;
  - nothing in the region overlaps or leaves the window at 900 × 540, 1280 × 800 or 1600 × 1000.

  It commits at once, so regions fill in one by one. A refused program goes back once with the exact problems and the previous program. The engine mends what needs no model: it drops unknown fields, reads the first JSON value of an answer, and repairs one miscounted bracket near the parse error (6 of 8 recorded broken answers). Builders get the vocabulary that `discover` used to give: kinds, fields, operators, actions, parts and icons.
- **Splitting.** A builder may answer `split` with 2 to 4 parts. The engine makes the groups and placeholders, measures exact boxes and starts a builder for each part, to depth 3 and 16 builders per request. Splits happened in 2 of the last 5 runs.
- **Critic.** After the build pass, a critic gets a 1280 × 800 picture (attached as an image for Codex) and the audits, and answers with fixes. The engine keeps them only if they leave no more problems than before. It stops when the audits are clean and the critic is done, or after three rounds.
- **Free roles.** The planner's role is free words plus a typed `strip` flag (a bar with no panel that fits its height). The JEV typed choices stay where the options are fixed: build or split, row or column, strip or not.
- **Stalls.** Over 85 builders that answered, the slowest took 71 s. The builders that never answered had stopped writing within two seconds of starting. A builder is stopped at 100 s and started again, up to twice; a stall does not use up the repair round.
- **Passes, visible.** Three passes, not the five first planned: the frame (engine), building (one program per region, committed as each passes), and the critic. Structure, content and behaviour come in the same program. Each pass commits and is announced in the activity stream.
- **Proof C, five runs** of "Build a team chat workspace" on fresh worlds, Codex, final settings:

  | Run | Seconds | Plan | Build | Regions built | Repairs | Stalls | Problems before critic | After | Controls (not working) |
  |---|---:|---:|---:|---|---:|---:|---:|---:|---|
  | 1 | 167 | 41 | 107 | 5 of 5 | 2 | 0 | 0 | 0 | 37 (0) |
  | 2 | 264 | 44 | 198 | 5 of 5 | 2 | 1 | 0 | 0 | 30 (0) |
  | 3 | 260 | 46 | 193 | 6 of 6, 2 splits | 2 | 1 | 0 | 0 | 32 (0) |
  | 4 | 198 | 43 | 129 | 5 of 5 | 2 | 0 | 0 | 0 | 28 (0) |
  | 5 | 221 | 45 | 156 | 5 of 5 | 1 | 1 | 0 | 0 | 33 (0) |

  Median 221 s (plan 44 s, build 156 s). Layout problems were 0 at three sizes in every run. Earlier rounds with weaker settings: median 324 s with 2–3 unbuilt regions per run (missing operator list); 205 s with 0–2 unbuilt (240 s timeouts, no stall retry).
- **A real reply.** In one generated workspace, typing a message and pressing Ask AI appended the message. The answer worker, run by `medium work` with Codex, then appended a reply drawn from the channel's messages.
- **Not done, or not shown:**
  - The reference screenshots' folders, model picker, plus menu and tool side panel do not appear, because the plain request does not ask for them.
  - The audits cannot see an empty panel: one run shows an empty thread panel until a thread is opened, and the critic passed it.
  - The library that grows (promoting repeated parts to capabilities) is not built.
  - End-to-end speed has not been compared with the old step-by-step builders on the same request.
  - No person has used these apps in the window.

### Progress, images

- **Kind `image`.** A box (`x`, `y`, `w`, `h`, all required) showing a picture the person granted, named by `src`. `src` is an expression, so a repeated row shows each record's own picture. `fit` is `cover` (the default), `contain` or `fill`; `radius` clips the corners (half the size gives a circle); `opacity` applies. A name that is not granted draws a plain tile in the theme's line colour.
- **Grants.** `./medium grant NAME FILE` recognises picture files by extension. macOS's `sips` converts JPEG, HEIC, GIF, WebP and TIFF to PNG, at most 1600 pixels a side. The PNG is stored in the world database (table `picture`), so a world carries its pictures. `discover` and `ports` list them with their sizes. The planner and every crew builder are told which names exist and to use only those.
- **Drawing.** Each painter looks up pixels by name: the headless renderer through vello_cpu image paints, the window through vello image brushes. Both clip to the rounded box. Portal miniatures move pictures with their boxes (written, not yet seen in a picture). The window reloads pictures when a grant changes.
- **Tests.** Kernel: the box is required, `fit` is checked, `src` evaluates per repeated row. Render: the three fits place correctly; granted pixels draw (red and blue halves land on their sides); a missing name draws a tile. Store: a PNG grant is kept byte for byte, never poured into state, and revoked cleanly; a fake PNG is refused.
- **Trials.** A hand-built page showed the same result headless and in a real-window self-check frame: round avatars from a list, cover, contain, fill, 40 % opacity and a missing picture. Codex's crew then built "Build a team chat workspace" with four animal pictures granted, in 205 s: 6 of 6 regions, 0 problems, 0 layout problems, 37 controls with 0 not working. On their own the builders gave the members records a picture field and used it for message avatars, the people list and the workspace mark: 3 image entities, repeated per row.
- **Not done.** Agents cannot make or fetch pictures. A grant copies the file once and does not watch it. SVG export leaves images out. Nobody has used it in the window by hand.

### Proof C with the full reference description (2026-11-27)

One run, Codex, fresh world, four pictures granted. The request spelled out the reference: a sidebar with new chat, search, project folders that expand to their chats and recent chats; a conversation with bubbles and avatars; a composer with a plus menu (attach file, add photo, use a tool), a model picker of three models and send; a tools side panel that can be hidden; a real AI reply; filling the window.

- **Build.** 265 s (plan 55, build 166). 6 regions, 11 agents, 0 splits, 4 repairs, 0 stalls. The conversation region (`r_thread`) was refused twice and left unbuilt: `show` given an expression where a name belongs, then an action `copy` that does not exist. The critic saw the empty region in its picture and built it in its one round (12 operations). Final: 0 problems, 0 layout problems at three sizes, 42 controls with 0 not working.
- **Every part of the reference is present.** Folders with their chats, recent chats, search and new chat; message bubbles with the granted pictures as avatars; a plus menu with the three items, each opening its own popover; a model menu with Fast, Balanced and Reasoning, each a separate worker; a "Chat resources" panel with files, notes and a checklist, hidden by a Tools toggle.
- **A real reply.** Typing "Write a three-line launch announcement for December 10." and pressing Send appended the message. A runner started on its own, and the Balanced worker (Codex) appended a three-line announcement with the owl avatar 6.5 s later.
- **Problems seen:**
  - The layout audit counted an open popover overlapping the text beneath it as a problem. Fixed: texts are compared only with texts in the same layer (the page, or one popover).
  - The plus menu's background and shadow vanished where it covered the conversation. The cause was not its colour: a popover declared inside a scrolling group (the composer) was clipped to that group, while its items were not. Fixed: a popover floats free of any scrolling group around it (`scroller` returns none for it), with a render test that fails without the fix. Both menus now draw whole with no layout problems.
  - After sending, the active chat left the visible part of the recent list (its sort put it below the fold).
  - "You" and another member share an avatar.
- **Pass.** Every visible control does something by the behaviour audit, sending gets a real reply, and the space fills the window at three sizes. It passed only because the critic repaired a builder that failed; one run, so no rate.
- **Four more runs** (2026-11-28), same request, after the popover fixes. Run 1 is the one above.

  | Run | Seconds | Plan | Build | Regions built | Repairs | Stalls | Problems after | Controls (not working) | Reply shows in the open chat |
  |---|---:|---:|---:|---|---:|---:|---:|---|---|
  | 1 | 265 | 55 | 166 | 5 of 6, critic built the thread | 4 | 0 | 0 | 42 (0) | yes |
  | 2 | 470 | 59 | 362 | 6 of 8, 1 split | 5 | 3 | 0 | 40 (0) | no |
  | 3 | 281 | 64 | 173 | all | 3 | 0 | 0 | 58 (0) | yes |
  | 4 | 187 | 59 | 95 | all, 1 split | 3 | 0 | 0 | 50 (0) | yes |
  | 5 | 212 | 65 | 104 | 7 of 8, 1 split, critic built the thread | 3 | 0 | 0 | 47 (0) | no |

  Median 265 s (plan 59 s). Layout problems 0 at three sizes in every run. Every run has the folders, recent chats, a plus menu and three model choices (as separate workers in runs 1–3, as a preference passed to one worker in 4 and 5), and every reply came back from Codex in 6–7 s.
- **Why runs 2 and 5 fail: a `tick` used to copy state.** The composer kept its own "current chat" state and filled it from the selected chat with a `tick`. Ticks run only in the window's copy and are never stored, and a press is committed against the stored world, so Send filed the message and the reply under an empty chat id and neither appears. Stepping the ticks once from the command line makes both work, which shows the cause. The behaviour audit missed it because nothing faults. Engine fix to make: tell builders a tick is for simulation only, and refuse a program whose tick writes a state that an action reads.
- **Other faults seen:** run 4's tools panel starts closed, leaving its empty frame on screen until Tools is pressed; run 2 has no model menu (a control that cycles) and shows a builder's note to the person ("Runtime model binding unavailable here…").
- **Pass rate: 3 of 5** (runs 1, 3, 4), one of them only through the critic.

### Proof C after the fixes (2026-11-28)

Three engine changes came out of the five runs above, then nine more runs of the same request (Codex, fresh worlds, four pictures granted).

- **Ticks may not feed actions.** `check_region` refuses a builder's program when its tick sets a state that some action or edit behaviour reads, and the closing audit counts the same thing (`stale_ticks`), so the critic sees it. Builders are told a tick is for simulation only. No run since has used a tick.
- **Scroll from the end.** A group with `"scroll": "end"` opens at its newest content and returns there when its content grows; in the window the person's own scroll position is dropped when the content changes height. The planner marks such regions (`newest_last`), and so can a split part. In the last six runs the planner marked the conversation every time.
- **Workers cannot switch models.** The planner and builders are told a model picker is a choice of answer style (Quick, Balanced, Thorough) for one worker, passed in the prompt. Before this rule one run told its worker to "route to" an invented model and the reply was a routing error.
- **Also told to builders:** nothing on screen about the engine, workers or limits; a region that can be closed shows a compact closed state, never an empty panel.

| Run | Rules in force | Seconds | Regions built | Problems | Controls (not working) | Reply shows in the open chat |
|---|---|---:|---|---:|---|---|
| 1 | ticks | 265 | all | 0 | 60 (0) | yes, below the fold |
| 2 | ticks | 295 | all but one, critic built it | 0 | 53 (0) | yes; no model menu |
| 3 | ticks | 222 | all | 0 | 50 (0) | yes |
| 4 | + scroll end | 362 | all but one, critic built it | 1 | 40 (1) | yes |
| 5 | + scroll end | 379 | all | 0 | 62 (0) | yes, but the reply was a routing error |
| 6 | + scroll end | 195 | all | 0 | 47 (0) | yes |
| 7 | + model rule | 310 | all | 0 | 54 (0) | yes |
| 8 | + model rule | 458 | all | 0 | 52 (0) | yes |
| 9 | + model rule | 289 | all | 0 | 55 (0) | yes |

- **Result.** In all nine the sent message and a real Codex reply (6 to 7 s) land in the open conversation; none uses a tick. With every rule in force (runs 7 to 9) all three pass the proof's three conditions, with a plus menu, a three-way style menu and a tools panel each. Median over the nine: 295 s; layout problems 0 at three sizes in every run.
- **The window.** Run 3 was opened in the real window by the self-check and drew the same as the headless picture. Nobody has clicked through these apps in the window: computer control was off, so Send, the menus and the Allow card were pressed only through the engine.
- **Small faults still seen:** a new message without an avatar (runs 1 and 7); a draft left in the composer after sending (run 8); one resource preview that writes state nothing shows (run 4); build time varies from 195 to 458 s, mostly from stalled builders being restarted.

### Speed in the window (2026-11-28)

The person opened a generated chat workspace and found it laggy. `./medium bench SPACE [N] [CONTROL]` now measures the window's own work; on that workspace (415 projected entities):

| | Before | After |
|---|---:|---:|
| One projection, world unchanged (hover, focus, typing) | 37.7 ms | 2.7 ms |
| One projection right after a change | 38.7 ms | 7.6 ms |
| The engine's part of one click | 40.8 ms | 18.4 ms |
| Home screen drawing commands (eleven miniatures) | 43.8 ms | 1.3 ms |

- **Causes.** Repeated groups were unrolled from scratch on every projection, with several whole projections inside to re-check templates that have no items; a variable font worked out every glyph's advance again for every string; every portal re-projected its space on every rebuild; a click re-checked templates at each step of its action.
- **Fixes.** The last unrolled space is kept per thread and reused while the stored entities and library are equal (hover and focus never change them). Measured widths are kept per (text, size, face). A miniature's commands are kept per space. Empty templates are probed only by commits that change structure, not when drawing and not for presses, which only write values.
- **Not measured:** GPU time per frame, and how it feels; only the person can say.
- **Another request, same path.** "Build a personal finance tracker…" with Codex on a fresh world: 233 s, 8 of 8 regions, 3 screens, 0 problems, 47 controls with 0 not working, one AI worker ("Explain month").

### Faster building (2026-11-28)

The person asked for the AI to work faster. Measured first, on two earlier runs:

- **Codex writes about 70 tokens a second whatever the model** (gpt-6-astra, gpt-6.2-sol, gpt-reserve and gpt-6-luna all took 18 to 20 s for the same 1,000 tokens), and **every call costs about 5 s before its first word**: it sends some 20,000 tokens of its own instructions, which no flag removes. So a build's time is how much text each call writes and how many calls come one after another.
- **Where 233 to 458 s went:** the plan 55 s (13 KB of answer); builders 25 to 80 s each in parallel; a second wave of whole-region rewrites after refusals, another 50 s; stalled builders, 100 s each before the engine gave up on them; the critic about 25 s a round.
- **A third of what builders wrote was escaping** (operations as JSON inside a JSON string) and another 14 % the same `"op": "create", "space": …` on every operation.

Changes:

- **Short operations, plain answers.** Builders answer with a bare JSON array, each operation `{"id", "kind", …fields}` with no `op`, `space` or `node` wrapper, compact on one line; the engine makes them whole (`whole_ops`). No output schema, so nothing is escaped. The planner answers the same way, with shapes and samples as JSON, briefs of at most 320 characters and samples of 4 to 6 records.
- **Repairs are patches.** A refused program goes back with its problems and the builder answers only the operations that change (replace by id, `"remove": true`, or add); the engine merges and re-checks. Up to two repairs, 3 to 13 s each instead of 50.
- **Hedging.** Nothing in a run's log tells a stall from slow writing, so a builder silent for 45 s gets a second run beside it and the first to answer wins. (`stalls` in the result now counts these.)
- **A cap that had gone unnoticed:** the engine kept only the first 10 shared data items of a plan. Plans now name interface states one by one and one had 17, so `nav_open` and `tools_open` silently never existed. The cap is 32.
- `MEDIUM_MODEL` picks the harness model for the engine's calls, for when a faster one exists.

| "Build a team chat workspace…" (full description) | Plan | Build | Critic and audits | Total |
|---|---:|---:|---:|---:|
| Before, nine runs | 53–65 s | 95–361 s | 20–100 s | 195–458 s, median 295 s |
| After, run 4 | 34 s | 51 s | 39 s | 124 s |
| After, run 5 | 39 s | 53 s | 19 s | 111 s |

Both after-runs: every region built, 0 problems, 0 controls not working (48 and 33), and a sent message got a real reply in the open conversation. A reply inside an application still takes 5 to 7 s, nearly all of it the harness's fixed cost.

Not done: the plan is still one call of about 35 s before anything but the placeholder shows; the critic still runs after every build; only this request was timed after the change.

### A request from the window that did nothing (2026-11-28)

The person typed "create one todo list app" into the window on their everyday world and saw nothing happen. The request had failed in its first second: `unknown operator "surface"` at the new space's placeholder. That world was made before the starter library had theme colours and parts (6 capabilities against 36), and every trial had run on a fresh world, so this was never seen. The window showed only "stopped with an error; see a log file".

- **Older worlds are brought up to date.** A new operation, `adopt`, adds library entries exactly as given and leaves any name already there alone. The window on opening, and every request before it starts, adds whatever the starter library has that the world lacks (`Store::adopt_library`), as one revision by `engine`.
- **A failed request says why.** The window reads the engine's own message for a request that failed and shows it, and marks the request failed.
- **Checked** on a copy of that world with the same words: a to-do application in 73 s (plan 18, build 40), 5 of 5 regions, 0 problems, 16 controls with 0 not working.
- **Still true:** an older world keeps its older home screen. Only a fresh world has the current one.

### Skeletons while building, and an edit mode (2026-11-28)

The person, watching a build in the window: the text on screen while agents work looks broken, and the outlines around elements should not show all the time.

- **Skeletons instead of words.** A region waiting for its builder shows five soft bars that breathe (one bar for a strip), with no title, brief or step text. The planning screen keeps the request and shows the outline of an application, breathing, instead of the planner's status line and clock. Both read the clock, so they animate only while they exist.
- **Programs are not chatter.** A plan or a program an agent answers with is no longer recorded as something it "said", so the activity stream does not fill with JSON; a refusal is recorded as its first problem in one line.
- **Edit mode.** The window opens in use mode: no outline on hover, on selection or on what just changed, no ripple, and a click on something that is not a control does nothing. `e` turns edit mode on and off; alt-click and `i` turn it on. The hint line says which mode it is.
- **Seen** in real-window frames during planning and during building of "Build a recipe planner with a shopping list". Not pressed by a person: `e`, and whether the breathing reads well in motion.
- **That run was slow for another reason:** 331 s, of which the critic took three rounds on 12 problems (an empty shopping screen, an editor that did not reach Save). Multi-screen requests still lean on the critic.
- **Still words on screen during a build:** the agents' cursor labels and the "working in origin" miniature, both drawn by the window.

### The window's controls and the home screen (2026-11-28)

The person: the footer makes no sense; there should be a floating control centre with a way back to the Observatory, an edit switch, and no coloured history dots; the home screen is awful; the prompt, on the home screen and after `/`, must follow the format of a reference composer (a card to type in, options along its lower edge, a darker tray beneath).

- **Control bar.** The footer line, the hint text and the history dots are gone. One floating bar at the bottom holds: home (back to the Observatory from anywhere), the name of where you are, Ask, undo (the same as ⌘Z), activity, and an Edit switch. Each says what it does when the pointer rests on it.
- **Composer.** `/`, Return, the bar's Ask and the home prompt all open the same composer: a card ("Start by typing…", what it will do, which agent, a send button) on a darker tray that says where the work lands. The agent's name is a control: it steps through the harnesses installed, and the request is started with that one. On the home screen the composer sits exactly over the prompt drawn there.
- **Home screen.** `origin` in the starter world is now a launcher that fills the window: a headline, the prompt (a world part with the role `ask`; the window opens the composer when one is clicked, with the part's `label` typed in), four suggestions, "Your apps" (a grid the crew adds a card to; a state `made` counts them) and the three examples. The dot figure and the links are gone.
- **Worlds that have the earlier home** get the new one when the window opens or a request starts (`Store::adopt_home`): everything in `origin` is replaced, each application that had a card gets one in the grid, and the earlier home stays in history. A home someone rebuilt is left alone.
- **The engine is not an agent:** its own housekeeping no longer shows a cursor or the "working in" miniature, and the miniature never covers the composer.
- **Seen** in real-window frames: the bar on the home screen and in an application; the home screen fresh and upgraded from the person's world (two of their applications in the grid); the composer empty and with text, on the home screen and in an application. `MEDIUM_VIEW_ASK` opens the window with the composer showing, for such frames.
- **Not pressed by a person:** every button on the bar, the agent control, send, and the suggestions.
- **Codex's usage limit was reached during this work** ("try again at Dec 2nd"): the last trial build lost its critic to it, and no further build was run.

## 3. What is missing

| Gap | Effect today |
|---|---|
| G1. Nothing shows during planning | 40 s of an empty screen before the frame appears |
| G2. Actions can only compute | A "Send" button can append text to a list; it cannot ask a model anything. Built apps are pictures of apps |
| G3. Entities have no declared meaning | Neither the engine nor an agent can tell an input from a label, so nothing can check that a control works |
| G4. Edit mode shows geometry | Clicking a part shows coordinates, which is not what a person wants to change |
| G5. Interface fidelity | Fixed 900 × 540 frame, no icons, no hover or focus states, no popovers, single-line input, no shortcuts, no images, polyline paths only |
| G6. Building is one shallow pass | Fixed role list, one builder per region, one fixer. Complex regions come out thin |
| G7. Engine capacity | Every commit rewrites the whole world and recomputes the whole space (ADR 0007, deferred). Streaming output will press on this |

## 4. Design

### 4.1 Workers: actions that hand work to a harness (G2)

A new entity kind, `worker`. It is an object in the world like any other, so it can be inspected, edited and claimed.

```json
{"op": "create", "space": "forge", "id": "builder", "node": {
  "kind": "worker",
  "harness": "codex",
  "mode": "build",
  "brief": "Build the application the person describes, in the space named by `target`.",
  "reads": ["prompt", "target"],
  "target": ["@", "target", "value"],
  "shape": ["record", ["title", "text"], ["summary", "text"]],
  "into": "last_build",
  "when_busy": "queue"
}}
```

Fields:

| Field | Meaning |
|---|---|
| `harness` | `codex`, `claude`, or `any` (the one installed; `MEDIUM_AGENT` overrides) |
| `mode` | `answer`: returns a value and touches nothing. `build`: gets `./medium` and may write only to `target`. `folder`: runs in a granted directory with the harness's own tools |
| `brief` | Standing instructions, text or an expression |
| `reads` | Entities whose current values are sent with every run |
| `shape` | Contract for the answer; sent to the harness as an output schema and checked by the engine before anything is written |
| `into` | State that receives the checked answer. Optional `append: true` adds it to a list instead |
| `thread` | `fresh` or `keep`: whether runs continue one harness session (needed for conversations) |
| `when_busy` | `queue`, `replace` (stop the running one) or `ignore` |

Members a worker exposes, readable as `["@", "builder.status", "value"]`:

| Member | Value |
|---|---|
| `status` | `idle`, `waiting` (needs approval), `running`, `done`, `failed`, `stopped` |
| `steps` | List of short lines, newest last: what the harness said and did |
| `output` | Text so far, for answers that stream |
| `error` | Reason, when failed |
| `elapsed` | Seconds for the current or last run |

Two new action forms: `["run", "builder", PROMPT]` and `["stop", "builder"]`. `PROMPT` is any expression.

**How a run executes.** The kernel stays pure.

1. Activating an entity whose action contains `run` commits as usual. The action's effect on the world is to set the worker's `status` to `running` (or `waiting`). The same commit writes a row in a new side table, `jobs(id, space, worker, prompt, reads_json, status, pid, started, ended)`.
2. A **runner** picks up pending jobs. It lives in the viewer process and, for headless use, behind `./medium work`. It assembles the prompt (brief, prompt, values of `reads`, the shape), starts the harness with the existing `extra::command`, and tails it with `tail_spoken`.
3. Progress (`steps`, `output`, `elapsed`) goes to a side table, `job_events`, and is injected into the projection as volatile values, the same way scroll offsets and granted files already are. It is not part of history.
4. The final answer is checked against `shape` and committed as one ordinary revision authored by the worker. History and undo therefore see one step per run, and replaying history never re-runs a harness.
5. A rejected answer gets one repair round with the exact rejection, then `failed`.

**Limits.** At most two jobs run at once per world (machine rule); the rest queue. Default timeout 10 minutes, settable per worker. `stop` kills the process group, as the Stop pill does today.

**Permission.** A worker cannot run until the person has approved it once. The approval records harness, mode and scope (the target space, or the folder). It reuses the proposals mechanism: the first `run` leaves the worker `waiting` and shows the request with Accept and Reject. Changing harness, mode or scope asks again. `build` mode is confined by a claim on `target`, which the engine already enforces. `folder` mode needs a directory granted with `./medium grant`, extended from files to directories.

**Proof A falls out of this.** The app builder's Send button is `["run", "builder", ["@", "prompt", "value"]]`, its preview region is a `portal` onto the target space, and its conversation is `each` over `builder.steps`.

### 4.2 Visible work (G1)

- The space and a "building" frame appear as soon as the request is accepted, before the plan exists: the request text, the planner's live line, elapsed time.
- Planning splits in two. A skeleton call (arrangement and regions only, low effort) returns first; the frame is built from it at once. The detailed plan (data, briefs) follows. Target: frame on screen in under 10 s. This number is a goal, not a measurement.
- Each leaf region gets an engine-made placeholder: title, one line of what is coming, the builder's name, a slow shimmer from `["time"]`. The builder's first commit removes it.
- Each region shows its builder's latest `says` line while it works. The data is already in the activity table.
- The same indicator serves workers at run time: an entity whose action runs a worker shows a busy state by default.

### 4.3 Meaning and editing by intent (G3, G4)

**Roles.** A new optional field, `role`, with an open vocabulary and a small set of checked ones:

| Role | Engine contract |
|---|---|
| `button` | Has an `action`, or sits under an entity that has one |
| `input` | Has `edit` bound to a state that something reads |
| `list` | Has `each` |
| `nav` | Its members' actions change `screen` or the space |
| `menu` | Has `show` bound to a state that some action toggles |

Unknown roles are allowed and unchecked, so agents stay free.

**Behaviour audit.** `./medium audit SPACE --behaviour`, at engine speed, on a copy of the world:

- activate every entity with an action; no change in the world and no job started means a dead control;
- type a sample into every input; a state nothing reads means a dead input;
- every value of `screen` must be reachable by some action (the kernel's `destinations` already lists what an action writes);
- role contracts above.

It joins the closing audit, and the fixer is told exactly which controls are dead.

**Editing by intent.** In edit mode, clicking a part opens a panel with three things: what it is (role, and a plain reading of its action), a field "What should this do?", and the raw fields folded away. The sentence goes to `./medium intend SPACE ID "sentence"`, which asks a harness for a typed answer:

```json
{"kind": "instant" | "worker", "action": [...], "new": [entities to create], "explain": "one line"}
```

`instant` means an ordinary action that runs with no model afterwards. `worker` means it creates or reuses a worker and a `run` action. The engine validates with `check_behaviour`, dry-runs on a copy, shows the one-line explanation, and applies on Accept. Simple cases cost one model call once; open-ended ones cost a call per use, and the panel says which.

### 4.4 Interface kit (G5)

| Item | Change | Where |
|---|---|---|
| Fill the window | `frame: "fill"` on a space: the root group takes the window's size. The layout audit runs at three sizes (900 × 540, 1280 × 800, 1600 × 1000) | kernel layout, viewer, audit |
| Curves | Path commands with Bézier segments (Vello has them) | kernel `points`, render |
| Icons | Kind `icon` with `name`, from one embedded open-licence set (Lucide, ISC; add to `docs/dependencies.md`) | render |
| Pointer states | Viewer-local values `["hover"]`, `["pressed"]`, `["focus"]`, true for the entity being evaluated or one of its ancestors | kernel expr, viewer |
| Popovers | A group with `over: ANCHOR_ID` is drawn above everything, placed beside its anchor, and closes on an outside click by setting its `show` state | kernel, render, viewer |
| Multi-line input | `edit` on wrapped text: caret movement across lines, Enter and Shift+Enter, selection | viewer |
| Shortcuts | `keys: "cmd+k"` on an entity with an action; focus order with Tab | viewer |
| Images | Kind `image` from a granted file | render, store |

### 4.5 Deep building (G6)

- **Passes, each one visible.** Skeleton, structure, content, behaviour, polish. Every pass commits, so the person watches the application get more real.
- **One program per builder.** A builder returns its whole region as one structured batch. The engine validates it in milliseconds and sends back exact rejections for a single repair round. This replaces the step-by-step tool session and is the main speed gain.
- **Recursive builders.** A builder may answer "split": it divides its region and names sub-regions, and the engine starts a builder for each, to a depth of three and a total budget of sixteen agents per request.
- **Critic loop.** After each pass a critic gets the picture (`see`), the layout audit and the behaviour audit, and returns typed fixes. It stops when both audits are clean, or after three rounds.
- **Free roles.** The fixed role list in `PLAN_SCHEMA` becomes free text with layout hints. Typed fixed-option decisions (the JEV strategy) stay where the options really are fixed: edit or new, instant or worker, which repair to apply.
- **A library that grows.** When two builders produce parts of the same shape, the engine offers to promote one to a capability (the mechanism is ADR 0005), so later builds compose it instead of redrawing it.

### 4.6 Engine capacity (G7)

Do this only when measurements ask for it. Triggers: commits over 25 ms on a real world, or streamed output dropping frames. Then: per-space storage, incremental propagation, and a pushed stream in place of polling. ADR 0007 has the baseline figures.

## 5. Order of work

| Phase | Contents | Size | Done when |
|---|---|---|---|
| 1 | Visible work (4.2) | Small | A request shows a frame and live lines throughout; no silent stretch longer than 5 s |
| 2 | Workers (4.1) | Large | Kernel tests for `worker`, `run`, `stop`, approval and shape checks pass; Proof A passes |
| 3 | Folder mode and threads | Medium | Proof B passes |
| 4 | Roles, behaviour audit, intent editing (4.3) | Medium | The audit finds planted dead controls in a test; a sentence typed on a button changes what it does |
| 5 | Interface kit (4.4) | Large | Each item has a test or a recorded picture; an app fills the window at three sizes |
| 6 | Deep building (4.5) | Large | Proof C passes; median build time and audit counts are recorded over five runs |
| 7 | Capacity (4.6) | As measured | Only if a trigger fires |

Phases 1 and 2 come first because they are the smallest slice that proves the idea. Phase 5 can move ahead of 4 if looks matter more than behaviour at that point.

## 6. Files each phase touches

| Phase | Kernel | Store | CLI (`medium`) | Viewer | Docs |
|---|---|---|---|---|---|
| 1 | — | activity per region | `crew`: skeleton call, placeholders | region lines | agent guide |
| 2 | `worker` kind, `run` and `stop`, volatile members | `jobs`, `job_events`, approvals | `work` verb, runner, prompt assembly | runner, approval prompt, busy state | new ADR, object model, guide |
| 3 | `thread`, folder scope | directory grants | harness session resume | — | guide, limitations |
| 4 | `role`, contracts | — | `audit --behaviour`, `intend` | intent panel | guide |
| 5 | `frame`, curves, `over`, pointer values, `keys` | image grants | audit at three sizes | hover, focus, popovers, multi-line edit, shortcuts | guide, dependencies |
| 6 | — | — | passes, one-program builders, recursion, critic, promotion | pass indicator | guide, benchmark |

`docs/limitations.md` is out of date on scrolling and gets corrected in phase 1.

## 7. Risks

| Risk | Handling |
|---|---|
| A worker spends quota without the person noticing | Approval before first run, a visible running count, per-worker timeout, a cap of two at once |
| A harness in `folder` mode changes files the person did not expect | Only granted directories; the approval names the folder; steps stream as they happen; Stop is always shown |
| Streamed progress floods history | Progress is volatile; only the final answer is a revision |
| Harness output formats change | All parsing stays in `extra::spoken` and `extra::structured`, with a recorded sample of each harness's stream as a test fixture |
| Free roles lower quality | The behaviour audit and the critic are the check, in place of the fixed list |
| Recursion multiplies cost | Depth three, sixteen agents per request, both settable |
| Fill-the-window breaks existing spaces | `frame` defaults to the fixed size; existing spaces are untouched |

## 8. Decisions needed from you

1. **Default harness for workers.** Proposed: Codex, matching the testing rule, with Claude selectable per worker.
2. **Approval scope.** Proposed: once per worker, asked again when harness, mode or scope changes. The stricter choice is every run.
3. **Icon set.** Proposed: Lucide, embedded. It would be the project's first bundled third-party asset.
4. **Phase 4 or 5 first.** Behaviour before looks is proposed.

## 9. Standing rules that apply throughout

Local only, no remote. Cargo at two jobs under nice, work in sequence, nothing left running. Trials on Codex. Engine source changes are separate from work in the world.

## Guidance instead of chrome (28 Nov 2026)

What changed, after the person said the window still did not feel like a product:

- **Suggestions.** A new board verb, `suggest`: an agent posts a next step against the part it is about, with up to three one-click answers (each a full request) and a hint for a typed answer. The window shows one at a time as a card beside that part, with the agent's cursor on it. After every finished build or change the engine runs one more agent, the guide, which decides what to suggest; nothing about it is a fixed list.
- **Progress.** A running request is one line above the control bar: the stage in words (designing, building k of n parts, checking, looking for what is next), a bar, the clock and Stop. It says so when nothing has been heard for 80 seconds.
- **An agent that cannot run says so.** Out of quota or not signed in ends the request at once with that reason on the waiting screen, instead of looking busy.
- **First run.** One card: Claude or Codex, whichever are installed; a missing one shows the line that installs it. The choice is kept in `.medium/agent` and can be changed in the composer.
- **Less on screen.** The inspector no longer lists stored fields and coordinates: it says what the part is and asks what it should do. Agents' activity lines show only in edit mode.

Not done: the guide's suggestions are requests to the builder; whether the builder can really wire up an outside service (keys, sign-in at that service) is unproven. No build has been run since Codex reached its limit, so the guide step and the progress stages are untested against a real build.

## Names, files, deleting (28 Nov 2026)

- **Builders have names.** Ada, Milo, Nova, Juno… instead of the harness name and a number; the window shows them capitalised on cursors and in the activity list.
- **Files.** Drop files on the window, or press + in the composer. `medium ask --file PATH` reads each one on this machine and gives the agents its text: plain text, CSV and JSON as they are, everything else through Docling's Rust port (`docling-rs`, installed with `cargo install --locked docling-cli`) as Markdown. The whole text is kept in `.medium/files/`. Without Docling, a PDF or Office file is refused with the install line.
- **Deleting an app.** A bin on the app's card on the home screen, one confirmation, and a new operation `remove` that takes the space out; Undo brings it back.

Not done: Docling is not installed on this machine, so no PDF has been through it; only the plain-text path is exercised. Files reach the planner as text in the request, not as a data source the app can refresh.

## A file becomes an app at once (29 Nov 2026)

- `medium open FILE` and a file dropped on the home screen: a file with a table in it (CSV, TSV, JSON records, or the first table Docling finds in a spreadsheet, PDF or Office file) becomes a working application built by the engine, not an agent, in well under a second: search across every column, sortable table, totals, a ranking, a record view. Up to 400 rows and 12 columns are kept. `crates/medium/src/sheet.rs`.
- The guide then looks at the columns and first rows and suggests, beside a part, what would make it the right application for that data. That step needs a working agent.
- A file with no table goes to the crew with the file attached.
- Control kit: a `select` part, input boxes that take a click anywhere and read focus, placeholders, hover states; a later `version` of a part replaces the older one when a world is opened.
- Not yet: the data is a copy taken when the file was opened (no live link back to the file), and the first-run chips on the home screen are still the generic ones.

## Cards the agent designs, and a look inside the work (29 Nov 2026)

- A suggestion card may carry `steps` (what to do elsewhere first) and `fields` (the inputs this step needs, some secret), chosen by the agent. Entries travel with the option clicked; a secret is written to `.medium/secrets/<name>` (mode 600) and the builder gets the path, not the value.
- Several suggestions: the card says "2 of 4" and has Next.
- The progress line opens on a click to show the newest things the agents said and ran, read from their command-line logs.
- The guide ran once with Claude on a 48-row deals file: three data-specific suggestions, 20 seconds end to end.
- Not proven: a builder actually completing an outside integration from a card's entries.

## The agent chooses the view; connectors (29 Nov 2026)

- Opening a file: the engine's first screen appears at once from a guess (`sheet::Spec::guess`); the same agent call that writes the suggestions also returns `view` (title, columns, figures with sum/avg/max/min, ranking) and the engine lays the app out again with it. Measured with Claude on a 70-row USGS earthquake CSV: first screen 83 ms, chosen view and three suggestions about 20 s.
- Connectors: `./medium connect NAME --every N` takes a fetch program on standard input, runs it (45 s cap), keeps the CSV or JSON it prints under `.medium/connectors/NAME/` and grants it as a data source; `sync` and the window rerun the ones that are due. Builders need only the `./medium` command for this, which is all their sandbox allows.
- Proven once, end to end: Claude's own suggestion "Use live USGS feed" was run as an edit; it wrote the connector, rewired `data` to the live source with numbers converted, and added "updated HH:MM UTC" to the heading. 109 s. Two earlier attempts failed because the builder may not write files or run curl; the stdin form fixed that.
- An edit that leaves the space unchanged now ends as `nothing_changed` instead of "finished".
- Not proven: a connector that needs a secret from a card; a service with sign-in (OAuth).
- Proven once with a secret: a stand-in CRM on localhost that needs a bearer token. The token was saved as a file the way a card saves it; Claude's connector read it from `$MEDIUM_SECRETS`, and the token appears nowhere in the world, the logs or the connector's files. 83 s.

## Safety pass (29 Nov 2026)

- Connector programs run under `sandbox-exec` on macOS: network allowed, no file writes anywhere, no reads inside the home folder except the connector's own folder, the secrets folder and language runtimes; the environment is cleared to PATH, HOME, locale and MEDIUM_SECRETS. A probe confirmed writes, the home folder, `~/.ssh`, the world database and environment keys are blocked while the network and the connector's secret are reachable. Without `sandbox-exec` (other systems) only the environment is cleared.
- Output capped at 5 MB, interval at least 30 s, 45 s per run; `./medium disconnect NAME` removes one; the activity line names the hosts it calls.
- Secrets: folder 700, files 600, inside `.medium/` (git-ignored); the builder is told a secret's name, never its value or path.
- File contents sent to agents are marked as data, not instructions. Docling stops after three minutes on one file.
- Docling's models were installed from the project's release with its SHA-256 check (768 MB in `~/.cargo/.models`); a PDF table now opens as an app.
- Known gaps: every connector can read every secret in the folder; agents themselves (Claude, Codex) run with their own sandboxes, not this one; deleting an app leaves its connectors.

## Driven by script, measured, shared (29 Nov 2026, later)

- `MEDIUM_VIEW_PLAY` drives the real window through its own handlers (drop, tap a drawn control by kind, type, keys, pictures). With it: drop → app in 0.4 s → Claude's view and suggestions at about 22 s → Next → typing a secret into a card → the option button → a board built from a clicked suggestion.
- Edits: the prompt now carries the revision, parts, build rules and the space outline; `./medium guide TOPIC` returns one section; changes and suggestions run on Claude's `sonnet` unless `MEDIUM_MODEL` or `MEDIUM_QUICK_MODEL` says otherwise. Same request before and after: 205 s / $2.65 → 127 s / $0.47.
- `unique` operator, for grouping by a column; a builder had tried to use it and been refused.
- `share SPACE` / opening a `.medium.json`: an application as one file; no programs or secrets travel.
- Connectors read only the secrets they were registered with; they rest when no application uses their source.
- A suggestion whose request fails comes back; the guide's newer suggestions replace its older ones on the same space.

## Speed (29 Nov 2026, evening)

Measured with Claude, one run each unless said, on this machine:

| Path | Before | After |
|---|---|---|
| File dropped → first screen | 83 ms | same |
| → view chosen and suggestions | about 20 s | 8 to 11 s |
| A change from a suggestion ("add a stage board") | 205 s, $2.65 | 37 to 47 s, about $0.10 (three runs) |
| A build from a sentence ("a small CRM…") | 181 s, $2.00 | 52 s, $0.36 |

What made the difference, in order of effect:
- **The critic no longer runs when the layout and behaviour checks are clean.** It took 100 s of the 181 and its fixes were refused. `MEDIUM_CRITIC=always` brings it back. Cost: visual flaws the checks do not see (a clipped label, a duplicated search box) now stay.
- **Small ordered batches for edits.** Long batches came back as malformed JSON (a misplaced bracket) up to six times in a row, each a full rewrite. The reply to each batch also names controls that fault when pressed.
- **Lean start.** Claude was loading the person's own connectors, plugins and hooks: about 49,000 tokens on every turn and 3 s at every start. Builders now get the engine's tools only; planner, builders and the guide get none. `MEDIUM_LEAN=off` restores the old way.
- **Quicker models by default** for Claude: `sonnet` for plan, build and edits, `haiku` for the view and suggestions. `MEDIUM_MODEL` names one for everything; `MEDIUM_QUICK_MODEL=default` uses the person's own.
- **Context up front** for edits (revision, parts, rules, outline, data), and `./medium guide TOPIC`.
- **View and suggestions asked separately, at once.**
- **Salvage** of a builder's answer with a bad bracket: operations that read are kept, only the rest is asked for again.

Found on the way: a plan with an empty optional field was refused whole and left "BUILDING" on screen for good; both fixed. A region the planner made both a container and a place with content of its own was built by nobody; its content is now a region of its own.

Not done: thinking cannot be switched off for the short calls; operations still travel as verbose JSON; nothing is applied while a batch is still being written.

## Speed, second pass (29 Nov 2026, night)

Three things were left from the evening pass. Measured with Claude, one or two runs each.

- **Short calls.** Thinking was not where the time went. The answer to a short call is whole about 2.7 s in, and the harness then spends about 2.5 s on its own summary and shutdown; the engine was waiting for the process to exit. Plain calls now write their answer to the log as it is written, and the engine takes it the moment it is whole and stops the process (`answered`). The two short calls also ask for no thinking (`CLAUDE_CODE_DISABLE_THINKING`, the one switch that works; the settings key and the token budget did not). File dropped to view and suggestions: 8 to 11 s before, 7 to 8 s now. The planner and every builder are taken early the same way.
- **Shown while written.** A builder's first program now goes into the world one operation at a time as it is written (`stream` in `deep.rs`): only operations that are plainly its own and apply without a fault, and the region's skeleton is put away at the first one. When the program ends, what was shown comes out and the checked program goes in, in one commit. In the test build the first real content was on screen 12 s after Return; before, nothing showed until a builder had finished and passed its check. The total did not change (54 s). `MEDIUM_STREAM=off` turns it off. Claude only: Codex gives its answer whole.
- **Short operations for changes.** Builders already wrote operations short; changes to an existing app used the long form. `apply` now takes `"space"` beside `ops` and operations without `op`, `space` or a `node` wrapper (`set` to change fields, `remove: true` to delete). The same change that took 37 to 47 s took 32 s in two batches, clean.
- **Codex.** The lean start now applies to Codex too: `--ignore-user-config --ephemeral`, with the person's model read from their settings and passed on, and read-only for calls that use no tools. The flags are accepted and reach the model; nothing more could be measured before its limit lifts on 2 Dec. `MEDIUM_LEAN=off` goes back.

Found on the way: an agent that half-remembered the short form wrote `{"op": "remove", "space": S, "id": ID}`, and `remove` is the operation that takes a whole space away. That batch was refused for another reason, by luck. `remove` with an `id` is now refused with a hint, and `apply` reads it as deleting that one entity.

Not verified: Codex doing real work with the lean start; the streamed build watched in the real window by a person (it was followed by sampling the world's history).

## Nothing cut (29 Nov 2026, late)

The person asked that the interface never be cut. Looking at built apps showed where it was: summary cards sliced at the bottom and right of their strip, the file app's record panel sliced by the fold, a table's last column running out of its panel, hints in the suggestion card cut mid-word.

- **The check could not see it.** Content clipped by a scrolling box is drawn clipped, so the layout audit, which read drawn bounds, saw nothing wrong and no builder was ever told. `cut_off` in `main.rs` now reads where things would sit unclipped and reports anything sliced at the side or bottom of its box. A list of repeated rows that runs on below (first row whole) and a whole page that scrolls are left alone. Builders get it with their other problems; a program whose only remaining problem after the last repair is a cut is kept, not left unbuilt.
- **Layout gives way where it can.** A column too tall for its room now takes the height from members whose content scrolls (`min_height` in `layout.rs`), at any depth, and a row gives a too-tall member the row's height when it can scroll. Before, a scrolling body three groups down pushed everything out of the window.
- **The file app.** The side column no longer scrolls as a whole: the ranking shows as many rows as the window has room for (3 to 8) and the record's fields scroll inside their own panel. The table shows as many of the chosen columns as fit the window's width, one fewer each step down, never dropping the label; the rest are in the record panel.
- **The window's own text.** Hints in the suggestion card are shortened to their box with an ellipsis instead of cut at a character count.

One CRM build with Claude after this: 52 s, four repairs, nothing cut on either screen, no critic round. Before, the same request left a sliced summary strip.

Not covered: text that overflows a fixed-width cell inside a table part; the suggestion card floats over the app and can cover a figure beneath it.

## Text that fits, a card that moves (29 Nov 2026, later)

- Text inside a layout never runs past the width it is given: a word too long for it is broken (renderer and the font-free estimate agree), and a row gives way in two steps, first to where no word breaks, then down to a couple of characters. `lines` on a text is the most lines shown, the rest ending in an ellipsis. The table part (version 7) uses it: one line for headings and numbers, two for text. The audit reports a word broken in the middle once per repeated part.
- `worlds/build_initial.py` is stale: `worlds/initial.json` has been edited directly since (home screen, parts). Change the seed in the JSON, and raise the part's `version` so open worlds adopt it.
- The suggestion card goes where it hides the least of what is drawn (ten places near its part and in the corners are weighed), and the person can drag it; it stays where it was put for that suggestion.
- The record panel of the file app formats values as the table does.
- `["@", "form", "value"]` reads the member `form.value` when `form` has no such field: one of the commonest builder mistakes now simply works. The four repairs in the last measured build were ordinary mistakes of this kind (arity, a wrong parameter, a member read, one part outside the frame), not the cut-off check.
- Not verified: a full agent build after these changes; dragging the card with a real pointer (the scripted `nudge` step sets the same offset).

## A card that takes files, menus in the composer, room to design (1 Dec 2026)

- Suggestion card: back and forward arrows replace "Next", so stepping through suggestions cannot be read as starting one. An input marked `"file": true` (or one that plainly asks for a sheet, a file or a document) takes a file dropped on the window, chosen from disk or pasted as a path, as well as a typed link; the file goes with the request as an attachment.
- Composer: who builds is a menu (Auto, Claude, Codex, with what is not installed shown as such); the plus button opens a menu (attach files, paste from the clipboard, open a file as an app, remove what is attached), each row with a line saying what it does.
- Builders: the planner may choose the form the request calls for (1 to 12 regions; the usual trees are examples, not templates), builders are told the parts are a vocabulary and are taught `drag` and `tick` in the vocabulary they are given. Measured once with Claude on a breakout game: before the drag and tick text the court was left unbuilt (drag written wrongly twice); after it, both regions built, one repair, no problems reported, 83 s. Not played by hand; the court did not fill the window and had five bricks.

## Sharing an app, GitHub in one click, cleaner builds (3 Dec 2026)

- **Share sheet.** The share button on an app's home card, and a new one in the bar inside an app, opens a sheet: publish to GitHub, save as a file, copy a picture.
- **`medium publish SPACE [--public]`.** The app becomes a repository of its own under `.medium/apps/SPACE` (the app file, `preview.png`, a readme that says how to open it), created with the person's own `gh` and pushed; private unless `--public`. Run again, it sends what changed. The address is kept in the repository's `.git/medium_url`. `MEDIUM_GH` names another `gh` (the test uses a stand-in that pushes to a bare repository on disk). Not run against GitHub itself.
- **Menus under a real hand.** A press on a control counts even if the pointer slips and never pans the world; with a menu open a click elsewhere only closes it; arrows and Return work in the composer's menus. Claude, Codex and GitHub are drawn with their makers' marks.
- **A container is only a container.** A region with children used to have its brief built as a region of its own. A planner writes there what its children are ("checklist left, report right"), so the checklist and the chart were each on screen twice, and the extra region cost a builder and a split. The brief of a container is now dropped and the planner is told so.
- **An unknown icon is drawn as the nearest known one** (or a circle) instead of costing a repair round.
- Builders' cursors leave about ten seconds after the work ends; the bar shows the app's title, not its space name.
- Measured with Codex, one run each, "a habit tracker with streaks and a weekly chart": before, 118 s, six regions (two of them duplicates), one split, three repairs; after, 113 s, four regions, no split, no repairs, nothing on screen twice. The time is the models': 33 s to plan and 80 s for the longest builder (43 operations). Nothing here made Codex itself quicker.

## Auto picks the quicker agent; a picture becomes an app (3 Dec 2026, later)

- **Auto, measured.** Every finished build writes its agent and seconds to `.medium/speed`. With both agents installed, Auto tries each once and then uses the one whose usual time (the middle of its last five builds) is lower. The menu says which and shows the times. A named choice or `MEDIUM_AGENT` still wins.
- **Screenshot to app.** A picture dropped on the window or pasted with ⌘V (or from the plus menu) is attached and the box opens with "Build this as a working app". Before planning, one read-only call (`command_look`: Codex is handed the picture, Claude reads it; no world access, no writing) describes it: layout, controls, text and numbers as written, colours. That description travels in the request where a document's text would. Measured once with Codex on a screenshot of the Capital example with the share sheet over it: the app came back with its four sliders, both figures and the chart; 183 s, four repairs, one region left to the critic, and the window's own bar was rebuilt as part of the app.
- **Stale answers.** An answer file left beside a log by an earlier run was read as the new answer when the agent changed or a world was started afresh in the same folder (ids restart at 1). Every agent start now removes it first.
- Not verified: ⌘V with a real screenshot on the clipboard (the drop path was the one driven); Auto switching after both agents have times.

## Staff: workers that start themselves (5 Dec 2026)

The person's aim is a business run inside the engine, not a set of apps. Until now a worker ran only when a control was pressed.

- **`every`, `when`, `task`, `label` on a worker.** `every` is seconds between runs (at least 60), `when` is a state whose every change starts it, `task` is what it is asked then, `label` its job title. `Store::fire_triggers` writes the worker's request as a pressed button would, so the runner, the first-run permission and the checked answer are unchanged. A worker at work is left alone and what changes while it works is not news, so one that writes into the state it watches does not loop; changes less than 20 s after its last start wait.
- **The clock.** The window calls `fire_triggers` every five seconds and starts the runner; `./medium tick` does the same from a terminal or a scheduler, `./medium staff` lists them. Nothing runs while neither is running.
- **Staff panel.** A people button in the bar when any app has staff: job title, app, how often, what it last did or when it runs next; a row goes to its app.
- **The planner hires.** Plans may give a worker `title`, `every`, `when`, `task`, and are told to staff a request that is a business or a team's work with workers that draft, sort, score and flag for approval and never act outside the app. Up to four workers.
- **A screen that fills the window stays put.** Scrolling past the end of the home screen slid the camera and cut the lower part of the page; the wheel, a background drag and a pinch no longer move such a screen.
- Measured: a hand-made worker with `when` started on a change, ran once with Codex, wrote its answer and did not start again. One Codex build of "run my two-person design studio" hired a "Studio coordinator" (hourly, and when leads change) and showed it in the app with Run now; that build had not finished after four minutes, when the scripted run gave up, with one region still a placeholder.
- Not verified: a timed (`every`) run firing in the window; the permission prompt for a self-started worker as a person sees it; staff across several apps.

## A company, not a set of apps: shared records, a clock without the window, nothing left running (5 Dec 2026, later)

- **Company records.** A state with `"shared": "customers"` is one record held by several applications: every state with the same shared name and the same shape has the same value. It is part of applying a batch in the kernel (`share`), so a click in one app changes the others in the same revision and replaying the log gives the same world. A state created later takes what the company already has. `./medium records` lists them; the Staff panel names them on one line.
- **The planner joins them.** It is shown the company's records (name, shape, rows, which apps) and told to use one instead of inventing its own, with the same shape and no sample, and to give a shared name to a new kind of record other apps of the business would need. The engine refuses a join whose shape differs (the app then keeps its own data) and never writes a sample over a record that exists.
- **Staff with the window closed.** A switch at the foot of the Staff panel, off by default. On, closing the window starts `medium keep`: the same five-second clock, for as long as the switch (a file beside the world) is on and there are staff. Permission for a worker's first run is still the person's, in the window.
- **Nothing left running.** `medium` now takes every process it started with it when it is told to stop, and when the window that started it is gone (`MEDIUM_OWNER`); the window ends its requests when it closes. Before, an agent in its own process group outlived a stopped request, and a closed window left the whole build going.
- **A stalled critic no longer holds a finished app.** A critic round may take 75 s (it was 300), and one that runs out ends the critic instead of starting another round.
- Measured, one Codex build each. "Invoices for my design studio" in a world that already had a Clients app with three customers: the plan joined `customers` with the same shape and no sample, added a shared `invoices`, and hired a "Receivables reviewer" (daily, and when invoices change); five regions, no repairs. It took 428 s: 30 to plan, 49 to build, then a critic round that stalled for its full five minutes. A stopped build: two Codex builders running, none two seconds after the request was told to stop. `medium keep` ran while its switch was on and ended within six seconds of it going off.
- Not verified, because the screen was locked and a scripted window draws nothing then: the switch and the records line in the Staff panel as drawn, the window ending its requests on close, the build time after the critic change, a change in one app seen in another through the window (the kernel test covers the value).

## Elements that are not cut, and typing that is live (6 Dec 2026)

The person's picture: a chat composer where the typed text sat in a small box of the window's own, in another size, inside the app's input. The fix is in the engine, so it holds for every app whatever it is.

- **Typing happens in the part.** The window used to draw its own box over the text being edited, at 15 points whatever the part's size. Now the part draws the text so far in its own face, size and colour, and the state it writes holds it on every key, so a placeholder, a send button, a counter or a filtered list answers while the person types. The window adds only a caret (steady while keys land, breathing at rest) and the selection, placed by the same line breaking. Text taller than its box shows the lines around the caret.
- **A click anywhere in an input box types into it** also in a space with nothing repeated (the check read a table that exists only when something repeats, so a hand-made input took the click only on its text, which is zero wide when empty).
- **No letter stacks.** Text that is only read is never broken two or three letters a line: in a box too narrow for eight letters of a word it shows the start and an ellipsis. Long words still break where there is room (an address), and always in text being typed.
- **Figures are kept whole.** A share of a row too small for an amount, a count or a date in it is raised to fit, and the others share the rest.
- **Drawings shrink to fit.** A chart, plot or diagram wider than the room its container gives it is drawn smaller (a part placed with `use` as one piece; a column hands the question to its members). Never controls: a group with anything pressed, typed into or dragged is left for the audit and its builder.
- **Text in a row of fixed height** keeps to the lines that fit and ends in an ellipsis.
- Parts: kanban cards put the title on its own line with the note and tag below; segmented options and kanban column names keep to one line; a field shows its placeholder with the caret in it.
- Builders are told to make interfaces answer (hover, pressed, focus, live reactions to typing, computed figures, empty states) and what the engine now does for them.
- The scripted window now runs its script when the system is not drawing it. `wait` is in seconds: the windows that "hung" on 5 Dec were waiting 1500 seconds, not blocked by the locked screen.
- Seen in a scripted window: the gallery of every part in 240 pixel panels; typing a long text into the `field` part and into a hand-made composer of fixed height. Not verified: selection (⌘A) drawing, right- or centre-aligned text being typed, a real build after the new builder text.

## 6 Dec, later: light and dark

- The window has a light theme. A sun/moon button in the bottom bar switches; the choice is kept beside the world (`<db>.light`) and the window opens the same way next time.
- It is done in the engine, not per app: in the window's copy of the world every theme colour (a library function that takes nothing and is a plain colour, and a space's own `theme.<name>`) becomes its light counterpart (`medium_render::lighten`). The starter palette has chosen counterparts; any other colour keeps its hue, greys trade ends, colours darken. Nothing is written to the world.
- A colour written out by hand in an app is left as it is. `medium see` still draws dark.
- The Edit switch in the bar has the same margin on both sides (it had none on the right).

## 6 Dec, night: the state as data (steps 1 and 2 toward a learned transition)

The engine already is `S(t+1) = f(S(t), I(t))`: a persistent state, the picture a projection of it, a kernel that is exact for clicks and keys and an agent that writes operations for requests. Two read-only commands make that state and its history something a model can study. Neither writes to the world.

- `./medium transitions [--from REV] [--limit N] [--space S] [--states] [--out FILE]` writes the history as one JSON line per revision (default `.medium/transitions.jsonl`): who (person or agent), kind (interaction, edit, build), the request a person had made, the operations, and every entity that changed as `[before, after]`. `--states` adds the touched spaces in full. The world is replayed forward, so memory is that of one world: 622 revisions took 1.7 s and 31 MB.
- `./medium tensor SPACE [--size 64] [--window WxH] [--out FILE]` writes the space as a 64 x 64 grid with 11 channels a cell (r, g, b, entity, kind, depth, clickable, editable, draggable, scrolls, text) and a table of the entities seen: text, box, the data each reads and the data its action writes. Beside it, a `.map.png` to look at. 0.02 s to 0.6 s, 61 MB.
- Next, only with the person's go-ahead (it needs an ML library): step 3, a small network trained on transitions the kernel generates (create, move, resize, click), to learn how far a learned `f` gets; the kernel stays the judge of every state.

## 6 Dec, late: step 3, a learned transition measured against the kernel

- `./medium teach --episodes N --steps 8 --seed S --out DIR` makes exact training episodes on a 64 x 64 world (create, move, resize, click, delete, recolour), every next state from the real kernel. `research/learned-f/train.py` trains a 1.29M-parameter U-Net on them (PyTorch was already on the machine; GPU, two CPU threads, low priority).
- Result with 24,000 transitions: 99.6% of cells right, 50% of whole states exactly right in one step (moves 5%), and 10% still exact after 24 steps on its own output. Doubling the data from 12,000 added seven points. Details in `research/learned-f/README.md`.
- Reading: a learned `f` learns the meaning but not the exactness, and drifts. It is fit to be the instant preview, not the state of record. The learning that pays is intention to operations, with the kernel executing and judging (steps 4 and 5).

## Steps 4 and 5: quick edits, proposed by a small model and checked by the kernel

- **What it is.** With a part inspected, a few typed words ("wider", "um pouco mais pra esquerda", "make it red") are read by a small model into one typed decision: one of 27 edits or "other", an amount, a colour. Numbers, quoted text and hex colours are read as written. The kernel applies the operations on a copy and checks that the part did what the decision says; the window draws that result while the person types and Return commits it as their own change. ⇧Return, or anything the model reads as "other" or is under 70% sure of, goes to an agent as before.
- **The model.** `crates/quick`: a linear reader over hashed words, word pairs and letter groups (1.3 million weights), trained in the engine in 0.3 s from 40,000 sentences the engine writes itself in English and Portuguese, plus the edits the person confirmed (`.medium/quick-examples.tsv`). About 4 microseconds a sentence. No library.
- **Commands.** `./medium quick SPACE ID "words" [--apply]`; `./medium learn [--file TEST.tsv]` trains and scores; `./medium intend` tries the quick edit first.
- **Measured** on 448 sentences written by Codex that the model never saw and that were scored once (set C): it acts on 57.4%; right when it acts 96.9% (98.8% counting the same change as right); 0.7 to 1.8 wrong edits per 100 sentences; every behaviour request left to the agent; 32% of simple edits also left to the agent; edit read right over all sentences 80.8%. The first version, on set A: 88.8% right when it acted and a quarter of behaviour requests mistaken for edits.
- **Step 5 as built.** The preview is the kernel's exact result of the proposed operations, not the step-3 pixel network: it is exact and takes milliseconds. The learned part is the reading of the sentence.
- **Not done or not measured.** No preview while an agent works on a slow request; the effect of learning from confirmed edits; real people typing. The 70% line was chosen after seeing all three sets. Write-up: `research/quick-edit/README.md`.


## Dates (7 Dec 2026)

A one-brief trial (an invoices app, Codex, one run each) took 501 s as one HTML file, 904 s in React and 111 s in the engine. The engine's app showed "Paid this month $0": expressions had no date, so its builder worked the month out from `["time"]`, which is the window's clock, and got January 1970.

- `["today"]` is today's date on the person's clock as `YYYY-MM-DD` text, `["today", n]` that many days on; `["days", a, b]` the whole days between two dates; `["date", d, "short"|"long"|"month"|"weekday"]` writes one for people (`crates/kernel/src/date.rs`). `MEDIUM_TODAY=YYYY-MM-DD` fixes the day.
- The builder's prompt, `discover` and the guide say so, and say to show dates with `date`, never raw.
- Not done: a page that only shows `today` is not redrawn at midnight until something else changes.

## Looks against HTML (7 Dec 2026)

The HTML and React results of the same brief looked more finished than the engine's. Four causes were found; two are fixed here.

- **Type.** `"font": "serif"` (New York on macOS, drawn in the cut for its size; Georgia, Charter or DejaVu Serif elsewhere; sans where there is none) and `"spacing"` (extra pixels between letters, -4 to 40), in layout, drawing and the window's text editing.
- **`["tint", colour, share]`.** A colour made more see-through. Builders and the starter `chip` and `chart` parts made a wash by joining "24" onto a colour, which is refused when the colour already has alpha (`ink3`): in one trial that stopped "Save invoice". The parts now use `tint` (versions raised, so existing worlds pick them up).
- **Rules.** A list's sample holds what the request asks for, otherwise 6 to 8 (was 4 to 6). Builders are told to finish a page: one serif title or figure, small spaced capital labels, an initial tile per record, a line of context under a headline number, dates through `date`, search on a long list.
- **Same brief again, one Codex run:** 109 s (first run 111 s). Eight invoices, search, initial tiles, friendly dates, a correct "Paid this month"; filter, select, mark as paid and add all work.
- **Not done.** Builders get about a minute each and the picture critic stays off unless the audits find a problem. The page is one fixed screen with no page scroll. The suggestion card can sit on top of the application's own button.

## Three more gaps against HTML (7 Dec 2026)

- **A picture review on every build.** The critic now looks once at every finished build's picture; further rounds only while the audits find problems. `MEDIUM_CRITIC=off` skips it.
- **A page taller than the window.** The plan may set `tall` (700 to 1400): the root is then that high inside a window-sized `frame` that scrolls. The wheel moves the nearest scrolling region that has room, so a list that fits passes it on to the page. `audit` no longer reports what lies further down a scrolling region.
- **The suggestion card keeps off controls.** Where it goes is weighed by what it would cover, and anything pressed or typed into now counts three times a caption.
- Not done: the critic's picture of a tall page shows only its first screen.

## Cost, and how complete one prompt is (7 Dec 2026)

`python3 evals/cost.py LABEL --brief crm|agency|invoices --targets engine,html,react,python` builds the same brief once per target with Codex, one at a time under `nice`, sums each call's tokens, prices them (list price, changeable on the command line) and samples memory and CPU. Results, the built things and a `completeness.md` graded by hand against `evals/checklists/` are kept in `evals/results/cost/LABEL/`.

- **CRM, 15 requirements.** Engine 223 s, $3.47, 15/15. HTML 452 s, $2.19, 14/15. React 987 s, $4.56, 15/15. Python (standard library) 629 s, $3.04, 15/15. The engine is the fastest, not the cheapest: the critic's rounds cost more than they save at this size.
- **Agency system, 30 requirements.** HTML 722 s, $3.06, 30/30. The engine as it was: 404 s, $3.96, about 25/30, with one region left empty and a critic that ran out of time trying to fill it.
- **The chain, so that one prompt delivers.** The planner lists every separate thing asked (`needs`, each with its region); each builder is told its own. A builder that names something that is not there is shown the real state ids. A region left unbuilt gets a second builder once the others are done. The critic checks need by need, repairs small things and answers `missing`; `add_pass` gives those to finishers, one per part, all at once, and keeps a program only if it leaves no more problems. A builder stopped while still writing is asked for a compact program.
- **Same brief again:** 673 s, $4.21, every region built, 29/30 as built. The thirtieth, a search bar that is both a button and an input, did not take typing: the window now presses the button and then types into the one editable text it holds.
- **Not done.** On the larger brief the engine is no faster and no cheaper than one HTML file, and the HTML looks richer. 300 s of the engine's time was one region timing out three times; the compact retry has not been measured. One run each: small differences mean nothing. Next.js was not run (it is not in the npm cache).
- **One app on another's records.** In the rebuilt agency world, a second request for a team timesheet took 146 s and joined the company records `projects`, `team` and `time_entries`: hours logged in the first app were in the second when it opened.

## Looks against HTML, second pass (7 Dec 2026)

- **Timeout fix measured.** The agency brief again, one run: 251 s, $3.84, every region built, no builder out of time (was 673 s).
- **`meter` and `ring`.** Two starter parts: a thin progress bar that turns coral over 1, and a ring filled by a share with its figure in the middle. Builders are told a share is drawn, not only written; they used `meter` unprompted in the next build.
- **Empty bands.** After the critic, each leaf region is measured in a 1280 × 800 window; one with an empty band over about two fifths of its height (up to three, emptiest first) goes to a finisher, which adds figures, a breakdown and the latest records from the shared data inside one group shown only when the window is at least 700 high. A finisher's program is also checked at 1280 × 800.
- **What it cost.** A first version asked builders to fill their regions and had finishers add without the tall-window group: additions were cut off at 900 × 540 and refused, 654 s and $8.00. With the group: 447 s, $6.25, client detail and invoice list filled (`evals/results/cost/agency-2026-12-07e/screens/`). HTML was $3.06.
- **Not done.** That run filled two regions and the dashboard, third emptiest, stayed half empty; the limit is now three and has not been run. The engine costs about twice the HTML on this brief: two critic rounds, four repairs and the finishers. HTML's light, card-on-tint look and sidebar are taste the engine's theme does not copy.

## Where the money goes, and the AI as the judge (7 Dec 2026)

- **React, same 30-requirement brief:** 687 s, $3.27, complete in every flow exercised and polished. This, not one HTML file, is the comparison that counts.
- **The engine's cost by step** ($3.84 run): builders $2.56 (11 calls, each about 11,500 fresh input tokens and 2,000 out), the critic $0.97 for one round (it re-read the whole space with tools: 266,000 input tokens), plan $0.23, advice $0.08. Seven more builder runs were stopped before reporting usage (a second run started beside any builder still writing at 45 s): billed, and until now not counted. `evals/cost.py` now reports them.
- **Changed.** The critic gets a picture of every screen (`see` takes `screen`), runs no commands, and costs about $0.37 a round. The geometric empty-band rule is gone: the critic answers `improve`, up to three places it judges short of finished with what belongs there, and finishers design them from primitives. Builders are no longer told to use `meter` or `ring`. The shared start of the builder prompt comes first. A second run starts at 70 s, not 45.
- **Measured once with these:** 352 s, $4.93 plus about $0.80 of stopped runs. The critic ran three rounds ($1.10) and four finishers ran ($0.93; two of three improvements kept, the dashboard among them). One control is reported not working.
- **Did not work.** Putting the shared prompt first did not make Codex cache it: every builder still paid about 11,500 fresh tokens. Codex does not write a partial answer to its log, so a builder that is writing cannot be told from one that has stalled; the 70 s start is by the clock.
- **Open.** The engine is about twice as fast as React on this brief and costs about 1.7 times as much. Builders run on the person's largest model; the kernel checks every program, so a smaller model for builders (`MEDIUM_QUICK_MODEL`) is the main lever and is untried.

## Two tiers of model, and records by name (7 Dec 2026)

The person asked for a strategy, not a tweak: one model for the thinking, small ones for the execution,
the large one as reviser, and an engine that is easier to write for.

- **Tiers.** `MEDIUM_BUILD_MODEL` names a smaller model for builders and finishers. The planner, the critic
  and the advice stay on the person's model. A builder whose program the engine refuses twice, or that runs
  out of time twice, moves up to the planner's model; a region left unbuilt and a finisher's second try go
  there directly. Each call writes its model beside its log (`.model`), and `evals/cost.py` prices each call
  at its own model's list price (`--build-model` runs the trial with tiers).
- **Forms with one meaning are taken as meant** (kernel): `["sum", list, "r", expr]`, a theme colour by name
  (`"color": "blue"`), and plain values whose first is no operator as a list. A first value that could be a
  misspelt operator is still refused, with the way to write a list.
- **Records by field name** (kernel): the shape the planner declares is now the vocabulary.
  `["get", record, "tasks.hours"]`, `["with", record, "tasks.done", true]`, and `["@", "ui", "mode"]` for a
  state holding one row are rewritten to positions as a batch comes in; an unknown name is refused with the
  names the shape has. In the last run builders wrote over 300 named reads and 27 positional ones.

Agency brief, one run each, list prices read from the provider's page that day (astra 10/1/50, 6.2-sol
2/0.10/10, luna 0.10/0.01/0.50 per million fresh, cached, output):

| Run | Builders on | Seconds | Cost with stopped runs | Moved up to the large model | Repairs |
|---|---|---:|---:|---:|---:|
| React + Vite (reference) | astra | 687 | $3.27 | | |
| `f`, before tiers | astra | 352 | about $5.70 | | |
| `g-luna` | luna | 330 | $2.37 | 7 builders, 1 finisher | 13 |
| `h-luna` (after the easier forms) | luna | 490 | $4.10 | 8 builders, 4 finishers | 10 |
| `i-sol` | 6.2-sol | 340 | $2.04 | 1 finisher | 3 |
| `j-sol` (with records by name) | 6.2-sol | 423 | $2.47 | 1 builder | 2 |

Every tiered run ended with no region unbuilt, no need reported missing and no layout problem; `h-luna`
ended with one control not working, the others with none. None was clicked through against the 30-item
checklist by hand. Luna is too uneven (its cost is the large model rescuing it); 6.2-sol holds. In the sol
runs the large model is now most of the bill ($1.00 and $1.59 of about $2), and most of that is the critic
when it takes three rounds: that is the next thing to bring down. Run-to-run spread is large (a plan with
fewer, bigger regions costs more), so one run each is a direction, not a figure.

## Tiers for both agents, nothing cut at an edge, soft edges, and region contracts (7 Dec 2026)

- **Tiers by default, either agent.** Thinking (plan, review, and whatever defeated a builder): Claude `opus`,
  Codex the person's own model; `MEDIUM_THINK_MODEL` overrides. Building: Claude `sonnet`, Codex `gpt-6.2-sol`
  when the person's Codex lists it; `MEDIUM_BUILD_MODEL` overrides (`default` = same as thinking).
  `MEDIUM_MODEL` still names one model for everything.
- **Cut content.** A scrolling box inside another was clipped only by the inner one, so its content showed
  past the section's edge: the renderer now clips by every scrolling box around it. A short label (24
  characters or fewer) that ends in an ellipsis is reported by the audit, measured with its real face.
- **Soft edges.** Where a scrolling box's content runs on past its top or bottom, the edge fades into the
  surface behind it over 18 px. Section panels the engine makes, and the `panel` part, have a soft shadow.
- **Region contracts** (from the Interpretable Context Methodology, github.com/RinDig/icm-architect: a stage
  names its inputs and what it must not load). The planner lists each leaf's `reads` and `writes`; its
  builder is shown those data in full and the rest by name and fields only. Not enforced, and its effect on
  cost is not measured.
- **Measured.** Codex, agency brief, default tiers, before contracts (`agency-2026-12-07k-default`): 394 s,
  $2.62 with stopped runs, 2 repairs, nothing unbuilt, no need missing, one control of 55 not working;
  four screens in `screens/all.png`, nothing cut. Claude, a small reading list with contracts: 116 s, plan
  and review on opus, six builders on sonnet, one finisher moved up to opus, no problems, 15 controls working.

## The internal organisation: the company as a place and as data (7 Dec 2026)

The person chose the case to aim at: an organisation whose people build what it runs on, inside this world.

- **The company is data.** `Store::company` gives four lists with shapes: `company_apps` (id, name, kind,
  about, parts, records, staff), `company_records` (name, about, rows, used_by, fields), `company_staff`
  (title, app, app_name, status, last, rhythm) and `company_work` (who, app, what: the last eight builds).
  A state whose `source` is one of those names is kept current wherever files and connectors are refreshed
  (`refresh_company`, from `refresh_ports`). `./medium company` prints them.
- **The Company screen** (`worlds/company.json`, 59 entities of ordinary primitives over those four states)
  is made the first time something is built, with a "Company ↗" door on the Observatory. It is a space
  like any other: a person or an agent can change it, and it is not made again while it exists.
- **A computed destination.** `["go", expression]` opens the space the expression names, so a row of a
  directory opens its application. The audit follows it too.
- Seen in the real window on a copy of the agency world: the door, the screen (1 application, 6 shared
  records, 1 staff, 48 rows kept), and a click on the application's row opening it. Layout and behaviour
  audits clean at three sizes.
- **Not there yet, and what an organisation needs next:** people (the world knows one human and the agents;
  there are no members, so no "who built this" for a person, no roles, no per-person permissions), the
  bar shows the space id `company` rather than a title, and nothing here rewards use.

## Members: who is in the organisation, who is seated, who built what (7 Dec 2026)

- **Members and a seat** (`crates/store/src/people.rs`). A member has a name and a role (owner, builder,
  viewer). One is seated: the person at this window now. The first member added is the owner and takes the
  seat. A world with no members works as before.
- **Roles.** With someone seated: a viewer uses applications (presses, and values typed, switched or
  chosen) and can neither ask for a build or a change (`add_ask`) nor alter what an application is made of
  (a commit by the person that is more than presses and values); only an owner adds members, changes
  roles or removes one, and there is always an owner. Agents' own commits are not held back: they work for
  whoever asked. A seat is taken, not signed in to, so this is order among people who share a machine and
  trust each other, not security.
- **Credit.** The seated member is on record for each application they asked for (`built`) and for what
  they do in applications (`act`, one per commit by the person). `company_apps` gained `by`;
  `company_people` is a fifth list (id, name, role, built, acts, apps, here).
- **On the Company screen**: a People panel. A press on a member's row takes the seat; a name typed and
  Add adds a builder. Both write an ordinary state (`company_seat`, `company_new_member`) that the engine
  reads on its next refresh, answering in `company_notice`; the engine remembers what it last wrote there,
  so a different value is known to be the person's press. The door on the Observatory is put back if the
  home screen is remade.
- Commands: `members`, `member add NAME [ROLE]`, `member role ID ROLE`, `member remove ID`, `seat [ID]`
  (not offered to agents over MCP).
- Seen in the real window on a copy of the agency world: sitting as the viewer by a press, the viewer's
  attempt to add a member refused with the reason shown, the owner seated again, a member added from the
  screen, and two actions in the agency app credited to the owner. From the command line: a viewer's
  `ask` and a structural change refused.
- Not done or not verified: `built` credit after a real build (covered by a unit test only, no build was
  run), changing a role or removing a member from the screen (commands only), a seat per window (there
  is one seat per world), and the bar still shows the id `company`.

## Standing: points, levels, days in a row and badges (11 Dec 2026)

Asked for: the gamification, so that people keep using what the organisation builds.

- **Scored from the record, not from a new game.** `Store::standings()` reads the credit that members
  already made: 50 points for an application asked for, 1 for each thing done in an application (at most
  20 a day, so pressing one button all day earns nothing), and 2 each time *someone else* does something
  in an application you built. The last is the one that matters to an organisation: it pays for building
  what others use.
- **Levels**: Newcomer 0, Regular 20, Maker 75, Craftsperson 200, Pillar 500. **Days in a row** come from
  a new `day` table (one row per member per day at work); the run counts if it reaches today or yesterday,
  and the longest run is kept. **Badges**: First app, Three apps, In use (others used what you built ten
  times), Five days running, Hundred actions.
- **As data**: `company_people` is now ordered by points and carries points, level, streak and badges;
  `company_standing` is one row for the seated member with the progress through the level and the next
  goal. A level reached or a badge earned is said once in `company_notice`.
- **On the Company screen**: a card beside the title for whoever is seated (level, points, a bar to the
  next level, the streak, the distance to go), and each person's row shows level, points, streak and
  badges.
- **A screen that keeps up.** The Company screen was made once and never again, so a world made earlier
  would not have gained the card. `Store::company_screen` now remakes the parts the engine ships when the
  engine has newer ones (the window does this within seconds of opening); parts added under other names
  stay. A change someone made to one of the shipped parts is lost at that moment.
- Command: `standing` (everyone's standing, and the rules).
- Checked: unit test of points, the daily cap, use by others, order, streak and longest run; all tests
  pass. On a copy of the real world: the old Company screen was remade with the card, layout audit 0
  problems at three sizes, and the picture shows nothing cut with made-up credit (98 points, Maker, two
  badges).
- Not done or not verified: not clicked through in the real window (the path from a press to credit was
  seen there before this change, not after); what was done before today has no day on record, so only
  builds and use by others count from the past; the numbers (50, 20, 2, the level marks) are a first guess
  with no use behind them; with two seats on one trusted machine, points for use by others can be made up
  by switching seats; nothing is won beyond the standing itself.

## The world in a browser, a seat per person, and a view of one's own (11 Dec 2026)

Asked for: the things that would make this useful to an organisation and not to one person at one window.
The three that stood in the way were taken together, because each needs the others.

- **`medium serve [--port N] [--lan]`** (`crates/medium/src/web.rs`, no new dependencies). The engine
  draws each screen itself and sends the picture; the browser sends back presses, typing, scrolling and
  the pointer. So a browser shows exactly what the window shows, with nothing installed, on any machine
  or phone that reaches it. A frame takes about 50 ms here. A bar at the foot has Home, the name of the
  place, a box to ask for an application or a change (it runs the same `ask` the window runs, one at a
  time), what the agents are doing, and who you are.
- **A seat per browser, by a link.** `medium invite ID` prints a member's link (an owner hands them out;
  `--fresh` replaces one and ends the browsers that came in by the old one). Opening it sets a cookie;
  from then on that browser acts as that member: their role holds, what they build and do is credited to
  them, and the Company screen shows their own standing. A world with members serves nobody without a
  link. A world with no members is served to this machine only, and `--lan` is refused for it.
  `MEDIUM_SEAT=ID` does the same for a window or a command.
- **A view of one's own.** Which screen an application is on, what is selected, a form half filled in:
  these are states in the world, so two people in one application moved each other around. For a member
  who came in by a link, `Store::commit_own` now splits what an action does: lists (the organisation's
  records), any company record (`"shared": "name"`), anything fed from outside and a worker's status change in
  the world for everyone, exactly as the action says; every other state the action sets is kept for that
  member alone (table `own`) and laid over the world when their screen is drawn. Typing into one's own
  field writes no revision at all. When the world later changes a value under a member's own one (an
  agent rebuilt the screen, a worker answered), the world's wins.
- **Safety, as far as it goes.** Listens on 127.0.0.1 unless `--lan`. Links are 24 random bytes, the
  cookie is HttpOnly and SameSite=Strict, requests and bodies are size-limited, at most 48 requests at
  once, one build at a time, and a build started from a browser stops with the server. Traffic is plain
  HTTP: `--lan` is for a network the organisation trusts, not the internet. A link is a key and nothing
  else: there are no passwords.
- Checked, all on a scratch copy of the real world: in a real browser, the home screen, opening an
  application, changing screens, typing in a search box (the list filtered) and scrolling a list; by
  requests, no link and a bad link refused (403), a viewer's ask refused with the reason, a viewer
  shown their own standing on the Company screen, and two members on different screens of the same
  application at the same moment (`docs/pictures/web-member-ana.png`, `web-member-second.png`). Unit
  tests: links and acting as a member; two members sharing a list while keeping their own screen and
  field. All 70 tests pass.
- Not done or not verified: no build was started from a browser (it would have spent quota; the refusal
  was seen, the start was not); nothing was tried over a real network or on a phone, and below 900 points
  wide a screen is shrunk, not rearranged, so on a phone held upright it is small; things that move on
  their own (`tick`: games, clocks) do not run in a browser; dragging, menus (`over`), key shortcuts,
  dropping a file and choosing a file are the window's only; the window on the machine itself still
  writes its view into the world, so it is the one place that is not private; a number meant for
  everyone that an action sets (a shared target) is now each member's own unless it is a
  company record (`"shared": "name"`); builders are told so in the guide, and no build has been run since; roles are still changed from the command
  line only.

## The browser catches up with the window; roles on the screen (11 Dec 2026)

- **Dragging** in a browser: a pointer that comes down on something with `drag` (or within a few points
  of it: a finger is wider than a knob, and a slider's filled part lies over its track) drags it, with
  the same `activate` and `pointer` the window sends. **Key shortcuts** (`keys`) work as in the window.
- **No revision for what is only one's own.** `commit_own` now writes to the world only when something
  other than the member's own states changed. Going to another screen, typing, moving a slider: nothing
  is written for anyone else, and the history holds what happened to the organisation's records.
- **Roles and removal on the Company screen.** An owner presses a member's role to change it (viewer,
  builder, owner) and a cross, then "Remove?", to remove one. Like seat and add, these write a state the
  engine reads (`company_set_role`, `company_remove`); what was asked is done once, with the rights of
  whoever pressed, by whichever window or server notices first (a claim in `shown`). The server keeps
  the company's data current too, so none of this needs a window open on the machine.
- Checked in a real browser on the scratch world: a slider dragged to 76 and reset with its key; the
  role of a member changed from the Company screen ("Ana is now a builder"); the cross asks before
  removing. The Company screen: layout and behaviour audits, 0 problems. All 70 tests pass.
- **One real build from a browser**, on Codex, in the scratch world: a member seated by her link as a
  builder asked for a tip calculator from the bar. Built in 82 s (planner 16 s, three builders, one
  repair, one critic round, 0 problems, 4 of 4 controls working), credited to her and not to the member
  seated at the machine (`by Ana`, 50 points, the badge First app). Another member then used it in a
  real browser: typed the bill, dragged the tip slider, added a person, and the sums were right
  (120 at 29% is 34.80, 154.80 in all, 77.40 each); his use counted towards her standing
  (`docs/pictures/web-built-from-browser.png`). Its cost was not measured.
- Still not done or not verified: a real network and a phone; things that move on their own (`tick`);
  menus (`over`), dropping or choosing a file; the machine's own window still writes its view into the
  world; removal was taken as far as "Remove?" and not confirmed in the browser (the store's removal is
  unit-tested).

## Menus and moving things in a browser; the window's view is its own too (11 Dec 2026)

- **Simulated time in a browser.** A space with `tick` behaviours is stepped in each tab's own copy of
  the world, as the window does in its own: nothing is committed, and anything the person does starts it
  again from the world as it then is. The page asks for frames about fourteen times a second while a
  space ticks, about three times while it only reads the clock, and not at all while the tab is hidden.
- **Menus.** A press outside an open popover closes it, by the same rule as the window (the state its
  `show` reads is put back).
- **The window keeps its own view.** `keep_own_view` makes the window do what a browser does: with a
  member seated, the screen showing, a selection or a field being typed is theirs and the world keeps
  the values it was built with. So no seat writes its view into the world any more, and agents read an
  application as it was made, not as the last person left it. With nobody seated the window works as it
  always has.
- Checked on the scratch world: in a real browser, a ball moved by `tick` at the right speed, and a
  dropdown opened, chose and closed on a press outside; requests took 18 to 30 ms. In the real window,
  a press on another screen moved the seated member there while the world's own value stayed
  (`screen`: contacts in the world, followups for the member). With `--lan`, over this machine's
  network address: no link 403, a frame at double density in 52 ms. All 70 tests pass.
- Not done or not verified: another machine or a phone on the network (only this machine's own network
  address was tried); dropping or choosing a file in a browser; narrow screens are shrunk, not
  rearranged; undo in the window does not undo a change to one's own view, since it writes no revision.

## A phone, who is here, a welcome and a file (11 Dec 2026)

- **Narrow browsers.** A screen is laid out for 900 points across. A narrower browser no longer shrinks
  it to fit: it is drawn at least 760 points wide (about 84% size) and the page pans sideways, while a
  drag up or down still scrolls the list under the finger.
- **Who is here.** Each browser and the window note that their member is here (`seen`, at most every
  twenty seconds). `company_people` gained `online`, the Company screen shows a dot beside those here
  in the last minute and a half, and the bar in a browser says how many others are.
- **A welcome.** The first time a browser comes in by a link, the bar greets the member by name and
  says what their role lets them do.
- **A file with a request.** "+ File" in the bar, or a file dropped on the page, is kept beside the
  world (`uploads/`, up to four of 8 MB, under a name the server makes) and goes with the next request
  as `ask --file` does from the window. A viewer may not attach.
- Checked on the scratch world: two members each told "1 other here" and both marked online in the
  company's data; a file with a path in its name was kept as `evilname.csv` inside `uploads/`; at a
  phone's size (375 by 812, emulated in the browser pane) the tip calculator was readable, 760 wide and
  panning; the Company screen's layout audit, 0 problems. All 70 tests pass.
- Not done or not verified: no request was sent with a file attached (the attach was seen, the build
  from it was not); the phone was an emulated size, not a phone, and panning by touch was not tried;
  the welcome was not seen on screen.

## One command, a link from the screen, plain words (11 Dec 2026)

- **`medium start [NAME] [--port N] [--lan]`**: makes NAME the first member and owner when the world has
  none, makes the Company screen, serves the world and opens it in this machine's browser, seated
  (`MEDIUM_NO_OPEN` leaves the browser alone).
- **A member's link from the Company screen.** An owner sees "link" on each row. In a browser the press
  copies that member's link (or shows it to copy where the browser will not allow copying, as over
  plain HTTP on a network); the link goes back to the owner who pressed and is never written into the
  world, where every member would read it. In the window it says which command prints it.
- **Plain words in the bar.** It shows what the agents say they are doing, not the engine's counts of
  objects changed.
- **README**: a section for a team, from the one command to a colleague's link.
- Checked on fresh and scratch worlds: `start "Dana Reis"` on an empty world gave an owner, a served
  world and a Company screen with her on it and marked here; the link press returned her link and wrote
  no revision; the Company screen's behaviour audit, 0 problems. All 70 tests pass.
- Not done or not verified: the browser was not opened by `start` (run with `MEDIUM_NO_OPEN`, so as not
  to open windows on the person's machine unasked); copying to the clipboard was not seen in a real
  browser, only the link coming back.

## The home prompt in a browser (11 Dec 2026)

- Found by the person on first use: the home screen's "Start by typing…" box and its suggestions did
  nothing in a browser, because parts with the role "ask" open the window's own ask box. In a browser
  they now put the cursor in the bar at the foot (with a suggestion's words already typed in), the bar
  is ringed while it has the cursor, and "/" goes there from anywhere.
- Checked in the browser pane on the scratch world: a press on the box, then typing, landed in the bar;
  a press on "A habit tracker" filled the bar with its request. The words appear in the bar, not inside
  the box that was pressed.

## The request is typed in the middle, and no bar (11 Dec 2026)

- The person did not want the bar at the foot that the browser had gained: the request belongs in the
  home screen's prompt, as in the window. The bar is gone. A press on the prompt (or `/`) now types
  inside the card drawn there; a suggestion fills it; Enter or the card's arrow sends, Escape closes.
  On an application `/` or "Change this app" brings up a card of the same shape. What stays outside the
  world is two small pills: a way home with what the agents say, and "Change this app".
- For speed in Safari: a screen is painted to a canvas from a decoded bitmap, not swapped in as an
  image, and each reply leaves in one write without waiting to be coalesced. `#perf` on the address
  times the browser and tells the server's terminal.
- Checked: in the browser pane, typing in the home prompt, a suggestion, Escape, and the card on an
  application. Safari on this machine, 1444 by 719 at 2x, after the change: a screen fetched in 46 ms
  and painted in 17 ms, the pointer answered in 29 ms (medians of 12). All 70 tests pass.
- Not verified: no figure was taken in Safari before the change, so how much faster it is was not
  measured; nothing was sent from the new prompt (it would start a build); the arrow's press; a phone.

## What the window draws over the world, in a browser (11 Dec 2026)

- The person found the select in the home prompt dead, "and a lot of things". The cause was one thing:
  the window draws its own controls over the world, and a browser had none of them. Now it has:
  - **who builds**: the select in the home prompt (and in the card on an application) opens a menu of
    Auto and the installed agents, and the prompt shows the choice;
  - **suggestions**: a chip with their number for the space in view; opened, a card with the buttons,
    an answer in the person's own words, its fields, Skip, and the next one;
  - **workers asking to run**: a card with Allow and Don't allow for an owner, in that worker's
    application. One that would build or work on files is allowed only from a browser on the machine
    that serves the world;
  - **Stop** beside the note while something is being built.
- A secret typed into a suggestion is taken only from a browser on the serving machine, so it does not
  cross a network in the clear; it is kept there as the window keeps it.
- Checked on the scratch world: every visible control of seven spaces pressed through the server
  (57 controls, 0 dead); in the browser pane the menu chose an agent and the prompt showed it, a
  suggestion was skipped (3 to 2), a worker was refused (2 to 1). All 70 tests pass.
- Not verified: taking a suggestion and Allow (each starts an agent), Stop on a running build, a
  secret field, and controls on screens that need scrolling or another screen to reach.
- Still only in the window: undo, deleting and sharing an application from the home screen, accepting
  or rejecting a proposal, the activity drawer, and edit mode.

## Undo and deleting an application, in a browser (11 Dec 2026)

- **Undo** (beside the way home, and Cmd/Ctrl-Z) takes back the last change a person or an agent made,
  for a builder or an owner. The engine's own upkeep after a change (the company's figures) is passed
  over: taking that back, as the first attempt did, undid nothing the person could see. Pressed again,
  it brings the change back. What is only a member's own view is not a revision and is not undone.
- **Deleting an application**: an owner sees a bin on an application's card among "Your apps" while the
  pointer is on it; it asks once, then the card and the space go in one change, which Undo brings back.
  The home screen, the company and the examples cannot be deleted this way.
- Checked on the scratch world: a builder refused, the company refused, an application deleted and
  brought back through the server; and in the browser pane the bin, the question, Delete, then Undo.
  All 70 tests pass.
- Not done: sharing an application, proposals, the activity drawer and edit mode are still only in the
  window.
- Later the same day: on a phone, a finger held still on an application's card (about half a second)
  asks the same question; a short tap still opens it. Cmd-Z checked with a real key press: it brought a
  deleted application back.

## Sharing an application, in a browser (11 Dec 2026)

- **Where**: a share button beside the bin on an application's card (for builders and owners), "Share"
  in the pill at the foot inside an application, and on a phone a finger held on a card, which opens the
  same card with Delete at its foot for an owner.
- **What**, as in the window: publish to GitHub or update it (an owner's, since it uses this machine's
  GitHub sign-in; it runs on the server and the card counts the seconds), copy the link once published,
  save the application as one file, and copy a picture of it (pasted from the clipboard where the
  browser allows it, downloaded where it does not, as on a network address without https).
- The file and the picture come from the server as downloads (`/share?space=…&what=file|picture`), for
  whoever may build; the home screen is not an application and is refused.
- Checked on the scratch world, with GitHub's command line replaced by a stand-in: the card, a file
  and a 1600-wide picture, a publish with its timer and then the link; a builder may share and download
  but not publish or delete, and does not see the owner's note on how the publish went. All 70 tests pass.
- Still only in the window: proposals, the activity drawer and edit mode.

## Proposals, in a browser (11 Dec 2026)

- An agent's pending proposal shows as a card at the right: who proposes, what, and in which application
  when it is another one, with Accept, Reject and (for another application) Open. Builders and owners
  decide; the proposals of the application open come first. The window's faint preview of the proposed
  change in place is not drawn in the browser.
- Checked on the scratch world: a proposal made under `policy … ask` showed on the home screen, Open went
  to the application, Accept applied it and the card went.

## The Meridian theme (11 Dec 2026)

- The starter palette is Meridian's: Night (`#0a151b` ground, `#e6e9ea` ink, `#f25c1f` signal) and, in the
  light theme, Paper (`#faf9f7` ground, `#0a151b` ink). `light_of` maps each of the 13 theme colours to its
  Paper value, and keeps the old pairs for worlds still on the old palette. The seed world and its builder
  carry it; an existing world takes it with 13 `define` operations, which Undo takes back.
- The home screen in Meridian: a Newsreader-style serif headline (the system's New York on the canvas), a
  prompt with no shadow, square corners (6 on cards, 4 on chips); a new application's card is made square.
- The browser page: Meridian's colours as CSS variables for each theme, Instrument Sans and Newsreader served
  by the engine, hairlines in place of shadows, uppercase tracked labels on buttons and the pill, a serif
  title on every card. A sun or moon in the pill switches theme for that browser, which otherwise follows
  the system; the server draws the screen with `lighten` for that tab only.
- Motion: a new screen or theme cross-fades over 380ms, any other change eases in over 180ms (a hover, a
  press), screens that move by themselves are drawn as they come; cards rise in, dialogs lift and fade, the
  busy dot breathes. All of it stops under `prefers-reduced-motion`.
- The window takes its chrome from the world's theme, so it follows; its own orange is Meridian's signal.
- Not done: the canvas still sets text in the system's faces (the fonts come as woff2, which the renderer
  cannot read); capabilities and apps already built keep their own corner radii.

## Meridian's fonts on the canvas, and Lineicons (11 Dec 2026)

- The engine draws text in Instrument Sans and Newsreader, built in from Google Fonts' variable files (OFL;
  `crates/render/fonts`): every weight, and Newsreader's optical sizes. Mono, symbols and scripts they lack
  still come from the system.
- Icons: 122 of the 178 names are now Lineicons (MIT), drawn filled; even-odd cut-outs are turned so they
  fill by the nonzero rule (`medium_render::icon`), and a few are mirrored (chevron-right). The 56 names its
  free set has no match for (bot, brain, wifi, info…) keep their Lucide line, drawn at 1.5 to sit with them.
  The names did not change, so every app and agent keeps working. The browser page's own buttons take the
  same icons from the engine.

## One outline, gliding scroll, a phone-wide home and Tribe's colours (11 Dec 2026)

- The home prompt had two outlines on top of each other (its card inside its box); under a hovering pointer, or a
  finger on a phone, the inner one lit and showed as a double border, and the window's composer drew 22-point
  corners over the 6-point prompt. Now the box alone has an outline (lit on hover), the card sits a hairline
  inside it, and the window's composer is drawn to the same shape.
- Scrolling glides, as Lenis does on the web: the wheel sets where to go and each frame covers part of the way
  (window: in its frame loop; browser: one step per frame the server returns, without the cross-fade, and a flick
  of a finger carries on). Reduced motion scrolls at once. A wheel over empty space scrolls the page around it.
- In the browser the home screen is laid out for the width it has, down to 560 points, so a phone shows it whole;
  applications keep their frame and pan as before.
- Colours tuned to Tribe's tokens (tribe.ai): ink #06141b, paper #fafaf8, warm neutrals, orange #ff7c0f, cyan
  #65d9ee, yellow #fede59. 127 icon names are now Lineicons; 51 keep Lucide.
