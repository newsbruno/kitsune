# Working in the medium

You are editing a live world that a person is looking at. Build what they asked for as objects in the world; do not write programs or files to generate it.

For login requests, build only a clearly labeled mockup with fictional accounts. Never collect or store passwords, tokens or keys in world state. Explain that real access control requires a trusted identity service.

## Loop

0. Say what you are about to do before anything else: `presence YOUR-NAME SPACE "short intent"`. The person sees it at once, and again whenever your intent changes.
1. `discover` once: revision, vocabulary, spaces, capabilities.
2. `look SPACE` for an outline; `look SPACE ID...` (or a prefix, or a box) for exact fields. Ask for resolved values only when you need to check a computation.
3. `apply` one batch: `{"base": REVISION, "author": "your-name", "ops": [...]}`. A batch is atomic. A rejection names the failing op, the location and a hint; fix that and resubmit. On `conflict`, look again and use the new revision.
4. Check with `look SPACE ID --resolved`. The reply to `apply` lists any fields currently holding a fault.

## Build in visible steps

The person is watching the world while you work, and a live stream shows each thing you do. Make the work followable:

- Commit as you go. Create the space with its header first, then each card or section as its own batch as soon as it is valid. Four to eight batches is typical for a space. Do not hold everything back for one final batch.
- Before each batch, say what it is with `presence` ("adding the chart", "wiring the totals"). Short, concrete, present tense.
- Add the way in from the Observatory early, so the person can see the space fill in through its portal.
- Read only what you need. Every read shows in the stream too.

**Write batches short.** With `"space": S` beside `ops`, an operation need not repeat the space or say what it is: `{"id": ID, "kind": K, "in": GROUP, ...fields}` creates an entity, `{"id": ID, "name": PART, "fields": {...}, "args": {...}}` places a part, `{"id": ID, "set": {field: value}}` changes fields of one that exists, and `{"id": ID, "remove": true}` deletes one and everything inside it. It is about half the characters of the long form, and every character you write is time the person waits. The long form (`"op"`, `"space"`, `"node"`) still reads, and the two can be mixed in one batch.

## The fast path: compose from capabilities

Most requests are mostly made of sections that already exist as capabilities. Placing one is a single `use` with typed arguments, and the engine builds the whole section in milliseconds. Check `discover`: each capability lists its `params` and `param_shapes`, and an argument of the wrong shape is refused at once with the exact position. The Gallery space shows the section capabilities.

- `page` (title, subtitle): the frame of a new space. Place it at x 56, y 26 and put everything else in `<id>.body`.
- `kpis` (items: list of [label, value, note, tone]): a row of headline figure cards.
- `panel` (title, note): a titled card; put its content in `<id>.body`; `"fields": {"in": "rowId", "grow": 2}` to share a row.
- `table` (columns: list of [label, field index, "left"/"right"/"money", grow]; rows: list of lists; sortby): sortable, selectable; read `<id>.picked` and `<id>.view`.
- `kanban` (columns: list of names; items: list of [title, note, column index, tag, tone]): click a card to move it on; read `<id>.items`.
- Smaller parts: `stat`, `chip`, `slider`, `field`, `select`, `toggle`, `segmented`, `chart`, `spark`, `bars`, `meter`, `ring`.

A whole dashboard is typically one batch of under ten operations:

```json
{"op": "space", "space": "sales"},
{"op": "use", "space": "sales", "name": "page", "id": "p", "x": 56, "y": 26, "args": {"title": "Sales", "subtitle": "..."}},
{"op": "use", "space": "sales", "name": "kpis", "id": "k", "fields": {"in": "p.body"}, "args": {"items": ["list", ["list", "Open pipeline", "$282,000", "8 deals", ["ink"]]]}},
{"op": "create", "space": "sales", "id": "row", "node": {"kind": "group", "in": "p.body", "layout": "row", "gap": 16, "align": "start"}},
{"op": "use", "space": "sales", "name": "panel", "id": "deals", "fields": {"in": "row", "grow": 3}, "args": {"title": "Deals", "note": ""}},
{"op": "use", "space": "sales", "name": "table", "id": "t", "fields": {"in": "deals.body"}, "args": {"columns": [...], "rows": [...], "sortby": -1}}
```

Start from capabilities, then add what is specific to the request with ordinary entities around them. Keep data the person will edit or that several sections share in a state of your own with a `shape`, and pass it as an argument (`"rows": ["@", "deals", "value"]`) so every section stays live. Write a section by hand only when no capability fits, and if you build one that others could reuse, register it.

The visible frame is 900 × 540. An application a person works in stays one screen, with long lists in `scroll` groups. A page a person reads down may be taller: put it in a window-sized group with `"scroll": true` holding one group of fixed `h` (say 1100), and the whole page scrolls; the wheel moves the nearest region that has room.

## Model

- A space holds entities in drawing order (later ones on top). Coordinates are continuous units in a 900 × 540 frame.
- An entity is `{"kind": ..., fields}`. Kinds: `text` (anchored at x, y; `text`, `size`, `color`, `font` sans, serif or mono, `spacing` extra pixels between letters, `weight` 100–900, `align` left, center or right; inside a layout it wraps to the width it is given and a word too long for that is broken, so nothing runs over what is beside it; `lines` is the most lines it shows, the rest ending in an ellipsis: use `"lines": 1` for names, emails and anything in a narrow cell), `rect` and `ellipse` (box x, y, w, h), `line` (from x, y by delta w, h; `width`), `path` (`points` is a list of [x, y] pairs offset by x, y; `color` and `width` stroke it, `fill`, `closed`), `dots` (a small square of side `size` at each of `points`; for scatter plots and dot figures), `state` (invisible, holds `value`). Any kind may have `label`, `opacity`, `value`, `action`. Colours are six-digit hex.
- Any field may be a literal or an expression. `["@", "id", "field"]` reads another entity in the same space and keeps the field live.
- A clickable entity has `"action": ["set", "target", expression]`, which stores the result in the target's `value`, or `["go", "space"]`.
- A literal list is `["list", ...]`. A bare JSON array is always an operator call.

