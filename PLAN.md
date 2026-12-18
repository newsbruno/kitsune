# Go-for-it plan

> **Status, 2026-11-25 (end of day).** Phases 0–5 have been carried out and Phase 6 documentation is written. The plan below is kept as the record of intent; the outcome and its limits are in `README.md`, `docs/limitations.md` and `docs/demo-script.md`.
>
> Deviations from this plan, stated plainly:
> - Experiments C (variants), D, E and F were run as parts of the real kernel and viewer rather than as separate prototypes, each with tests and a decision record (ADRs 0003–0006).
> - Propagation is a full pass per space; the incremental scheme of ADR 0002 is not built.
> - Culling is a linear bounds test, not a spatial index.
> - The inspector, history ribbon, proposal controls and cursors are drawn by the viewer, not built from world entities.
> - The viewer has been verified only through its own captured frames. No person has driven it.
> - The typeface is taken from the host system rather than bundled, and no licence has been chosen. (Both have since changed: fonts are bundled, and the licence is Apache 2.0.)
> - Demonstration 6's request was chosen by the author of the engine, not supplied by the owner.
> - The build limit was lowered from 4 jobs to 2 at the owner's request.

Written 2026-11-25 after reading every file in the repository (772 lines), running all bounded tests, and rendering two spaces.

## 1. Where the project actually is

Everything that exists works: `evaluate.py` (30 CLI calls, 7 deliberate rejections), 5 transaction tests and the paint test all pass; peak RSS of the headless probe is 18 MiB. The transaction core (SQLite, optimistic concurrency, atomic batches, validation before commit, restore as a new revision) is sound and worth keeping as a design.

But it is a proof of the *loop*, not yet a medium. Measured against the mission:

| Mission requirement | Today | Verdict |
|---|---|---|
| Running engine | 173-line Python kernel, Tk viewer, CLI | Works, tiny |
| Primitives | `text rect ellipse line state`, 12 fields, 13 operators | Too thin: no paths/curves, groups, transforms, opacity, stroke vs fill, clipping, comparison operators (`<` `>` are missing), collections, functions, time |
| Mathematical space | Fixed 900×540 frame, zoom clamped 0.45–4× | Not unbounded, no hierarchy, no local coordinates |
| Reactive state | Full re-projection of a space on every change; any error rejects the whole commit | Fine at 150 entities; no dependency index; a runtime divide-by-zero cannot be represented, only refused |
| Interaction | Click → `set`, click → `go`, a modal dialog to edit a number | No drag, no continuous manipulation, no text entry in-world, no animation |
| Abstraction | `register` snapshots a whole space; `use` copies it to a new space | No parameters, no instancing inside an existing space, no composition. The Orbit curve is 150 hand-unrolled line entities; `initial.json` is 136 KB because of it |
| Self-built interface | Toolbar, Spaces menu, inspector, history, dialogs are native Tk widgets | Fails "the world is built from itself" for everything except the canvas content |
| Agent interface | CLI, one process per call, instructions in AGENTS.md | No MCP, no visual feedback for the agent (SVG only, no raster), no presence, errors carry no op index or field path |
| Agent presence / intervention | A 2.8 s label inferred by string-parsing the commit note | No live cursors, no proposals, no approval mechanism |
| Persistence | Whole-world JSON snapshot per revision, last 32 kept (1.7 MB at 12 revisions) | Correct but will not scale, and history is short |
| External capabilities / real data | None | Absent |
| Demonstrations 1–3 | Pre-authored by `examples/compose.py` | Not built by an agent through the interface |
| Demonstration 4–5 | Scripted in `evaluate.py`; one real Codex edit in history | Partially real |
| Demonstration 6, eval harness | Scripted regression; no fresh-agent runs, no token counts | Not done |
| Research experiments A–F | `probe.py` times SVG string generation, not rendering | A is not answered; B–F not run as experiments |
| Visual quality | Clean dark layout, one Lissajous figure, system Helvetica | Pleasant, static, far from "extraordinary" |
| Repo hygiene | No git repository, no license, no ADR files | Missing |

