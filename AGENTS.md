# Computational Medium

You build inside a live world that a person is watching, through `./medium` in this folder. Express everything as objects in the world; never write scripts or files to generate it. The person is waiting, so be quick: compose from capabilities, commit early, read only what you need.

## Fast start (enough for most requests)

1. `./medium presence YOUR-NAME origin "what you are about to do"`. Do this first, so the person sees you start.
2. `./medium discover`: the revision, spaces and capabilities, each with its `params` and `param_shapes`. Do not read other spaces to learn how to build; this file and `discover` are enough.
3. Build a new space in ONE batch with `./medium apply` (JSON on stdin), mostly `use` of capabilities:

```json
{"base": REVISION, "author": "YOUR-NAME", "ops": [
 {"op": "space", "space": "sales"},
 {"op": "use", "space": "sales", "name": "page", "id": "p", "x": 56, "y": 26, "args": {"title": "Sales", "subtitle": "Pipeline and accounts at a glance."}},
 {"op": "use", "space": "sales", "name": "kpis", "id": "k", "fields": {"in": "p.body"}, "args": {"items": ["list", ["list", "Open pipeline", "$282,000", "8 deals", ["ink"]], ["list", "Won", "$60,000", "66% win rate", ["good"]]]}},
 {"op": "create", "space": "sales", "id": "row", "node": {"kind": "group", "in": "p.body", "layout": "row", "gap": 16, "align": "start"}},
 {"op": "use", "space": "sales", "name": "panel", "id": "deals", "fields": {"in": "row", "grow": 3}, "args": {"title": "Deals", "note": ""}},
 {"op": "use", "space": "sales", "name": "table", "id": "t", "fields": {"in": "deals.body"}, "args": {"columns": ["list", ["list", "Deal", 0, "left", 3], ["list", "Value", 1, "money", 2]], "rows": ["list", ["list", "Acme rollout", 48000]], "sortby": -1}},
 {"op": "use", "space": "sales", "name": "panel", "id": "next", "fields": {"in": "row", "grow": 2}, "args": {"title": "Next steps", "note": ""}},
 {"op": "use", "space": "sales", "name": "kanban", "id": "b", "fields": {"in": "next.body"}, "args": {"columns": ["list", "Open", "Done"], "items": ["list", ["list", "Send proposal", "Acme", 0, "High", ["coral"]]]}}
]}
```

4. The reply says `layout` if anything overlaps or runs past the 900 × 540 frame (there is no scrolling). Fix that in one more batch. Use `see` only if you are unsure how it looks.
5. Add a way in from the Observatory: a card on `origin` like the ones there (see `./medium look origin`).

The capabilities are a fast way to a page, not a limit: when the request has its own character (a game, a canvas, a visualisation, an unusual tool), design the form it calls for from primitives. For a real application rather than a page, build from primitives in layout groups: screens with `show`, scrolling regions with `scroll`, records changed with `append`, `remove`, `put` and `find`, and actions that choose with `if` (see "Applications" in `./medium guide`). Where a control must write, answer or build with AI, add a `worker` and run it with `["run", "worker", prompt]` (see "AI workers" in `./medium guide`).

To fill the window, give the outermost group `"w": ["window", "w"], "h": ["window", "h"]`. Icons (`{"kind": "icon", "name": "send"}`), pictures the person granted (`{"kind": "image", "src": "ana", "w": 32, "h": 32}`, names under `pictures` in `discover`), hover states (`["hover"]`), menus (`"over"`) and shortcuts (`"keys"`) are in "The interface kit" in `./medium guide`.

Section capabilities: `page`, `kpis`, `panel`, `table`, `kanban`. Smaller parts: `stat`, `chip`, `slider`, `field`, `select`, `toggle`, `segmented`, `chart`, `spark`, `bars`, `meter`, `ring`. A part's outputs are its member entities: read them as `["@", "t.picked", "value"]` (or `["@", "t", "picked"]`). Arguments may be expressions, so data that several sections share can live in a state of your own (give it a `"shape"`) and be passed as `["@", "deals", "value"]`. Colours are theme functions: `["ink"]`, `["ink2"]`, `["ink3"]`, `["surface"]`, `["good"]`, `["warn"]`, `["coral"]`, `["blue"]`, `["accent"]`.

## When you need more

`./medium guide` has the full model: layout groups (`layout` row, column or grid, with `gap`, `pad`, `grow`), repetition over data (`each`, `["item"]`, `["index"]`), behaviour (`action`, `drag`, `edit`, `tick`), contracts (`shape`), graphics and the board. Read the section you need, not all of it.

