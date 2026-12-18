# ADR 0003 — Agent interface: what real agents did with the prototype, and what the next interface must change

Status: baseline accepted, 2026-11-25; comparison variants pending the Rust kernel. Evidence: `evals/results/c1-cli-prototype/` (summary, final worlds, agent transcripts), harness `evals/run.py`.

## Method

Fresh headless sessions of Claude Code 2.1.331 (`claude -p`) and Codex CLI 0.167.1 (`codex exec`), default models, no engine-specific training. Each ran in an empty folder containing only `AGENTS.md`, `CLAUDE.md` and a `medium` shim that logs every engine call. Three one-paragraph requests: extend the finance space with a reserve and runway; build a Lissajous curve with controls and a link from the home space; build a five-task board with status cycling and live counts. Each result was checked by code that exercises the built objects (clicks controls, changes inputs, compares resolved values), not by reading the agent's report. One run per cell.

## Results

| Agent | Task | Pass | Time | Engine calls | Applies (rejected) | Sent to engine | Read from engine | Agent-reported tokens in / out |
|---|---|---|---:|---:|---:|---:|---:|---|
| Claude | finance | yes | 132 s | 37 | 5 (0) | 3.0 KB | 14.6 KB | 755 k / 10.5 k, $1.14 |
| Codex | finance | yes | 66 s | 38 | 12 (2) | 3.7 KB | 112 KB | 246 k (228 k cached) / 3.1 k |
| Claude | curve | yes | 391 s | 51 | 5 (0) | 74 KB | 55.7 KB | 1,631 k / 32.0 k, $2.14 |
| Codex | curve | yes | 82 s | 36 | 4 (0) | 194 KB | 2,448 KB | 249 k (227 k cached) / 4.2 k |
| Claude | board | yes | 213 s | 34 | 5 (0) | 12.5 KB | 318 KB | 1,479 k / 17.8 k, $1.57 |
| Codex | board | yes | 77 s | 45 | 9 (2) | 25.8 KB | 530 KB | 295 k (270 k cached) / 4.0 k |

Token figures are each tool's own accounting, summed over turns and dominated by cached context; they are not comparable between the two agents.

## Findings

1. **The loop works without training.** 6 of 6 passed functional checks on first attempt from a 15-line instruction file. 4 of 40 applies were rejected (all Codex) and every one was recovered from.
2. **The vocabulary forces agents out of the medium.** A curve costs 670–790 bytes per segment because each segment repeats the full expression. Both agents responded by writing a Python generator to unroll it. Claude's sandbox refused Python, so it wrote 92 segments by hand: 32,000 output tokens, 6.5 minutes, $2.14. Needing a second programming language to draw one curve is precisely what this project exists to remove.
3. **Observation is far too expensive.** `inspect SPACE` returns source and resolved values for every entity; Codex pulled 2.4 MB while building the curve. Agents inspect broadly because there is no cheap, scoped, summarised view.
4. **Guarded arithmetic needed workarounds.** With an eager `if` and no comparison operators, both agents invented `max(1, burn)` tricks to avoid dividing by zero.
5. **A shell CLI is sufficient for capability.** Nothing here required MCP. Whether MCP reduces cost or errors is still open.

## Decisions for the next interface

1. Expressions get lists and iteration, and `path` takes a computed point list, so a curve is one entity (target: the Lissajous request in under 5 KB sent).
2. Comparison operators and lazy `if` (already in ADR 0002).
3. A scoped `look` verb replaces `inspect`: source only by default, resolved values on request, filter by id prefix, region or relation, and a hard byte budget with an explicit truncation notice.
4. Keep the CLI as a first-class interface; add stdio MCP beside it from the same code.

## Comparison on the Rust engine (same prompts, same checks, 2026-11-25)

Evidence: `evals/results/c2-cli-rust/`, `evals/results/c3-mcp-rust/`. All 12 runs passed. These used the first kernel increment (lists, comparisons, lazy `if`, `path`, scoped `look`), before groups, parts and sliders existed.

| Agent | Task | Prototype CLI | Rust CLI | Rust MCP |
|---|---|---|---|---|
| Claude | finance | 132 s · 37 calls · 3.0 KB sent · 14.6 KB read · $1.14 | 84 s · 11 · 2.7 KB · 13.8 KB · $0.66 | 59 s · 11 · 2.7 KB · 15.2 KB · $0.56 |
| Codex | finance | 66 s · 38 · 3.7 KB · 112 KB | 41 s · 14 · 2.8 KB · 16.1 KB | 89 s · 15 · 2.8 KB · 16.0 KB |
| Claude | curve | 391 s · 51 · 74 KB · 55.7 KB · $2.14 | 149 s · 13 · 5.2 KB · 29.2 KB · $0.97 | 124 s · 13 · 6.5 KB · 22.4 KB · $0.87 |
| Codex | curve | 82 s · 36 · 194 KB · 2,448 KB | 91 s · 14 · 8.1 KB · 23.5 KB | 120 s · 15 · 7.6 KB · 24.6 KB |
| Claude | board | 213 s · 34 · 12.5 KB · 318 KB · $1.57 | 188 s · 17 · 8.6 KB · 23.5 KB · $1.26 | 106 s · 8 · 9.7 KB · 11.2 KB · $0.67 |
| Codex | board | 77 s · 45 · 25.8 KB · 530 KB | 141 s · 11 · 18.6 KB · 13.4 KB | 128 s · 11 · 15.2 KB · 11.7 KB |

What the numbers support:

- **Engine calls fell by roughly two thirds** in every cell (34–51 down to 8–17).
- **The curve became one entity** for both agents on both fronts. Bytes sent for it fell from 74–194 KB to 5–8 KB, and neither agent wrote a generator program.
- **Bytes read fell sharply wherever the prototype had been dumped**: Codex's curve went from 2.4 MB to 24 KB.
- **Claude's cost fell in every cell**, by 20% to 57%.
- **Codex was not faster.** Its wall-clock time rose on four of six cells even though it made fewer calls and read far less. One run per cell cannot say why; reading the guide (5 KB) is a fixed cost the prototype did not have.
- **MCP versus CLI is not settled.** Claude was faster and cheaper over MCP in all three tasks; Codex was slower over MCP in two of three. Both fronts stay.
- Rejected batches: 1 of 24 on the CLI front, 1 of 24 on MCP, both `invalid_action` from Codex on the board, both recovered.

Limits of this evidence: one run per cell; default models; three tasks; the agents' own token accounting.

## Still open

- Repeated runs per cell, so that differences between agents and fronts can be told from noise.
- The same comparison with the later vocabulary (parts, sliders, `see`).
