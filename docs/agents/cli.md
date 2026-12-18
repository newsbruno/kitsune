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

For a real application rather than a page, build from primitives in layout groups: screens with `show`, scrolling regions with `scroll`, records changed with `append`, `remove`, `put` and `find`, and actions that choose with `if` (see "Applications" in `./medium guide`). Where a control must write, answer or build with AI, add a `worker` and run it with `["run", "worker", prompt]` (see "AI workers" in `./medium guide`).

Section capabilities: `page`, `kpis`, `panel`, `table`, `kanban`. Smaller parts: `stat`, `chip`, `slider`, `field`, `select`, `toggle`, `segmented`, `chart`, `spark`, `bars`. A part's outputs are its member entities: read them as `["@", "t.picked", "value"]`. Arguments may be expressions, so data that several sections share can live in a state of your own (give it a `"shape"`) and be passed as `["@", "deals", "value"]`. Colours are theme functions: `["ink"]`, `["ink2"]`, `["ink3"]`, `["surface"]`, `["good"]`, `["warn"]`, `["coral"]`, `["blue"]`, `["accent"]`.

## When you need more

`./medium guide` has the full model: layout groups (`layout` row, column or grid, with `gap`, `pad`, `grow`), repetition over data (`each`, `["item"]`, `["index"]`), behaviour (`action`, `drag`, `edit`, `tick`), contracts (`shape`), graphics and the board. Read the section you need, not all of it.

If another agent is working here too: `./medium board`, claim your part with `./medium tell YOUR-NAME claim SPACE/GROUP`, and post what you need as `./medium tell YOUR-NAME need SPACE/ID 'SHAPE'`.

`./medium look SPACE ID --resolved` shows exact fields and computed values; `./medium see SPACE` writes a picture. Changes to the engine's source code (`crates/`) are a different job from working in the world: do not edit them to fulfil a request about the world.