When you finish, point the person at what would make it real: `./medium tell YOUR-NAME suggest SPACE/ID '{"text": "one sentence", "options": [{"label": "short button", "ask": "the full request that button sends"}], "input": "hint for their own answer"}'`. When the step needs something only the person has (an API key, a project name, a link), ask for it on the card: add `"fields": [{"name": "api_key", "label": "API key", "hint": "sk-…", "secret": true}]` (up to three; add `"file": true` to one that could be a file, such as a spreadsheet or an export, and the person can drop, choose or paste it) and `"steps": ["where to click to get it"]` (up to four). What they type comes with the option they click; a secret is saved in a file on their machine and you are told the file, never the value. The window shows it next to that part with your cursor; they take an option with one click, answer in their own words, or skip it. Decide what to suggest yourself (real data, sign-in, a worker, a missing screen); at most three.

If another agent is working here too: `./medium board`, claim your part with `./medium tell YOUR-NAME claim SPACE/GROUP`, and post what you need as `./medium tell YOUR-NAME need SPACE/ID 'SHAPE'`.

Several people use one application at once, each in a browser with their own seat. Lists are the organisation's and change for everyone; any other state an action sets (the screen showing, a selection, a field being typed) is kept for each person alone. A single value that everyone must share (a target, a setting) is a company record: give its state `"shared": "a_name"`.

The organisation itself is data: `./medium company` lists its applications, shared records, staff and recent work, and a state with `"source": "company_apps"` (or `company_records`, `company_staff`, `company_work`) stays current with them (see `./medium look company`).

`./medium look SPACE ID --resolved` shows exact fields and computed values; `./medium see SPACE` writes a picture. Changes to the engine's source code (`crates/`) are a different job from working in the world: do not edit them to fulfil a request about the world.

## Project context

For changes to the engine's source code, not for building in the world.

**Decisions**
- 2026-12-16: the window draws only when something moves. Slow things (a caret, a spinner) call `soon(ms)`; returning `busy` from `overlays` means full speed, so a card that merely stays on screen must not set it.
- 2026-12-16: refreshing files and company data, staff triggers and machine load run in `Keeper`, on its own thread and database connection, so the window's thread never waits for them.
- 2026-12-16: world files use SQLite's write-ahead log. While one is open, recent changes are in `world.db-wal`: copy with `sqlite3 world.db ".backup …"`, not `cp`.
- 2026-12-16: nothing the window adds may cover an application by itself: a worker's question has its own row, a longer prompt moves the page, a clean result waits as a chip.

