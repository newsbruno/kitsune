# The computational object model

Protocol 2. Everything below is implemented and covered by `spec/conformance/` unless marked otherwise.

## Seven ideas

1. **World** — `{"version": 1, "spaces": {...}, "library": {...}}`. One JSON document; the whole persistent state.
2. **Space** — an ordered set of entities in a continuous 900 × 540 frame. Later entities draw on top. A space is not an application or a page: it is a place, and a `portal` shows any space live inside another.
3. **Entity** — a stable id and a set of fields. Eleven kinds: `text rect ellipse line path dots state group link portal`. There is no button, slider, chart or card in the kernel; those are compositions (the starter world's slider is 11 ordinary entities).
4. **Field** — a literal or a pure expression over other fields in the same space: `["@", "entity", "field"]`. Expressions have arithmetic, comparison, lazy `if`, text formatting and lists with `range map filter reduce`. Fields are recomputed in dependency order; cycles are refused; a run-time fault is a value that shows on the object and heals.
5. **Behaviour** — `action` (click), `drag` (with the pointer position), `edit` (type a new value: into a named state, or through a behaviour that reads `["typed"]`), `tick` (a step of simulated time, with the seconds elapsed). Each produces an ordinary transaction that writes literals into `value` fields. `["time"]` gives motion without stored state.
6. **Structure** — `group` holds its members (`in`), `link` relates two entities and follows them, `portal` embeds a space. A group with `layout` (row, column, grid) places and sizes its members itself, using real text measurement, and sizes itself to them; with a fill it is a panel. A group with `each` is a template repeated once per item of a list. Positions come out of layout and never feed back into expressions, so layout cannot create a cycle.
7. **Capability** — the library. The world's look lives here too: theme colours are zero-argument functions (`["ink"]`, `["surface"]`) and the visual parts are ordinary registered groups, so restyling is an edit to the world, not to the engine. A *function* extends the expression vocabulary and carries its own tests; it is either an expression or, for loops and numeric work, a WebAssembly text module run in an interpreter with no imports and a fixed work allowance. A *part* is a group registered with named parameters and instantiable anywhere with bound arguments. A *space capability* is a whole space snapshot. The kernel does not grow when these do.

## Contracts

A state may carry `shape`, a literal description of the value it must hold (`"number"`, `"text"`, `"bool"`, `"any"`, `["list", S]`, `["row", ["name", S], ...]`, `["one", ...]`). A value that does not fit is a fault on that field, and a batch that would introduce such a fault where there was none is refused with `contract`. Granted data is let in and shows the break as a fault instead.

## Transactions

A batch `{"base", "author", "ops"}` is atomic. Operations: `space create patch delete activate register use define restore`. A rejection carries `error`, `message`, the failing `op` index, a location `at` (`space/entity.field`) and usually a `hint`. A batch based on an older revision is replayed on the current one unless another author wrote the same entity in between; clicks always replay. Every batch is logged forever and any revision can be restored (as a new revision).

## Around the world, not in it

| Thing | Where it lives | Why not in the world |
|---|---|---|
| History | `log`, `snapshot` tables | It is the record of the world, not part of it |
| Presence (who is where, doing what) | `presence` table | Ephemeral; must not create revisions |
| Proposals | `proposal` table | A change that has not happened |
| The board (claims, needs, done) | `signal` table | Coordination between agents about the world, not part of it |
| `ask` policy per space | `policy` table | A permission must not be editable by the transaction it governs |

## Trust boundaries

- **Native functions**: interpreted WebAssembly (never compiled to machine code), f64 in and f64 out, no imports, 20 million interpreter steps and 16 MB of memory per call. Exceeding either is a fault value on the field that called it.
- **Kernel** (`crates/kernel`): no I/O, no clock, no network. Pure functions from world and batch to world or rejection. Fuzzed with 30,000 random batches per test run.
- **World content**: can only compute values and write literals to `value` fields through declared behaviours. It cannot read files, call out, or change policy.
- **Library**: functions cannot reference entities; parts must be self-contained; both are validated when registered.
- **External capabilities**: none exist yet. No world content can reach outside the engine.
- **Approval**: authors other than `human` can only propose in spaces marked `ask`. `decide` and `policy` exist on the command line only and are deliberately absent from the MCP tools.
- **Known gap**: author names are self-declared and a command-line agent runs as the same OS user, so it could call `decide` itself. This is an honesty boundary today, not a security boundary.

## Not implemented

Scrolling and rows that wrap; constraints between arbitrary entities; rich text within one text entity, kerning and shaping; Bézier path commands (a path can be smoothed through its points, not drawn from control points); hover, focus and keyboard states; behaviour that targets a copy made by `each`; a code escape hatch; per-instance upgrade when a part gains a new version; cross-space references; external data ports; incremental propagation inside a space (a full pass is used; see ADR 0002).