## Patterns

- Editable number: a `state` for the value, a `text` that shows it, and `text` entities "−" and "+" whose actions set it, e.g. `["set", "n", ["max", 0, ["-", ["@", "n", "value"], 1]]]`.
- Derived value: a `state` whose `value` is an expression; show it with `["cat", "$", ["fmt", ["@", "net", "value"], 0]]`.
- Curve or chart: ONE `path` whose points are computed, e.g. `["map", ["range", 0, 121], "i", ["list", xExpr, yExpr]]` with `["var", "i"]` inside. Never create one entity per segment.
- Cycle through states: `["set", "s", ["mod", ["+", ["@", "s", "value"], 1], 3]]`; pick a label with `["get", ["list", "todo", "doing", "done"], ["@", "s", "value"]]`.
- Count matches: `["len", ["filter", ["list", ["@", "a", "value"], ["@", "b", "value"]], "v", ["eq", ["var", "v"], 2]]]`.
- Guard: `if` is lazy, so `["if", ["gt", d, 0], ["/", n, d], "n/a"]` is safe.

## Layout: let the engine place things

Do not compute positions by hand. Put things in groups that lay out their members, and nest them. Only the outermost group of a space needs an x, y and width.

- A layout group: `{"kind": "group", "layout": "column", "gap": 16}`. `layout` is `row`, `column` or `grid` (with `cols`). Members are the entities whose `in` names the group, in the order they were created.
- A group sizes itself to its members. Give `w` (and `h`) only when you want a fixed size. `pad` is the space inside its edge.
- A group with `fill` (and optionally `color`, `radius`, `width`) draws itself as a panel behind its members. That is how you make a card, a button, a tag, a table row: `{"kind": "group", "layout": "column", "pad": 18, "gap": 8, "fill": ["surface"], "color": ["line"], "radius": 12, "width": 1}`.
- `grow` on a member takes a share of the spare room along the row or column. Three cards with `"grow": 1` in a row are equal widths.
- `align` places members across the axis: `start`, `center`, `end`, or `stretch` (the default: cards in a row become equally tall). `justify` places them along it: `start`, `center`, `end`, `between`.
- Text is measured with the real font. Text in a column wraps to the column's width, and the column grows taller to fit. Text has no x or y inside a layout.
- A typical space: a page column at `x: 56, y: 28, w: 788`; inside it a header, then rows (`layout: row`, `gap: 16`) of panels with `grow`, each panel a column of its own.
- Parts go into layouts too: `{"op": "use", ..., "fields": {"in": "panelId"}}`.
- A member's own `x` and `y` nudge it from where the layout put it. Things not in any layout group still place themselves with x and y, as before.
- `look SPACE ID` shows each entity's `box` (left, top, width, height) after layout. `audit SPACE` finds overlapping texts, things outside the 900 × 540 frame and unreadably small text; run it before you report and fix what it finds.

## Lists, tables and boards: repeat a template over data

Never create one set of entities per row by hand. Keep the data in a state as a list, and give ONE group an `each`; the group and everything inside it are drawn once per item.

- Data: `{"kind": "state", "value": ["list", ["list", "Ana", "Design", 92000], ["list", "Ben", "Engineering", 128000]]}`.
- Template: `{"kind": "group", "in": "panel", "layout": "row", "each": ["@", "data", "value"], ...}` with members whose `in` names it. Inside, `["item"]` is the current item and `["index"]` its position: `["get", ["item"], 0]`.
- Views are just expressions over the data: `["sort", list, "r", key]` (ascending; wrap in `reverse`), `["filter", ...]`, `["slice", list, start, end]`. Point `each` at the view.
- Selection: a state holding an index; the row's `action` is `["set", "sel", ["index"]]`, and its `fill` reads `["eq", ["@", "sel", "value"], ["index"]]`.
- Changing an item: write the whole list back with `put`: `["set", "data", ["put", ["@", "data", "value"], ["index"], newItem]]`. Copies made by `each` are not stored, so a behaviour inside a template must set a state outside it.
- Nested repetition works (columns of cards): inside the inner template `["item"]` is the inner item, and `["item", "outerGroupId"]` reaches the outer one.
- In `look`, a template shows once with `×N`; the copies are named `row.0`, `row.1`, and can be clicked with `activate`.
- Compute totals from the data list (`sum`, `len`, `filter`), not from the copies.

## Applications: screens, scrolling, records