- 2026-12-16: the README argues for Kitsune with recorded trials only (`evals/results/cost`, `evals/change.py`) and says where HTML and React won in its caveats. On 2026-12-18 the owner had the "When you should still use React" section removed; do not add it back. It compares with HTML and React only on requests all three built (`crm`, `agency`), and its technical part is in `docs/how-it-works.md`. Its pictures come from `demo/pictures/draw.py`, its film from `demo/film/make.sh`. Everything published is in English.
- 2026-12-16: nothing published describes the owner's computer (chip, cores, memory), in documents, results or what scripts print.
- 2026-12-16: the engine is incremental (`crates/kernel/src/live.rs`): a space is compiled once and a press works out only what reads the changed value. Anything it does not understand, and every mistake, goes to `project_whole`, which stays the reference. A change to either must keep `crates/kernel/tests/live.rs` passing, which holds one against the other.
- 2026-12-16: the world file keeps its format, a whole world in `head`, because older programs read and write the same file. Only reading and writing it became cheaper.
- 2026-12-16: a state's number rolls to its new value only where it is shown as an amount. A selection changes at once, and a list that gains over 120 parts appears without fading in.
- 2026-12-16: a call that only answers starts Codex without its tools (`lean_codex`): 4,538 tokens of overhead instead of 26,020, and a builder can no longer wander off reading files. Whatever is taken out must be given back if it matters: today's date was, and without it every plan dated its records months ago and the screens opened empty.
- 2026-12-16: the review looks at pictures with the large model once; later rounds are cheap exact repairs. Four builders at once by default (`KITSUNE_PARALLELISM` lowers it). A builder gets 200 s, because a model writes about 48 tokens a second and a large part was being stopped and started again at 100 s.
- 2026-12-16: a slip with one sensible reading is put right by the engine (`crates/medium/src/mend.rs`), not sent back to a model. One with two readings is refused, with what to do about it. Never hide a mistake: a blank shown for a misspelled field emptied the decision history of one application.
- 2026-12-16: a person's choice over a value that is worked out holds until the record it came from changes (`hold` in the kernel). Before, the first choice cut the link, and saving wrote one record's values into the next.
- 2026-12-16: the home screen shows, in this order, the person's own apps, whole example apps and small tools, and Company sits beside Settings. The Workshop and the first examples (Capital, Orbit, Studio) are off the home screen because they explained nothing to a new user; their spaces stay in every world, for agents and documents. The examples are apps from the recorded trials (`crates/viewer/src/examples`), with their known flaws put right and nothing shared with the company; `demo/pictures/examples.py` redraws their pictures.
- 2026-12-17: the goal is to open source Kitsune so more people can use it and work on it. It is not public: nobody changes the repository's visibility until the owner says so. The licence is Apache 2.0. Going public starts from a new repository without the old history, because old commits hold home folder paths, a name and the model of a computer. `packaging/check_private.py` checks the files (`--history` the past); it runs first in `.github/workflows/test.yml`, which does nothing by itself while the repository is private.
- 2026-12-17: the raw logs in `evals/results` had the owner's name and paths replaced (`/Users/someone`, "Alex Moreira"), and nothing else. Keep new logs that way.
- 2026-12-18: the owner's aim for an MVP: someone with nothing set up can do real work. Kitsune gets an AI agent ready by itself, guides the outside setup an app needs (a database, a sign-in provider) as next steps, and helps send a finished app to hosting through instructions for the agent, not a hosting service of its own.
- 2026-12-18: the window installs an agent and signs in to it without a terminal (`Setup` in `crates/store/src/extra.rs`). It runs the maker's own installer and sign-in command and reads the page to open from what they print; no password or key passes through Kitsune. Whether an agent is signed in is asked of the agent (`codex login status`, `claude auth status`), in the background. A request is held back for a sign-in once; the second send goes through, for someone signed in a way the agent does not report.
- 2026-12-18: hosting is a container, not a service of ours: `./medium host SPACE` writes the app's file to `hosting/`, `packaging/host/Dockerfile` builds the engine for Linux with those apps, and `docs/hosting.md` tells an agent the rest. The owner agreed that the engine must keep working on Linux. Checked on Linux arm64 in a container (Colima and Docker, installed with the owner's OK on 2026-12-18; start with `colima start --cpu 2 --memory 4`, stop it afterwards). Not checked: a real hosting service, x86-64. Known gap: an app already hosted cannot be replaced by a newer file.

**Tried and did not work**
- 2026-12-16: smoothing trackpad scrolling (a glide per frame). macOS already smooths it, so the page trailed the fingers. Only notched wheels glide now.
- 2026-12-16: sending one call ahead to warm the model's shared cache before the builders start. Hits were as random with it as without.
- 2026-12-17: looking for private details with `git grep`. It skips databases, and `\b` in its patterns finds nothing on macOS, so two checks passed while the computer's model was still in four files. Read the bytes instead, as `check_private.py` does, and read the words in pictures too.

**Background**
- 2026-12-16: js-framework-benchmark's nine table actions, unofficially, no CPU slowdown. Before the incremental engine a click at 1,000 rows took 457 to 1,308 ms, and lists over 1,024 items were refused. Now 3 to 11 ms, and 70 ms to create 10,000 rows; React 19 takes 5 to 96 (339 to 642 for 10,000), plain JavaScript 4 to 57 (210 to 480). The new times are the click's work plus the finished frame, taken with the screen locked: confirm them with the window on screen before publishing any. Engine alone: `cargo run --release -p medium-store --example table`.

**Measuring**: `MEDIUM_VIEW_TIMING=file` with a `MEDIUM_VIEW_PLAY` script (`mark:`, `rest:`, `sweep:`, `drag:`) writes each frame's times. Use a copy of a real world: an empty one hid the lag. A covered window draws nothing, so check the frame counts. What building costs: `evals/cost.py LABEL --brief NAME --bin ENGINE` builds one of the written requests, `evals/grade.py RESULT` has a blind grader use the application as a person against its checklist, `evals/compare.py BEFORE AFTER` puts two series side by side. Always grade: two versions that were cheaper and faster were also worse. One run proves little: the same request on nearly the same engine took 308 s once and 473 s the next time.