Smaller defects found while reading:

- The viewer commits with its cached revision; if an agent commits inside the 750 ms polling window, the human's click is rejected with a dialog. Conflicts are world-wide rather than per-entity.
- `if` evaluates both branches, so a guarded division still fails.
- `edit()` on an unknown space or id raises a bare `KeyError`; the agent sees `{"error": "'foo'"}`.
- `launch` uses Homebrew Python 3.12, the CLI uses pyenv 3.13. Harmless, but two runtimes.

## 2. The central decision

**Rewrite the kernel as a small Rust core and render with a GPU vector renderer; keep SQLite-as-rendezvous and the JSON prefix-expression language; keep the Python prototype as a conformance oracle.**

Why:

- Tk has no alpha, gradients, blur or reliable 60 fps animation of thousands of items. The visual bar in the mission is not reachable on it.
- The kernel is 173 lines. Porting costs little; the ideas (atomic validated batches, stable ids, pure expressions) carry over unchanged.
- A dependency-free Rust kernel compiles to native and WebAssembly, which answers the portability section without a second implementation.
- The no-daemon design (every client opens the same SQLite file) is the most resource-friendly option for this machine and stays.

This is a recommendation, not yet evidence. Experiment A is the gate: if Vello does not beat a CPU rasterizer (tiny-skia) by a meaningful margin on the development computer, the simpler CPU path wins and there is one fewer heavy dependency.

Toolchain facts: Rust, Zig and CMake are not installed. `clang`, `swift`, Node 22, Python 3.12/3.13 and Homebrew are. Rust needs `rustup` (about 1.5 GB under `~/.rustup` and `~/.cargo`, outside the project).

## 3. Target object model (hypothesis to validate in Phase 1)

Seven concepts, nothing domain-specific:

1. **Entity** – stable id, parent, fields. One unbounded plane; "spaces" become groups you zoom into.
2. **Field** – a literal or a pure expression. Expressions gain comparison, `mod pow sqrt abs floor`, lazy `if`, number formatting, lists (`range map filter reduce get len`) and `fn`.
3. **Projection kinds** – `path` (move/line/cubic/close, fill, stroke, opacity), `text`, `group` (transform, clip, opacity), `state`. `rect ellipse line` remain as sugar that lowers to `path`. A path's points may be an expression, so Orbit is one entity instead of 150.
4. **Relation** – a first-class `(from, predicate, to)` entity, queryable by agents and drawable as a connector whose geometry derives from its endpoints.
5. **Event → action** – `press`, `drag`, `key`, `tick` produce transactions (`set`, `create`, `delete`, `call`). Drag is what makes sliders and direct manipulation possible.
6. **Time** – a `time` signal for simulation, plus per-field transitions that live in the viewer and never touch persisted state.
7. **Definition** – a named, versioned, documented, parameterised group or function with attached example tests. Instantiable anywhere, any number of times; instances keep a link to the definition and their own overrides. This replaces `register`/`use` and is the self-extension mechanism: the library grows, the kernel does not.

Around those: **ports** (named external capabilities such as "read this CSV", each granted by a human, never by a transaction) and **proposals** (a transaction with status `proposed` is rendered as a ghost the human accepts or rejects).

## 4. Phases, each with an exit test

### Phase 0 — Safety net
1. `git init`, commit the prototype untouched.
2. Install Rust via `rustup` with the minimal profile.
3. Move the prototype to `legacy/python/`; convert `evaluate.py` and `tests/transactions.py` assertions into language-neutral cases under `spec/conformance/*.json` (input world + ops → expected resolved values or expected error).

Exit: conformance cases pass against the Python kernel.

