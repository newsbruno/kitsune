# ADR 0005 — Growing without growing the kernel: functions with tests, parts with parameters

Status: accepted, 2026-11-25. Evidence: `spec/conformance/06_v2_structure.json` (last case), `worlds/build_initial.py`.

## Problem found in the prototype

`register` copied a whole space and `use` pasted it as a new space. Nothing could be placed twice in one space, given different inputs, or bound to live values, so nothing was really reusable.

## Decision

Two kinds of capability, both ordinary data in the world's library:

- **Function**: `define` adds a named pure expression with parameters. Afterwards `["name", args...]` is valid anywhere, exactly like a built-in operator. A function may not reference entities and may not recurse. It carries `tests` (arguments and expected result) that must pass or the definition is refused.
- **Part**: any group can be registered with a list of its state entities as parameters. `use` places an independent copy anywhere, under a new id prefix, with arguments that may be literals or expressions referring to the destination space. The copy records which version it came from.

Instantiation is plain copying with renamed references, so the evaluator has no notion of "component". A part must be self-contained; a reference to something outside its group is refused with a hint to make it a parameter.

## What was verified

A `lerp` function is defined, tested by the engine, and used inside a part. The part is placed twice in another space, once bound to a live value and once to a constant; changing the live value moves only the bound instance and never the original. The starter world's slider is built this way and instantiated eight times across two spaces.

## Open

Instances do not follow new versions of their part. Deleting a function that is in use is not possible (there is no delete for the library yet).