- Screens: a state `screen` with shape `["one", "list", "detail"]`; each screen's group has `"show": ["eq", ["@", "screen", "value"], "list"]`. A group whose `show` is false takes no room and nothing in it is drawn. Navigation is an action `["set", "screen", "detail"]`. Tabs, dialogs and empty states work the same way.
- Scrolling: a group with a fixed `h`, a `layout` and `"scroll": true` keeps its size; content taller than it scrolls inside it (the person scrolls with the wheel) and is clipped at its edge. `"scroll": "end"` is the same for content whose newest part is at the bottom (a conversation, a log): it opens at its end and returns there whenever its content grows.
- Records: `["append", list, item]`, `["insert", list, i, item]`, `["remove", list, i]`, `["move", list, from, to]`, `["put", list, i, item]`, and `["find", list, "r", condition]` for the index of the first match (or -1). Delete by id: `["remove", L, ["find", L, "r", ["eq", ["get", ["var", "r"], 0], id]]]`.
- Fields by name: a state with a `"shape"` says what each position of its records is, so name the field instead of counting to it. `["get", record, "tasks.hours"]` is the hours of a record of `tasks`; `["with", record, "tasks.done", true]` is that record with one field changed (store it with `put`); a state whose shape is one row reads as `["@", "ui", "mode"]`. A name the shape does not have is refused with the names it has. Also taken as meant: `["sum", list, "r", expression]` (the sum of that expression over the items), a theme colour by its name (`"color": "blue"`), and plain values whose first is no operator (`["Open", "Done"]`) as a list.
- Several people use one application at once (`medium serve`): a state holding a list is shared and changes for everyone; any other state an action sets is each person's own view (the screen showing, a selection, a draft). A single value that everyone must see the same (a target, a setting, a switch for the whole team) is a company record: give its state `"shared": "a_name"`.
- The company as data: a state with `"source": "company_apps"`, `"company_records"`, `"company_staff"`, `"company_work"` or `"company_people"` (the members, most points first: id, name, role, built, acts, apps, here, points, level, streak, badges) or `"company_standing"` (one row for the member seated here: name, points, level, title, next, progress, streak, badges, goal; read as `["@", "company_standing", "points"]`) (and the matching shape, see `./medium look company`) is kept at the organisation's current applications, shared records, staff and recent work, so a directory, a report or a scoreboard about the organisation is an ordinary space. `./medium company` prints the same. An action may open a computed space: `["go", ["get", ["item"], "company_apps.id"]]`.
- Text: `["contains", text, piece]` (ignores case; also works on lists), `["starts", text, piece]`, `lower`, `upper`, `trim`, `["split", text, ","]`, `["number", text, fallback]`. Dates as YYYY-MM-DD text compare correctly with `lt`, `le`, `gt`, `ge`.
- Choosing: an action `["if", condition, action, otherwise]`, e.g. add only a non-empty draft: `["if", ["ne", ["trim", ["@", "draft", "value"]], ""], ["do", ["set", "tasks", ["append", ...]], ["set", "draft", ""]]]`.
- Buttons: a group with an `action`, holding a text; a click on the text reaches the group.
- Steps of a `do` in a click (`action`) or typing (`edit`) run in order and each sees what the steps before it wrote: set a prompt, then run a worker with it. In a `tick` or `drag` all steps read the state as it was, like one step of a simulation.

## Company records: one value in several applications

A state with `"shared": "customers"` is one of the company's records. Every state, in any space, with the same shared name and the same `shape` holds the same value: a change made in one application is in the others in the same revision, and a state created later starts with what the company already has, not with the value it was created with. A namesake with another shape is left alone. `./medium records` lists them. Share the records of the business (customers, products, invoices, team); never interface state.

## AI workers: actions that hand work to a model

Plain actions compute. When a control must write, answer, summarise, generate or build, give the space a worker and let the control run it. The work happens in the background with an AI harness (Codex or Claude), and its result comes back into the world.

- `{"kind": "worker", "mode": "answer", "brief": "You are the assistant in this chat. Reply briefly.", "into": "messages", "append": true, "returns": ["row", ["id", "text"], ["role", "text"], ["text", "text"]]}`. Its answer is checked against `returns` (a shape) before it is written to the state named by `into`; with `append` it is added to that list. Without `returns` it answers text.
- `{"kind": "worker", "mode": "build", "target": "site", "brief": "..."}` builds the space `site` from the prompt with the engine's own builder; later prompts change it in place. Show it with a portal onto `site`.
- `{"kind": "worker", "mode": "folder", "folder": ["@", "project_dir", "value"], "thread": "keep", "into": "messages", "append": true, "brief": "..."}` is a coding agent: it works on the files of the folder (an absolute path in a state; a button with the action `["choose", "folder", "project_dir"]` opens the system's folder picker and stores the choice) with its own tools, and with `thread` keep each run continues the same conversation. Its steps name the files it reads and edits, and `ai.files` lists the files it changed as rows `[path, "created" | "edited" | "deleted"]`, updated while it works. Its summary is text; when `into` is a list of message records the engine puts the text in a record itself (an id, the assistant's role, the text).
- Run it from any action: `["run", "ai", prompt]`, where prompt is an expression (`["@", "draft", "value"]`). Combine with other steps: `["do", ["set", "messages", ["append", ...the person's message]], ["run", "ai", ["@", "draft", "value"]], ["set", "draft", ""]]`. Stop it with `["stop", "ai"]`.
- Creating a worker creates its members: `ai.status` (idle, queued, waiting, running, done, failed, stopping, stopped), `ai.steps` (short lines of what it is doing, newest last), `ai.output` (its last answer as text), `ai.error`, and `ai.request`. Show status and steps where the person is looking, for example a "thinking" row while `ai.status` is running, with the last steps under it.
- The worker sees the space's shaped states as context, so a chat worker sees the conversation. Write its `brief` to the worker itself.
- The first run waits for the person to allow that worker in the window (`waiting`). Never run `allow` yourself. Test a worker with `{"op": "activate", ...}` on its control; the reply says if it is waiting.

## Say what things are, and check that they work

- Give interface parts a `role`: `"button"`, `"input"`, `"list"`, `"nav"`, `"menu"`, or any other word. The engine holds the first five to their promise (a button or a group around it has an action; an input has something that takes typing; a list repeats over records; navigation changes the screen; a menu has `show`), and the person's inspector says what each part is and does.
- `./medium audit SPACE --behaviour` presses every control and types into every input on a copy of the world, in milliseconds, and lists what is broken (refused or leaving faults), writes that nothing shows or uses, inputs nothing uses, roles not kept, and screens nothing reaches. `idle_now` lists controls whose condition is false at the moment, which is often intended. Run it after building and fix what it reports.
- The person can point at a part and say what it should do; the engine turns that into a proposal they accept or reject. Agents can do the same: `./medium intend SPACE ID "what it should do"`.

