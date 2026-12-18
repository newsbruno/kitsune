# ADR 0001 — Rendering: one scene vocabulary, Vello on GPU for the viewer, Vello CPU for headless images

Status: accepted, 2026-11-25. Evidence: `experiments/a_render/` (`out/results.jsonl`).

## Question

Which renderer can draw thousands of independently addressable vector entities, with curves, alpha gradients and text, inside a frame budget on this machine without loading it heavily?

## Candidates

| Candidate | Version | Notes |
|---|---|---|
| Vello | 0.12.0 on wgpu 30 (Metal) | GPU compute renderer |
| Vello CPU | 0.4.0 | CPU sparse-strip renderer from the same project, single-threaded here |
| tiny-skia | 0.12.0 | CPU Skia subset |
| Tk canvas (current prototype) | Tk 9 | Not timed: it cannot draw a stroke with an alpha gradient at all, which the visual target requires |

## Method

One binary, one process per configuration. The scene is built from groups of four entities modelled on the multi-cursor reference image: a wide cubic "trail" stroked with a gradient that fades to transparent, a stroked cursor arrow, a stroked rounded name tag, and a text label drawn as glyph outlines (Menlo, via skrifa). Target 1920×1200. 24 frames with a small pan each, first 4 discarded, medians reported. `fit` shows every entity at once (worst case); `zoom` is 2× scale; `+cull` skips entities whose bounding box is outside the viewport. GPU frames are timed until the GPU reports the work done.

## Results (release build, median ms per frame)

| Entities | View | Vello GPU | Vello CPU | tiny-skia |
|---:|---|---:|---:|---:|
| 1,000 | fit | 2.1 | 3.3 | 15.7 |
| 1,000 | zoom + cull (170 drawn) | 0.9 | 1.1 | 6.4 |
| 10,000 | fit | 6.3 | 19.4 | 64.2 |
| 10,000 | zoom | 5.0 | 6.8 | 19.2 |
| 10,000 | zoom + cull (171 drawn) | 1.3 | 1.2 | 6.0 |
| 50,000 | fit | 19.2 | 79.6 | 190.6 |
| 50,000 | zoom | 19.6 | 29.4 | 74.1 |
| 50,000 | zoom + cull (171 drawn) | 1.0 | 1.2 | 6.6 |

Peak RSS at 50,000 entities: Vello 360 MiB, Vello CPU 234 MiB, tiny-skia 198 MiB (about 190 MiB of each is the benchmark's own entity list, which stores a full path per entity). At 10,000: 101 / 65 / 54 MiB. CPU use: Vello 0.55–0.85 of one core while rendering continuously; the CPU renderers exactly one core. Vello needs about 0.9 s once to compile shaders; the CPU renderers start instantly.

Visual check: the Vello and Vello CPU images of the same view are indistinguishable by eye (`0001-sample.png` is the CPU output). Curves, gradient fade and small text are clean in both.

## Gate

"10,000 entities at ≤ 16 ms, RSS < 400 MB": Vello GPU passes (6.3 ms, 101 MiB). Vello CPU misses the all-visible case single-threaded (19.4 ms) and passes every zoomed case. tiny-skia fails.

## Decision

1. The kernel emits a renderer-neutral scene in kurbo/peniko terms (paths, affine transforms, solid and gradient brushes, strokes, layers). Both Vello renderers consume exactly that vocabulary, so there is one projection code path.
2. The interactive viewer uses Vello on the GPU.
3. Headless output (the agent's `see` verb, tests, PNG export) uses Vello CPU: no window, no GPU, no shader start-up, identical look.
4. tiny-skia is dropped.
5. Viewport culling through a spatial index is mandatory, not an optimisation: with it every case costs about 1 ms regardless of world size; without it 50,000 entities miss the budget on every renderer.

## What this experiment did not answer

- Windowed presentation and idle CPU. The design is frame-on-demand (draw only when state or the camera changes); to be measured when the viewer exists.
- Half of Vello's 50,000-entity frame is this benchmark re-encoding every path each frame. Caching encoded sub-scenes per group (`Scene::append`) is the known remedy and is untested.
- Native glyph runs, hinting and colour emoji. Text was drawn as plain outlines, which is the conservative case for speed but says nothing about emoji.
- Variable-width (tapering) strokes: none of the candidates has them. A taper must be produced as a filled outline by kernel geometry.
- Vello CPU's optional multithreading.
