# A learned transition, measured against the kernel

The question: how far does a small neural network get as `f` in `S(t+1) = f(S(t), I(t))`, on a 64 x 64 world of a few coloured objects, when the engine's kernel is the teacher and the judge?

## What was run

- **Data**: `./medium teach --episodes N --steps 8 --seed S --out DIR`. Each episode is a small world changed one instruction at a time: create, move, resize, click (switches the object on or off), delete, recolour. Every next state is computed by the real kernel and read from the renderer's own commands, so the examples are exact. A state is 6 channels a cell (r, g, b, object, clickable, on); an instruction is 18 numbers (which of the six, where the pointer is, the amounts, the colour).
- **Model**: `train.py`, a U-Net of 1.29 million parameters that reads the state and the instruction and writes the next state. Its answer is read back onto states that can exist (nearest real colour, marks yes or no).
- **Judged** on episodes it never saw: one step from a true state, and running on its own output for 8 and 24 steps.
- **Cost**: PyTorch already on the machine, GPU (MPS) with two CPU threads at low priority; 12 minutes for 12,000 transitions, 25 for 24,000.

## Results

| | 12,000 transitions | 24,000 transitions |
|---|---|---|
| Cells right, one step | 99.3% | 99.6% |
| Cells that had to change, right | 95.7% | 96.3% |
| Whole state exactly right, one step | 42.8% | 50.1% |
| ... create | 36% | 51% |
| ... move | 0.4% | 5% |
| ... resize | 16% | 33% |
| ... click | 76% | 79% |
| ... delete | 65% | 64% |
| ... recolour | 58% | 60% |
| On its own output, exactly right after 8 steps | 14% | 22% |
| On its own output, exactly right after 24 steps | 4% | 10% |
| On its own output, cells right after 24 steps | 91.5% | 92.7% |

Full numbers: `results-12k.json`, `results-24k.json`.

## What it says

- The network learns what each instruction means. Almost every cell is right, and the picture it draws looks right.
- It is rarely exactly right. A moved object lands a cell off or with a ragged edge in 95% of cases; half of all states have at least one wrong cell.
- Errors accumulate. Run on its own output, one state in ten is still exact after 24 steps. The kernel is exact after any number.
- Twice the data bought seven points of exactness. Scale helps, slowly; nothing here suggests it reaches the kernel's 100%.

So a learned `f` cannot be the state of record for an application: a company's records cannot be 99.6% right. It can be what the proposal's picture shows first: a guess drawn at once, replaced by the kernel's exact state. And the place for learning is the step the kernel does not do, turning an intention into operations, with the kernel executing and checking them.

## Limits of this experiment

- One model size, one training recipe, two data sizes, at most three objects. A larger model or longer training would move the numbers; the direction of the conclusion is what the two runs support, not a proof.
- The instruction already carries exact amounts (move by 4, -1). Language ("a bit wider") was not tested.
- The data and the trained weights are not in the repository; the two commands above regenerate them.
