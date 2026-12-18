# Reference notes

Read on 2026-11-25. Each note separates what the source says from what this project takes from it. Parts marked *unverified* came from an automated summary of text that was truncated during retrieval and still need a check against the full source.

## Dario Amodei, Cheeky Pint interview

Source: https://cheekypint.transistor.fm/5/transcript (the X clip in the brief was not retrievable).

What it says (*unverified*: this portion lies in the second half of the transcript, which was only summarised):

- Today's AI interfaces are compared to skeuomorphic early web pages: a new capability dressed in an old form.
- The core mismatch is between agents that finish work end to end and humans who, when something is wrong, must get deep into the details. He frames it as an unsolved interface problem.
- Watching an agent constantly can make delegation slower than doing the work yourself; most of the time it should need little attention.
- Wrong answers read exactly as fluently as right ones, so the surface gives no cue about where to look.

What we take from it:

1. Attention must be cheap by default and depth available on demand: semantic zoom from "a region is being worked on" down to one field's expression and its history.
2. The medium should make uncertainty and change visible in the place they occur, rather than in a report: proposals drawn as ghosts, authored edits traced on the object, faults shown on the field (ADR 0002).
3. Intervention acts on the same objects the agent acts on. There is no separate review surface.

## Dynamicland FAQ

Source: https://dynamicland.org/2024/FAQ/ (read in full).

What it says:

- Realtalk is a computing environment made in itself. Objects notice things, make statements and express wishes; rules have the form "when you see this, say that". It is a coordination language in the Linda tradition, with ordinary languages filling in the details.
- Stated values: visible, physical, spatial, communal, authorable, improvisational, local, reality-oriented. Nothing hidden, no black box. No apps and no "users".
- It is explicitly critical of current AI and of agent-like assistants, on the grounds of visibility, agency and understanding, and it prefers to minimise what the computer knows. It rejects screen-bound and head-mounted computing.

What we take from it, and where we knowingly depart:

1. Taken: the environment is authored in itself; everything that acts is an inspectable object; no app or user abstraction in the kernel; local-first.
2. Taken as a design test: an agent's contribution must leave the world *more* legible, not less. Every agent edit is an ordinary, attributable, reversible transaction on visible objects, in the same vocabulary a person uses.
3. Departure, stated plainly: this project is on a screen and puts an AI agent inside the environment. Dynamicland's authors would object to both. We adopt its philosophy of visibility and authorability, not its conclusions about AI or physicality.
4. Open idea for Experiment E/F: statements and "when" rules as the form for behaviours and relations, instead of per-entity click handlers.

## affectUI

Source: https://www.affectui.com/

What it is: a catalogue of React components for AI products (a UI kit). Used here only as visual and interaction reference; none of its code or component model is adopted.

Patterns worth translating into world entities:

| Pattern | Behaviour described | Our translation |
|---|---|---|
| Agent cursors | Named live pointers, text typed letter by letter | Presence entities driven by the presence table |
| Agent trail | A light running along the path into the current step | Fading trail path behind each cursor |
| Checkpoints | A run as a line; rewinding branches, the old attempt fades but stays | History ribbon; restore creates a new revision, old ones remain |
| Approval gates, plan review | Work pauses for a human decision | Proposals: transactions rendered as ghosts until accepted |
| Steering, autonomy dial | Queue or interrupt; from "runs on its own" to "asks first" | Per-agent policy entity: which regions need proposals |
| Ledger with undo | Each change individually reversible | Per-transaction revert from the history ribbon |
| State machine | Current state glows, transitions are counted lines | Relations drawn as connectors with live emphasis |

Colour conventions named on the page: blue for agents, amber for waiting, red for a decision needed. Motion: glides between states, rolling numbers, light running along connectors. Typography was not retrievable.

## The owner's visual reference (image, 2026-11-25)

Near-black field with a faint blocky texture; arrow cursors with outlined monospace name tags, one hue per participant, "you" in orange; curved trails that taper and fade; a white interlaced knot at the centre. Experiment A reproduced the cursor, tag and fading trail with the chosen renderer (`docs/adr/0001-sample.png`).