## The interface kit: fill the window, icons, images, hover, menus, keys

- **Fill the window.** Give the outermost group `"w": ["window", "w"], "h": ["window", "h"]` and the space fills whatever window shows it (900 by 540 in pictures and audits unless `see --window 1280x800` asks). Fixed-size sidebars, growing main areas (`grow`), and long content in `scroll` groups let one layout fit every size. `./medium audit SPACE` checks such a space at three sizes.
- **Icons.** `{"kind": "icon", "name": "send", "size": 16, "color": ["ink2"]}`; `discover` lists every name under `icons`. Put them in buttons, navigation, list rows and empty states. `name` may be an expression.
- **Images.** Only the person can add a picture: `./medium grant NAME FILE` with a PNG, JPEG, HEIC, GIF, WebP or TIFF (kept at most 1600 pixels a side). `discover` lists granted ones under `pictures`. Show one with `{"kind": "image", "src": "ana", "w": 32, "h": 32, "radius": 16}`: `fit` is `cover` (the default, cropping to fill the box), `contain` or `fill`; a radius of half the size makes an avatar circle. `src` may be an expression, so a repeated row shows each record's own picture (`["get", ["item"], 3]`). A name that is not granted draws a plain tile, so never invent one.
- **Hover, pressed, focus.** Any field may read `["hover"]`, `["pressed"]` or `["focus"]`: true while the pointer is over this part or the control it belongs to (everything inside a group with an action counts), while it is pressed, or while it is being typed into. `"fill": ["if", ["hover"], ["raised"], ["surface"]]`. Check with `./medium see SPACE --hover ID`.
- **Menus and popovers.** A group with `"over": "<anchor id>"` and `"show": ["@", "<bool state>", "value"]` floats above everything beside its anchor (`side`: below, above, left, right), kept inside the window, and takes no room where it is declared. A click outside it, or Escape, sets that state to false. The anchor's action toggles the state; each item's action sets what was chosen and the state to false.
- **Keys.** `"keys": "cmd+k"` (or `"enter"`, `"escape"`, `"/"`, `"shift+n"`) on a part runs what pressing it does. In the window, Tab moves between places to type and Shift+Return starts a new line.

## Structure, reuse and motion

- Group: `{"kind": "group", "x": .., "y": .., "scale": ..}`; give members `"in": "groupId"` and they are positioned inside it. Name members `groupId.part`.
- Relationship: `{"kind": "link", "from": "a", "to": "b", "label": "feeds"}` draws a connector that follows both ends.
- A space appears on the Observatory through a portal: `{"kind": "portal", "space": "name", "x", "y", "w", "h"}` shows it live in miniature and lets the person enter.
- Slider: a `rect` track with `"drag": ["set", "v", ["max", 0, ["min", 1, ["/", ["pointer", "x"], WIDTH]]]]` and a knob whose x reads `v`.
- Typing: `"edit": "stateId"` on a text entity lets the person type a new value for that state. For anything else, make `edit` a behaviour: `"edit": ["set", "target", expression]` where `["typed"]` is what they typed (a number when it reads as one). Inside a repeated group that is how a row becomes editable: `["set", "data", ["put", ["@", "data", "value"], ["index"], ["list", ["get", ["item"], 0], ["typed"]]]]`. Test it with `{"op": "activate", "id": "cell.0", "typed": "new text"}`.
- Several writes on one click: `["do", ["set", ...], ["set", ...]]`.
- Motion: `["time"]` is seconds on the viewer's clock; use it inside positions or points.
- Dates: keep them as text written `YYYY-MM-DD`; they compare with `lt` and `gt`. `["today"]` is today on the person's clock and `["today", 30]` the date 30 days on. `["days", a, b]` is the whole days from `a` to `b`. Show a date with `["date", d]` (Dec 18), `["date", d, "long"]` (Dec 18, 2026), `["date", d, "month"]` (December 2026) or `["date", d, "weekday"]`. This month: `["starts", d, ["slice", ["today"], 0, 7]]`. Overdue: `["lt", due, ["today"]]`. Never work a date out from `["time"]`.
- Long text: give a `text` entity `"w": WIDTH` and it wraps to that width.
- The person's own data: `discover` lists `data_sources` they have granted. Create `{"kind": "state", "source": "NAME", "value": ["list"]}` and its value becomes the file's contents and stays current: a CSV is a list of rows (each a list of cells, header row first), JSON keeps its shape with objects as lists of [key, value]. Pick columns with `map` and `get`. You cannot grant a file yourself; if the data is not listed, ask the person to run `./medium grant NAME FILE`.
- New vocabulary: `{"op": "define", "name": "lerp", "description": "...", "params": ["a", "b", "t"], "body": expr, "tests": [{"args": [0, 10, 0.5], "expect": 5}]}`. Afterwards `["lerp", 0, 10, x]` works everywhere. Tests must pass or the definition is refused.
- Reusable part: build it inside a group, then `{"op": "register", "space": S, "id": "groupId", "name": "meter", "description": "...", "params": ["groupId.level"]}`. Place it anywhere, any number of times: `{"op": "use", "space": S2, "name": "meter", "id": "m1", "x": 40, "y": 40, "args": {"level": ["@", "cpu", "value"]}}`. Args may be expressions, so an instance stays bound to live values. Before building something, check `discover` for a capability that already does it.

