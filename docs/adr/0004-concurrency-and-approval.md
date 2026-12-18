# ADR 0004 — Editing together: rebase by entity, clicks always land, proposals for protected spaces

Status: accepted, 2026-11-25. Evidence: `spec/conformance/06_v2_structure.json` (first case), `crates/store/tests/approval.rs`.

## Problem found in the prototype

The world had one revision counter and every commit had to name the latest one. If an agent committed while a person's click was in flight, the click was refused with a dialog. With an agent working continuously, that makes the person a second-class editor of their own world.

## Decision

1. A batch names the revision it was based on. If the world has moved on, the store looks at what was written since: if no other author wrote the same entity, the batch is applied to the current world and validated there. The reply says how many revisions it was replayed over.
2. `activate` (a click or drag) never conflicts. Its expression is evaluated against the current world, which is what the person saw a moment ago plus whatever changed.
3. Writing an entity someone else wrote since your base is a `conflict` that names the entity, the author and the revision.
4. A space can be marked `ask`. Batches from any author other than the person that touch it are validated and then held as proposals. The viewer draws what would change as ghosts with accept and reject beside them. Accepting applies it to the world as it is at that moment; if it no longer applies it is marked stale rather than forced.
5. Presence is written on every commit (the centre of the last entity touched) and on request, outside the revision history.

## What was verified

Two authors editing different entities from the same base both succeed; the same entity conflicts; a click from a stale base lands; a held proposal applies under its author's name after the person accepts; a proposal overtaken by a conflicting human edit goes stale.

## Not verified

Two processes writing at the same instant (SQLite's immediate transactions serialise them, but there is no stress test). Usability of the ghost-and-accept interaction with a real person.