**Done 2026-11-25.** 11 cases in `spec/conformance/` (about 100 steps, 32 of them deliberate rejections) pass via `python3 spec/run_python.py`. Root `./medium` and `./launch` are shims onto `legacy/python/` and still open the existing world.

### Phase 1 — Research notes and six experiments
Each lives in `experiments/<letter>/`, is time-boxed, prints its numbers, and ends in an ADR under `docs/adr/`.

- **A. Rendering.** Same scene at 1k / 10k / 50k entities in Vello, tiny-skia and the existing Tk viewer. Record frame time during pan/zoom, RSS, idle CPU, text quality. Gate: 10k entities at ≤ 16 ms, idle CPU ≈ 0, RSS < 400 MB.
- **B. Reactivity.** Dependency-indexed incremental evaluation vs today's full projection at 1k / 10k entities. Decide error policy: static errors reject the commit with op index and field path; runtime errors become per-field error values that render visibly instead of bricking the world.
- **C. Agent manipulation.** Same three prompts through (i) the CLI and (ii) a stdio MCP server, each with (a) today's low-level ops and (b) definitions + list expressions. Record ops, tokens, invalid-op rate, correctness.
- **D. Live modification.** Agent writer + human writer + viewer on one file. Replace world-wide revision conflict with per-entity/field conflict and automatic rebase of non-overlapping edits.
- **E. Self-extension.** Define → persist → discover in a fresh session → instantiate twice with different parameters in a different region.
- **F. Human interaction.** Three prototypes without a transcript: semantic zoom on a single plane; proposal ghosts with accept/reject; an in-world "ask here" object that anchors an intention to a place. Pick by trying them.

Exit: six ADRs with real numbers; object model in section 3 confirmed or amended.

**Status 2026-11-25.** A done (ADR 0001: Vello GPU for the viewer, Vello CPU for headless images, culling mandatory). B done (ADR 0002: incremental with full-pass fallback, faults as values, static cycle rejection, lazy `if`). C baseline done (ADR 0003: 6 of 6 real-agent trials passed on the prototype CLI; the curve task exposed the missing iteration vocabulary and the cost of unscoped inspection). Research notes on the three references are in `docs/research/references.md`.

**Amendment.** The remaining C variants (MCP, richer vocabulary), D (per-entity conflicts and rebase), E (parameterised definitions) and F (interaction prototypes) cannot be answered on the Python prototype without first building the very features under test. They are therefore run as the first modules of the Rust kernel and viewer, each still isolated behind its own tests and each still ending in an ADR with numbers, using `evals/run.py` and the baseline in ADR 0003 for comparison.

### Phase 2 — Kernel v2
Workspace layout:

```
crates/kernel   model, expressions, dependency graph, validation, geometry, spatial index (no I/O; builds for wasm32)
crates/store    SQLite op log + periodic snapshots, full history, presence table, proposals
crates/render   scene → GPU / CPU raster (PNG) / SVG
crates/medium   the one binary: `medium view | discover | look | apply | see | history | mcp`
spec/           conformance cases, protocol schema (JSON Schema, versioned)
worlds/initial  the default world as ordinary ops
```

Exit: all Phase 0 conformance cases pass on the Rust kernel, plus new cases for paths, groups, lists, definitions, relations, per-field errors and malformed input (fuzzed).

**Status 2026-11-25, first increment.** `crates/kernel` and `crates/store` exist and `cargo test -p medium-store --test conformance` passes 16 of 16 cases: the 11 prototype cases plus 5 new ones in `spec/conformance/05_v2_kernel.json`. Done: values with faults, the extended expression language (comparisons, lazy `if`, `fmt`, lists with `range map filter reduce sum len get join`), the `path` kind with computed points, static cycle and reference checks with structured errors (code, op index, location, hint), SQLite op log with snapshots and unlimited restore, SVG export. Not yet: incremental propagation (a full pass per space is used for now), groups and transforms, relations, definitions with parameters, per-entity conflict handling, events beyond click, time, the `medium` binary, fuzzing.

