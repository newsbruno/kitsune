# Quick edits: a small model proposes, the kernel checks

Steps 4 and 5 of the plan. A person points at one part and types a few words ("wider", "um pouco mais pra esquerda", "make it red"). A small model reads the sentence into one typed decision; the kernel applies the operations on a copy and checks them; the window draws that result while the person is still typing, and Return commits it.

## How it works

- **The model** (`crates/quick`): a linear reader over hashed words, word pairs and letter groups, about 1.3 million weights. It makes three decisions: which of 27 edits or "other", how much (unsaid, a little, a lot), which colour. It is trained inside the engine in 0.3 s, from 40,000 sentences the engine writes itself in English and Portuguese, plus the edits this person confirmed before (`.medium/quick-examples.tsv`). Reading a sentence takes about 4 microseconds. No library, no download.
- **Exact values are not guessed**: a number ("by 40", "to 300 px", "50%"), a quoted text, a hex colour are read from the sentence as written.
- **The kernel checks**: the operations are applied on a copy and the space is projected again. The part must have done what the decision says (moved left, become wider, changed look). A width its column overrides, a position the layout decides, a text that comes from data: no quick edit, with the reason. A valid result that runs past the window is flagged.
- **Anything else goes to an agent**, as before: behaviour, conditions ("on hover", "only when empty"), questions, new parts, and whatever the model is less than 70% sure of.
- **In the window**: with a part inspected, the edit read in what is typed is drawn in place after a 0.16 s pause, with one line saying what it is ("Width 140 → 224"). Return applies it as the person's own change (⌘Z takes it back, and takes the example back too). ⇧Return sends the sentence to an agent instead.
- **Command line**: `./medium quick SPACE ID "words" [--apply]`, `./medium learn [--file TEST.tsv]`; `./medium intend` tries the quick edit first and holds it as a proposal.

## Measured

The test sentences were written by Codex from `prompt.txt`, which describes the edits and has never seen the engine's own sentences: three sets of 448 (27 edits × 14, 70 "other"), half Portuguese. Sets A and B were used to improve the engine's teaching sentences. Set C was scored once, after everything was fixed.

| | Set A, first version | Set C, final |
|---|---|---|
| Edit read right, all sentences | 81.0% | 80.8% |
| Sentences it acts on | 75.4% | 57.4% |
| Right when it acts | 88.8% | 96.9% |
| Right when it acts, counting the same change as right | | 98.8% |
| Wrong edits per 100 sentences | 8.5 | 1.8 (0.7) |
| Behaviour and other requests left to the agent | 74.3% | 100% |
| Simple edits left to the agent | 15.3% | 32.0% |
| Amount right, when the edit is right | 98.4% | 97.3% |
| Colour right, when the edit is right | 69.2% | 92.9% |

"The same change": with a number that sets the value ("set the width to 120"), widening and narrowing produce the same operation, so reading one for the other is not a wrong edit.

While typing, letter by letter with no pause (set C): the preview is right at 24% of letters, wrong at 10%, absent at 66%; the right one first appears about two thirds of the way through the sentence. The pause in the window hides most of the wrong ones; this was not measured with people.

On a scratch world, one edit from the command line takes about 4 ms, nearly all of it loading fonts and projecting; the same request through an agent took 7 to 13 s before.

Full numbers: `results-set-a.json`, `results-set-b.json`, `results-set-c.json` (final version of the model on each set).

## What it says

- The line at 70% is the trade: it acts on a little over half of what people type and is right 97 to 99 times in 100 there. Lower the line and it acts on more and is wrong more (the files have the whole table).
- It reads all sentences right only 81% of the time. What makes it usable is that it knows when it does not know, the kernel refuses what does not apply, and the person sees the result before committing.
- The misses that remain are mostly direction ("more see-through" read as more opaque) and near pairs (gap against padding). A linear reader has no way to compose words it has not seen together.

## Limits

- The 70% line was chosen after seeing the tables for all three sets, C included.
- The test sentences come from one model (Codex), not from people using the window.
- The step-3 pixel network is not used for the preview. The preview is the kernel's exact result of the proposed operations, which is both faster and exact; the learned part is only the reading of the sentence.
- Learning from the person's confirmed edits is wired (they are saved, and used the next time the model trains, at the window's start) but its effect was not measured.
- A request that goes to an agent still shows no preview while the agent works.
- 27 edits on one part. Moving a part inside a layout, reordering, and anything about several parts go to the agent.
