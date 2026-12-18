# How Kitsune works inside

For people who want to read or change the code. The [README](../README.md) explains what Kitsune is and how to use it.

## The technology behind Kitsune

A person can drag a point on a chart. An agent can ask for that point by name, read the formula behind it, and propose a change. How do both of them know they are talking about the same thing?

Kitsune gives each object a stable address within its space. Every new world contains a small forecast called Capital, which the examples here use. `plan` identifies it, `hires.value` holds the hiring assumption, and `net` holds the monthly surplus. The desktop viewer, browser host and agent tools use those identities to work on the same saved model.

```mermaid
flowchart TD
    Desktop["Desktop input"] --> Edit["Proposed edits"]
    Agent["CLI or MCP agent"] --> Edit
    Browser["Browser input"] --> Edit
    Edit --> Kernel["Rust kernel validates the batch"]
    Kernel --> Store["SQLite history and review policy"]
    Store --> Review["Held for review"]
    Review -->|Approved| Kernel
    Store -->|Committed| World["Current world"]
    World --> Project["Evaluate formulas and lay out objects"]
    Project --> Draw["Vector drawing commands"]
    Project --> Read["Structured values for agents"]
    Draw --> GPU["Desktop GPU"]
    Draw --> CPU["Browser frames and PNG previews"]
```

### A formula has an address

Run `./medium look plan net --resolved`. The response includes both the saved definition and the number it currently produces. Here is the formula from the starter world, with whitespace added for readability.

```json
["-",
  ["@", "rev.value", "value"],
  ["+",
    ["@", "cost.value", "value"],
    ["*", 6000, ["@", "hires.value", "value"]]
  ]
]
```

Read it from the outside in. Subtract operating costs and the cost of new hires from revenue. The `@` entries are references. The final `value` names the field to read. Changing the number of hires leaves the formula intact.

The [expression evaluator](../crates/kernel/src/expr.rs) compiles these small JSON trees and resolves references to field slots. It can filter a list, sum a series or choose a branch of a calculation. The dependency graph determines evaluation order. A circular definition is rejected. A calculation that temporarily fails, such as division by zero, can report a fault on the affected field and recover when the input changes.

### How a screen takes shape

A chart can be a group containing a path, labels and a few formulas. The path reads the data. The labels format its values. A drag behavior can write a new assumption. A repeated group stores one template for an entire list, so the same edit can change every row in a table.

The renderer turns computed positions, text and geometry into drawing commands. The reference frame is 900 × 540 logical units. A space can also read the current window dimensions and adapt its layout. The desktop viewer supports pan and zoom. A portal can show another space inside the current one.

| Layer | Technology | What it does |
| --- | --- | --- |
| [Computational kernel](../crates/kernel/) | Rust 2024 and `serde_json` | Validates entities, evaluates expressions, checks data shapes and applies behaviors. |
| [Geometry and typography](../crates/render/) | Kurbo and Skrifa | Builds vector paths, measures text and extracts glyph outlines. |
| [Desktop](../crates/viewer/) | Winit and Vello | Handles input and paints the scene on the GPU. |
| [Browser host](../crates/medium/src/web.rs) | Rust HTTP server, Vello CPU and browser canvas | Draws PNG frames on the host and receives clicks, typing and scrolling from each browser. |
| [Persistence](../crates/store/) | SQLite through `rusqlite` | Stores the current world, edits, snapshots, proposals and collaboration state. |
| [Agent interface](../crates/medium/src/main.rs) | JSON over the CLI and MCP over standard input and output | Lets an agent discover capabilities, read selected objects, submit changes and inspect a rendered preview. |
| [Quick edits](../crates/quick/) | A small local classifier written in Rust | Interprets short requests such as “a little wider” as a limited set of edits and checks the proposed result on a copy. |

The browser approach gives a teammate a way to join without installing Rust. It also puts rendering work on the host. A larger team, a high-resolution display or a slow network can change the experience. An agent doing a calculation can read structured values directly without downloading a frame.

### What happens when two people edit at once?

Each batch names the revision its author saw. The store checks intervening edits inside a SQLite transaction. Independent changes can be replayed against the latest world. A conflicting edit can be rejected so the author can inspect the newer value. A batch held for approval stays separate from the committed world.

Kitsune records operations and normally takes a snapshot every 32 revisions. Restoring a revision creates a new point in history. Presence, cursor activity and review policy live outside the saved scene. Moving a cursor therefore creates no undo step.

### How Kitsune gains a new ability

An agent can register a function with examples that must pass, package a group as a reusable part, or save an entire space as a starting point. A function can then appear inside another formula. A new view can use it without access to the conversation in which it was created.

For numerical work that is awkward to express as a formula, the kernel accepts [WebAssembly text](../crates/kernel/src/native.rs). Wasmi interprets the module with numeric inputs and a numeric result. The module may import nothing. A call has a 16 MiB linear memory limit and a fuel budget of 20 million units. Those limits apply to the calculation. A separately authorized coding agent or connector runs under its own host permissions.
To try this from the command line without calling a model, follow [Try the protocol yourself](walkthroughs.md#try-the-protocol-yourself).

## Explore the implementation

Run these commands from the repository root after building. They inspect the current world.

```sh
./medium discover
./medium look plan net --resolved
./medium history 5
./medium audit plan
./medium company
```

| If you want to understand… | Start here |
| --- | --- |
| How an agent works inside Kitsune | [Agent instructions](../AGENTS.md), [agent guide](agent-guide.md) and `./medium guide` |
| How values, expressions and interactions fit together | [Object model](object-model.md) and [kernel](../crates/kernel/) |
| How edits, history and team state persist | [Store](../crates/store/src/) |
| How records, company files and approvals work | [Records that outlive a screen](walkthroughs.md#records-that-outlive-a-screen) |
| How the desktop and browser experiences are drawn | [Renderer](../crates/render/), [viewer](../crates/viewer/) and [browser host](../crates/medium/src/web.rs) |
| What has been measured | [The numbers](../README.md#the-numbers), [evaluation harness](../evals/), [quality benchmark](quality-benchmark.md) and [known limitations](limitations.md) |
| How to implement the next milestone | [Engineering guide](engineering-guide.md) |

Run the kernel and storage tests with `cargo test --release --jobs 1 -p medium-kernel -p medium-store`. Some evaluation scripts launch paid agent sessions. Read the script before running an evaluation.