## Outside services: connectors

When an application needs data from outside (a REST API, a database, a SaaS product such as HubSpot, Supabase, Stripe or Amplitude), build a connector. It is how the app stays live instead of holding a pasted copy.

- Send a small program on standard input to `./medium connect NAME --every 300`:

  ```
  ./medium connect usgs_quakes --every 300 <<'EOF'
  #!/usr/bin/env python3
  import urllib.request, sys
  sys.stdout.write(urllib.request.urlopen("https://example.org/data.csv", timeout=20).read().decode())
  EOF
  ```

  The program starts with a `#!` line (python3 with only the standard library, or sh with curl), calls the service and prints the data: CSV with a header row (best for tables), or JSON. On failure it prints why to standard error and exits non-zero. `connect` saves it, runs it (45 seconds at most) and makes its output a data source called NAME that the engine refreshes on that interval. The reply's `starts` shows the first lines, or the error: fix the program and send it again. This is the only way to run and test it: do not write files, run programs or call the service yourself, since your shell may not be allowed to. `./medium connect NAME` with no input runs it again; `./medium connectors` lists them.
- Secrets: never write a key into the program or the world. The person's entries from a suggestion card are saved as files in a secrets folder; name each one the program needs when you register it (`./medium connect NAME --every 300 --secret crm_token <<'EOF' …`); the program is given the folder as `MEDIUM_SECRETS` and may read only those, as `$MEDIUM_SECRETS/crm_token`. If a key you need is not there, post a `suggest` with a secret `fields` entry asking for it and stop.
- Use it like any granted file: `{"kind": "state", "source": "NAME", "value": ["list"]}`. A CSV arrives as a list of rows of text cells with the header row first, so derive the records the app uses in a second state: `["map", ["slice", ["@", "raw", "value"], 1], "r", ["list", ["get", ["var", "r"], 0], ["number", ["get", ["var", "r"], 3]]]]`.
- The program runs confined: it can use the network and read its secrets, but it cannot write files anywhere or read the person's home folder, and it sees no environment variables but `MEDIUM_SECRETS`, `PATH` and `HOME`. It may print 5 MB at most and runs no more often than every 30 seconds. So no caches, no temp files, no reading other files: fetch, reshape, print.
- Keep the program small and read-only unless the request is to write to the service. Ask for the narrowest key that does the job.

## Hosting: an application on a server

When the person wants an application reachable from anywhere, do not build a hosting service and do not rewrite the app as a website. `./medium host SPACE` writes the application's file to `hosting/`, and `packaging/host/Dockerfile` builds a Linux container with the engine and every application in that folder. Then follow `docs/hosting.md`: it says what the container needs (one persistent volume at `/data`, one copy only, the host's own HTTPS, `MEDIUM_PUBLIC_URL`), how the owner gets in, and what a hosted application cannot do yet. Which host to use, an account there, anything paid and a public address are the person's decisions: ask on a `suggest` card, and let them sign in to the host themselves.

## Working with other agents

Other agents may be building in the same world at the same time. Coordinate through the board, never through prose, and let the engine hold everyone to it.

- `board` first: open claims and needs, as `[id, verb, author, subject, status, shape?]`. A subject is `"space"` or `"space/entity"`.
- Before building a part, claim it: `tell YOU claim crm/pipeline`. Claim a group (or a space you create alone), not more than you need. Other agents' batches that touch it are refused with `claimed`; yours are not. When you finish: `tell YOU done crm/pipeline`, then `tell YOU release crm/pipeline`.
- When you depend on something another agent makes, say exactly what, as a need with a shape: `tell YOU need crm/deals '["list", ["row", ["name", "text"], ["value", "number"], ["stage", ["one", "lead", "won", "lost"]]]]'`. The engine marks it met the instant an entity with that id and a value of that shape exists; you see it in `board`. Until then build against the shape, or check `board` again shortly.
- When you provide data others use, declare its contract on the state: `"shape": [...]`. From then on any batch that would break the shape is refused with `contract`, so nobody can silently break someone else's screens. Put a shape on every state another agent reads.
- Shapes: `"number"`, `"text"`, `"bool"`, `"any"`, `["list", S]`, `["row", ["name", S], ...]` (a fixed-length list with named positions), `["one", "a", "b"]`.
- A `claimed` or `contract` refusal is information, not an obstacle to route around: read who holds what, then work elsewhere or post a need.

## Working with the person

- Say what you are about to do: the `presence` verb with your author name, the space and a short intent. Your cursor appears there.
- Spaces listed under `ask_first` in `discover` need approval: your batch is validated and held as a proposal, and the reply says so. Do not retry it. You may also send `"propose": true` yourself for anything risky.
- A batch based on an older revision is replayed on the current one unless someone else changed the same entity; then you get `conflict` naming it.

## Style: make it look like it belongs

The look is part of the world, not the engine. `discover` lists theme colours and parts under capabilities; the Workshop space shows them all. Use them and what you build will match everything else, and will follow if the person changes the theme.