### Phase 3 — Agent interface
- Five verbs: `discover` (primitives, definitions, permissions, one example), `look` (scoped by id prefix, region or relation; compact output), `apply` (atomic batch; errors name op index, field path and a suggested fix), `see` (PNG of a region so the agent can check appearance), `history`/`restore`.
- Exposed twice from the same code: CLI and `medium mcp` over stdio. No listening port.
- Presence: agents write a cursor position and a one-line intent to an unrevisioned table; the viewer animates it.
- `AGENTS.md`, `CLAUDE.md`, `.mcp.json` and a Codex config snippet generated from the protocol schema so they cannot drift.

Exit: a fresh `claude` and a fresh `codex` session each build a small reactive object from one sentence with no help.

### Phase 4 — Initial world
- One continuous plane with semantic zoom; no native widgets. Inspector, history ribbon, capability shelf and navigation are world entities built from definitions in a `shell` group.
- Live agent cursors with trails, proposal ghosts, motion only when state changes, frame-on-demand so the idle viewer uses no CPU.
- Typography and palette pass with a bundled open-licensed typeface.
- Visual target is the multi-cursor reference image supplied on 2026-11-25: near-black field with a faint blocky texture; every participant (each agent, and "you" in orange) is an arrow cursor with an outlined monospace name tag in its own hue; each cursor leaves a curved trail that tapers and fades to transparent; a single white interlaced-knot glyph sits at the centre. Each of those is a renderer requirement the current Tk viewer cannot meet and Experiment A must test explicitly: cubic curves, variable-width strokes, alpha gradients along a stroke, a monospace face, and colour-emoji glyphs in text.
- Cursors, tags, trails and the centre glyph are world entities driven by the presence table (Phase 3), not viewer overlays, so an agent can restyle them (Demonstration 5).

Exit: screenshot review plus "delete the inspector definition, restore it from history" works.

### Phase 5 — Demonstrations and evaluation
- Demos 1–5 built by real agents from the prompts in the mission, recorded as replayable op logs.
- Demo 6: you supply the unseen request at that moment.
- `evals/run.py` drives `claude -p` and `codex exec` headless against a temporary world, sequentially, and records completion, ops, tokens, invalid-op rate, recovery, time to first result. Results go in `docs/research/results.md` verbatim.

Exit: all six demos pass their checks on both agents, or the failures are documented.

### Phase 6 — Release
Quick start, object-model reference, demo script, export semantics table (what SVG/PNG preserve and lose), known limitations, roadmap, license, dependency list.

## 5. Machine guardrails (applied throughout)

- The project stays local: git commits only, no remote, no push, nothing published, until the owner says otherwise.
- Rust was installed with Homebrew's keg-only `rustup` (toolchain 1.100.0, minimal profile, 451 MB). It is not on `PATH`; use `"$(brew --prefix rustup)/bin/cargo"`. `.cargo/config.toml` pins builds to 4 jobs.
- Builds: `cargo build -j 4` under `nice`; never two builds at once; no file watchers or background dev servers.
- At most one viewer process; it is closed after each check.
- Benchmarks capped at 50k entities and 30 s each, run one at a time, RSS printed.
- At most two subagents at a time, and never while a build is running.
- Real-agent evaluations run sequentially, one session at a time.
- `target/` size checked at each phase boundary; `cargo clean` on stale experiment crates.
- Your existing `.medium/world.sqlite` is never written by tests; everything uses `MEDIUM_DB` in a temp directory.

## 6. What needs your yes

1. Installing Rust with `rustup` (writes to `~/.rustup` and `~/.cargo`, about 1.5 GB).
2. `git init` in this folder.
3. Running paid headless `claude` / `codex` sessions for Experiment C and Phase 5 (a few dozen short runs in total, on your accounts).
4. The direction in section 2. If you would rather stay in Python/Tk, the plan shrinks to Phases 1-B, C, D, E and a much more modest Phase 4.
