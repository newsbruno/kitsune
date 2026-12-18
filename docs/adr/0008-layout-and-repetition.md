# ADR 0008 — Layout and repetition belong in the kernel

Status: accepted, 2026-11-26. Evidence: `spec/conformance/06_v2_structure.json` (the layout and repetition cases), the quality benchmark in `evals/results/quality/`.

## Problem

The owner's judgement after using the engine: what agents build looks like a tidy prototype, not a product. Looking at why: every position was a hand-written coordinate in a fixed frame, with text widths guessed at 0.54 × size per character, and every row of a list was a separate hand-made set of entities. Agents responded sensibly, with conservative grids and generous gaps, and still produced overlaps.

## Decisions

1. **Layout is a pass after evaluation.** A group with `layout` measures and places its members (row, column, grid; gap, pad, align, justify, grow) and sizes itself to them. The result is geometry per entity in the projection. Expressions never read it, so there is no cycle to guard against and the evaluator is unchanged.
2. **Text is measured by whoever draws.** The kernel defines a `Measure` trait and ships a font-free estimate; the renderer supplies the real font. Validation, tests and conformance use the estimate, so their results are identical on every machine; what the person sees uses real metrics.
3. **A panel is a group with a fill.** Cards, buttons, tags and table rows are containers that fit their content, not rectangles someone sized by hand.
4. **Repetition is a source transform.** A group with `each` is unrolled before projection into one copy per item (`row.0`, `row.1`), with `["item"]` and `["index"]` substituted. The world stores only the template. A template with no items is still validated as if it had one.
5. **Copies cannot be written to.** Behaviour inside a template sets state outside it. This keeps the stored world free of generated entities at the cost of some awkwardness (see limitations).
6. **Agents get a reviewer.** `audit` measures with real fonts and reports overlapping text, things outside the frame and unreadable sizes; `look` reports each entity's final box.

## Verified

Exact geometry for column, row, grow, stretch, centre, wrap, hug and grid, and for a registered part placed inside another layout (conformance, estimated metrics). A six-row sortable, selectable table from 27 stored entities. The starter world's five spaces audit clean.

## Not verified here

Whether agents produce better interfaces with it. That is what the quality benchmark is for; its pictures are the evidence, and it had not finished when this was written.