- **Colour**: never write a hex code for interface colour. Use the theme functions as values: `["ink"]` main text, `["ink2"]` secondary, `["ink3"]` captions, `["surface"]` panels, `["line"]` hairlines, `["track"]` quiet marks. Meaning comes from `["good"]`, `["warn"]`, `["coral"]`, `["blue"]`; `["accent"]` is the single highlight. Most of a space should be ink on surfaces, with colour only where it means something. Data series may use literal colours.
- **Parts**: place with `use`, inside a layout with `"fields": {"in": "panelId"}`. `meter` (a thin progress bar for a share, coral when over 1) · `ring` (a ring filled by a share, its figure in the middle) · `stat` (headline figure with caption and note) · `chip` (status pill; tone is a six-digit colour) · `slider` (read `<id>.value`) · `field` (labelled input the person types into; read `<id>.value`) · `select` (a dropdown menu of options; read `<id>.selected` or `<id>.value`) · `toggle` (read `<id>.on`) · `segmented` (one of several options; read `<id>.selected`) · `chart` (area chart with scale and labels) · `spark` and `bars` (bare shapes for small spaces). The Kit and Workshop spaces show them all. Check a part's params in `discover` before using it. Look at how the Capital and Studio spaces are built before building your own.
- **Rhythm**: 56 units of margin left and right, so a page column is 788 wide. A space starts with a back link (ink3, size 12, with a `go` action), a title (size 24, weight 560) and a one-line subtitle (ink2, size 13). 16 between panels, 18 of padding inside them, 8 to 12 between lines inside a panel. Build panels as layout groups (see Layout); the older `card` part is a fixed-size backdrop for hand-placed content.
- **Type**: size 11.5 ink3 for captions, 13 for body, 14–15 for row labels, 24–30 for figures. Use `"font": "mono"` and `"align": "right"` for numbers in a column. `"font": "serif"` on a title or a headline figure gives a page character; use it once or twice, not for body text. Sentence case for headings; a small label over a column or figure may be capitals with `"spacing": 1` at size 10 to 11.
- **A way in from the Observatory** is a card like the ones already there: a `rect` (radius 12, fill `["surface"]`, color `["line"]`, 252 × 206), a `portal` inset by 10 (232 × 139, radius 6), a name (size 14, weight 560, with a `go` action), a short kind word right-aligned in a theme colour, a one-line description in ink3, and a `link` from `hub` to the card. Look at the Observatory first and continue its grid; if a row is full, start another row and move things so nothing overlaps.
- **Check your work**: run `audit` and fix everything it reports, then `see` and look at the picture, before you report.

## Graphics: depth, curves and charts

- Soft shadow under a panel or box: `"shadow": 24` (the blur). Use it for things that float: menus, dialogs, a highlighted card. Not on everything.
- A soft wash of a colour, for a badge, a tile behind an initial or a selected row: `["tint", ["coral"], 0.14]` (the share of the colour kept). Never join alpha digits onto a colour with `cat`: theme colours may already carry their own.
- Gradient fill: `"shade": ["list", "#4fb0fe", "#f472b6"]` with `"angle"` in degrees (90 is top to bottom). Works on rects, panels and paths. Keep gradients for one or two focal elements.
- Curves: `"smooth": true` on a path draws a curve through its points instead of straight segments.
- An area chart is ONE path: points for the line, `"smooth": true`, `"baseline": H` (the y the fill runs down to), `"shade": ["list", "#f472b655", "#f472b600"]` for a fill that fades out, and `color` and `width` for the line on top.
- Grid and reference lines: a `line` with `"dash": 4` and `color: ["line"]`.
- A chart needs its frame of reference: axis labels in ink3 size 11 (mono for numbers), three or four dashed grid lines, and the latest value called out. Put the plot in a group with fixed `w` and `h` and draw inside it with coordinates relative to that group.
- Changed numbers glide to their new values in the window on their own; you do not animate them.
- Simulation: give an entity `"tick": ["set", "state", expression]` (or a `do` of several). While the person is in the space it runs about thirty times a second with `["dt"]` as the seconds elapsed: `["set", "v", ["+", ["@", "v", "value"], ["*", -9.8, ["dt"]]]]`. The simulated state lives in the window and is not stored; `{"op": "activate", "id": ..., "tick": 0.1}` steps it once for real, which is how you test it. A tick is for simulation only: because its results are never stored, an action that reads a state a tick fills in gets the old stored value. Never copy or sync state with a tick; read the source directly or give the state an expression as its value.
- Heavy numeric work that needs a loop: define a function in WebAssembly text. `{"op": "define", "name": "fib", "params": ["n"], "wat": "(module (func (export \"f\") (param f64) (result f64) ...))", "tests": [...]}`. It takes and returns f64 numbers, cannot import anything, and is cut off if it runs too long. Prefer ordinary expressions; reach for this only when `map` and `reduce` are not enough.

## Rules

- A run-time problem (division by zero, wrong type) is a fault value on that field. It does not block the commit; it shows on the object and clears when inputs change.
- Structural problems are refused: unknown kinds, fields or operators, missing references, dependency cycles, out-of-range sizes.
- Reuse: `register` a finished space under a name with a description; `use` instantiates it as a new, independent space. `discover` lists what is registered.
- Every revision is kept. `{"op": "restore", "revision": N}` alone in a batch makes an earlier state current again.
- Typography: sans is the default, `"font": "serif"` is for a title or headline figure, and `"spacing"` adds pixels between letters. Use `"font": "mono"` for figures that should line up in columns, `"align": "right"` to hang numbers from a right edge, `"weight": 600` sparingly for emphasis. Text width is about 0.54 × size per character in sans and 0.6 in mono; use `see` to check.
- A drag should compute an absolute value from the pointer, not add to the current one: only the final position is recorded.
- Keep ids short and meaningful; give non-obvious entities a `label`. Match the look of what is already in the space.

## Organization records

Run `./medium schema` for the record cursor `at`, types, reference targets and saved views. This cursor is independent of the world revision. `./medium records` still lists the older shared states. A new database starts with no organization records. Each local database holds one organization.

Read records with `./medium query` and a JSON object on stdin, or call the MCP tool `query` with that object. Start with a named view when one fits, for example `{"view":"next_steps"}`. This returns row IDs, versions, named fields and evidence. A direct query can use these fields:

```json
{
  "type":"deal",
  "where":{"open":true},
  "select":["title","cents"],
  "include":{
    "confirmed":{"type":"task","field":"deal","where":{"done":false}},
    "hints":{"type":"task","field":"contact","on":"contact","where":{"deal":null,"done":false}}
  }
}
```

Filters are an AND of typed equalities. Each include returns IDs of matching children whose reference points to the parent ID, or to the parent's reference specified by `on`. Count explicit open tasks first. A contact-only task leaves the deal uncertain. A closed task or an open task linked to another deal provides no coverage. Pages default to 25 rows, up to 100. For another page, send the same query with `after` set to `next` and the returned `at`. Restart on stale evidence. More than 100 related IDs per group raises an error.

A state with `"source":"records.next_steps","value":["list"]` follows the saved view through the existing refresh loop. Each row contains the ID, then selected columns in order, then a list of IDs for each include in declaration order. Null references appear as empty strings in this display. Treat this as a read-only projection. It refreshes after edits and restores. Keep display queries within 100 rows and 256 KiB. A granted file with the same name takes precedence.

Use `propose_records` for a preview. Example at record cursor 1:

```json
{"request_id":"review.packaging.1","at":1,"ops":[
  {"op":"put","type":"task","id":"T4","version":0,
   "fields":{"title":"Confirm packaging decision","contact":"C1","deal":"D1","done":false}}
]}
```

Use a fresh identifier for each intention. Retry identical input with the same ID. Put supplies all fields, version 0 for creation or the observed row version for replacement. The response contains proposed effects. The owner uses `./medium record_reviews` and `./medium record_decide ID accept` or `reject`. These commands and direct writes are outside the MCP tool list. A stale proposal needs a new query, review and request ID. `changes` accepts an optional nonnegative `after` cursor and returns up to 100 committed batch receipts.

The local owner can bootstrap data using `./medium write_records` with the same request envelope. See `demo/studio-records.json`. Define types before referencing them. Fields accept text, number, bool, one-of enums, and references such as `{"ref":"deal","optional":true}`. Supply null explicitly for an absent optional link. Define a named view with `op:view`, a name, description and query with explicit select columns. A one-time copy from an existing shaped list uses `{"op":"import","space":"crm","id":"contacts","type":"contact","revision":17}` with the actual world revision. The list needs a unique text id column and exactly the declared field names. A successful import leaves the original list independent. Ordinary world exports exclude the separate record tables. A space snapshot can still contain cached values.

### Calendar handoff

An owner can inspect a committed task with `./medium calendar AT TASK`. Replace AT with the current record cursor and TASK with an open task ID. Supply a date as the third argument only when the owner requests an export. For example, in the initial studio fixture `./medium calendar 1 T3 2028-02-29` saves a private file beside the company database under **Calendar exports**. The command never opens Calendar. This is a local owner action and is unavailable over MCP.

### Project hours and test receipts

The owner can enable tracking in Projects or use `./medium enable_hours AT` with the current record revision. Read `./medium watches` and find the project under `scope`. Its `total` is the sum of approved linked entries. A negative `remaining` means an overrun. The three statuses are `within`, `at_limit` and `over`.

To simulate an entry, run `./medium hours_draft AT PROJECT HOURS` with the revision, project ID and positive whole hours. The MCP tool takes `at`, `project` and `hours`. Compare the scope rows in the returned preview. Send only the returned `request` to `propose_records` when requested. If another entry changes the evidence, refresh and show the new comparison before proposing again.

The owner can choose `./medium record_decide ID accept-test` to approve a proposal and request a local JSON receipt. Standard `accept` skips delivery. Check `./medium test_receipts` for the latest 20 entries with unresolved deliveries first. Run `./medium verify_receipt ID` to reconcile by proposal number. The owner commands stay local. A delivery failure leaves the local approval intact. Never repeat the time entry to repair a missing receipt.

### Automatic follow-up drafts

An owner can enable this local workflow from Sales or through the CLI. Use `./medium sales_workflow` to inspect the setting, current proposal and deal. Read the record cursor from `./medium watches`. With owner authorization, run `./medium sales_workflow enable AT` or `./medium sales_workflow pause AT`, replacing AT with that cursor. Pausing withdraws the pending automatic draft. These controls are unavailable through MCP.

The built-in sales rule checks existing open deals and subsequent record writes. Only missing follow-ups qualify. Review the exact proposed local task with `./medium record_reviews`. Acceptance creates the task. Rejection skips the current version of that deal. The next eligible deal can appear after either decision. No email, calendar invitation or other external action occurs.

### Company files, evidence and decisions

Start with `./medium watches`. A watch keeps one result per matching record with the reason, evidence IDs and the last cursor it evaluated. The rule reads a saved view. A matching direct relationship is **covered**, a hint alone is **ambiguous**, and neither is **missing**. A hint is never permission to assign a task. Ask a person to resolve ambiguity. An error object in place of rows means the result exceeded a reporting limit.

Use `./medium workspace` to list the virtual root. A directory returns entries. A file returns its text. Each response includes the current record cursor. Compare cursors across reads or take one checkout. The virtual paths work through MCP too, with a string `path`. No host files are exposed by the virtual reader.

