# ADR 0009 — A sandboxed code escape hatch, and simulated time

Status: accepted, 2026-11-26. Evidence: the native-function and simulation cases in `spec/conformance/06_v2_structure.json`.

## The escape hatch

**Problem.** Expressions are total and loop-free by design. That is what makes them safe to evaluate on every change, and it is also why some things a developer expects are impossible or absurdly slow: iterating to convergence, a numeric kernel, anything with a real loop.

**Options considered.** (a) Add loops to the expression language: loses the guarantee that evaluation ends. (b) Call out to a host language: breaks the rule that world content cannot reach outside the engine. (c) Embed a scripting language such as Lua: a large trusted surface and its own standard library to lock down. (d) WebAssembly with no imports, interpreted.

**Decision: (d).** A library function may be given as WebAssembly text. It is parsed and validated when defined, must export `f` over f64 values with an arity matching its declared parameters, and may import nothing, so it has no way to observe or affect anything but its arguments. It runs in an interpreter with a work allowance and a memory cap. It carries tests like any other function, and it is called exactly like one. A function that never returns becomes a fault value on the field that called it; the rest of the world is unaffected (asserted in conformance).

**Cost.** Two dependencies in the kernel, which until now had one. Writing WebAssembly text by hand is unpleasant, which is acceptable for an escape hatch and a reason not to reach for it first.

## Simulated time

**Problem.** `["time"]` gives motion as a function of the clock, but not state that evolves: a falling ball, a queue filling up.

**Decision.** A `tick` behaviour on any entity is a set (or several) that may read `["dt"]`. The open window steps it about thirty times a second in its own copy of the world and commits nothing, exactly as it treats a drag in progress. The same step is available as an ordinary operation (`activate` with `tick`), which is how it is tested and how an agent can check its own simulation.

**Why not commit each step.** Thirty revisions a second of history that nobody wants, and conflicts with every other writer.

**Consequence.** A simulation belongs to a window, not to the world. Two people watching would see two simulations. That is a real limit and is listed as one.