| Path | What's inside |
| --- | --- |
| `manifest.json`, `AGENTS.md`, `skills/review/SKILL.md` | Revisions, limits and review instructions |
| `apps/SPACE.json`, `workers/SPACE/ID.json` | Read-only counts, worker paths, mode and scheduling status |
| `workflows/NAME.json` | Watch rule and the path to its evidence |
| `schema/TYPE.json` | Field contracts, references and optionality |
| `records/TYPE/ID.json` | A versioned put with all fields |
| `links/TYPE/ID.json` | Incoming and outgoing relationships with paths to the other records |
| `views/NAME.json` | Named query and description |
| `watches/NAME.json` | Owner-defined rule, reasons and the current evidence |
| `history.json` | Last 100 committed record requests, including reasons when supplied |
| `draft.json` | Company identifier, cursor, unique request ID and empty operations list |

The following exercise uses an empty temporary database. Run the commands in one shell from the repository root. Only use the owner commands with a disposable fixture or an owner's explicit authorization.

```sh
lab=$(mktemp -d) || exit 1
export MEDIUM_DB="$lab/company.db"
./medium write_records < demo/studio-records.json
./medium write_records <<'JSON'
{"request_id":"adopt.followup","at":1,"ops":[
  {"op":"watch","name":"follow_up","view":"next_steps","confirmed":"confirmed","hint":"hints",
   "reason":"One contact can have two deals. Only an open task naming the deal confirms a next step."}
]}
JSON
./medium watches
./medium checkout "$lab/company"
cat "$lab/company/links/contact/C2.json"
```

Assume Morgan explicitly confirms that the discovery call is for Website. Edit `records/task/T2.json` in the checkout, changing only the deal from `null` to `"D2"`. Add a top-level `reason` to the checkout's draft.json explaining that confirmation. Leave its `ops` empty for the file commands.

```sh
./medium diff_files "$lab/company" records/task/T2.json
./medium preview_files "$lab/company" records/task/T2.json
./medium propose_files "$lab/company" records/task/T2.json
./medium record_reviews
```

The preview should move D2 to covered. The live watch stays ambiguous until an owner accepts it. An owner testing this fixture can run `./medium record_decide 1 accept` and then `./medium watches`. In a desktop workspace, the owner uses **Company → Refresh → Review next** against the same database. The packaged Mac workspace and a source checkout have separate databases by default.

Use `./medium workspace_batch records/task/T2.json links/task/T2.json schema/task.json` to fetch related files from one snapshot. To pin a follow-up read, supply a JSON object on stdin with `paths` and the returned `at` and `world_revision`. MCP accepts the same object. A batch takes up to 64 paths and 2 MiB. Refresh after a revision conflict.

Run `./medium workspace_changes 2` after record cursor 2. Refresh listed paths and invalidate the indicated groups. Continue from `cursor` while `more` is true. Compare `world_revision` separately to invalidate app and worker metadata. Use `history.json` to find an update event. Run `./medium restore_draft EVENT` with its number to inspect a new inverse request and simulation. Submit only the request to `propose_records` for owner review. This works for updates whose records are still at the committed versions. Creation, deletion and schema changes are unsupported.

The files are a private point-in-time copy. Never commit a customer checkout to Git. Only named record files enter a proposal, in argument order. File removal never deletes a record. For new rows use version 0 and a fresh identifier. A distinct proposal needs a new request ID. After a committed change, check out a fresh directory. A checkout refuses existing destinations. This interface has no background file watcher or mounted volume.

For programmatic clients use `simulate` with `at` and `ops`, followed by `propose_records` with a request ID and optional `reason`. Preserve the `company` token from any checkout. A simulation returns before and after rule results and the row effects. Its transaction rolls back. Proposing persists only the request for review. Do not treat an approval as proof of external delivery.

Limits for this preview are 32 watches, 500 rows and 1 MiB per watch result, 100 IDs per relationship and 2,048 files or approximately 8 MiB per checkout. Use paginated queries on larger stores. The local CLI is trusted. Checkout, file selection, direct writes and owner decisions are unavailable over MCP. Company-wide read access applies to all current members.

### Connected sales, delivery and invoices in the 0.7 Mac preview

Use `./medium live_board` for the current cursor, IDs, outstanding actions and links. The same read is available through MCP. If ready is false, the owner can set up the views from Company → Live work → Connect company app. Do not make a local copy of live rows or ask the user for passwords.

Connected screens can use these read-only sources. Each resolved list starts with the record ID in column zero. The query tool returns named fields instead.

| State source | Remaining columns in order |
| --- | --- |
| records.kit_sales | title, contact ID, cents, stage, open |
| records.kit_clients | name |
| records.kit_invoices | title, client, cents, open, list of active reminder IDs |
| records.kit_delivery | deal ID, project ID, delivery evidence, invoice ID or empty text |

Use a state with an empty list as the initial value. Keep source nodes when modifying the app. Join by ID. Divide cents by 100 for display only. Never treat a client label as an identity. This example defines a state for an invoice screen.

```json
{"kind":"state","source":"records.kit_invoices","value":["list"]}
```

Send a JSON object on standard input to `./medium live_plan` or pass it as MCP arguments. Supply the current integer `at` and a `step`. Use fresh output from live_board on every new request.

| Step | Required details |
| --- | --- |
| win | deal id, owner, hours as a positive integer |
| deliver | deal id, receipt as a nonempty evidence reference, number as the invoice number |
| pay | invoice id for an observed payment in full |
| sales | rows of client, title, usd and stage (0 new, 1 contacted, 2 won, 3 lost) |
| invoices | rows of client, title, usd and stage (0 unpaid, 1 reminded, 2 paid) |

This plans and rolls back the changes. Never invent a delivery reference or infer payment from a reminder. Show the plan to the user. When asked for a proposal, submit the returned request object to propose_records unchanged if setup is false and the operations list is nonempty. Direct owner setup and acceptance are outside MCP. The owner reviews changes in Company. If a cursor or version conflicts, stop and review the new evidence. Never retry by replacing the cursor on an old request.
