# ADR 0006 — Interaction without a transcript

Status: accepted as a starting point, 2026-11-25. Not evaluated with users.

Three ideas were built into the viewer rather than prototyped separately, because each needed the real renderer to judge:

1. **Places inside places.** A portal shows another space live in miniature. Clicking it zooms the camera until the miniature exactly fills the frame, then swaps spaces; because the miniature is the same drawing at a smaller scale the swap is not visible. Escape reverses it. Overview and detail are one continuous motion, and the overview is always current.
2. **The agent is somewhere.** Each agent has a cursor with a name tag and a fading trail that glides to whatever it last touched and shows its stated intent for a few seconds. Entities whose resolved values changed pulse once in the author's colour. Nothing animates otherwise: an idle window draws no frames.
3. **Intervention happens on the object.** A proposal is drawn where it would land, faintly, with accept and reject next to it. Alt-click on anything shows its definition, its computed values and what uses it. Every revision is a dot at the bottom edge; two clicks on a dot restore it.

Natural language stays in the agent's own terminal. The window has no chat panel.

## Honest limits

The inspector, history ribbon, proposal controls and cursors are drawn by the viewer, not built from world entities, so an agent cannot restyle them through the world. What an agent can rebuild through the world is everything else: the home layout, navigation, every control and every space. No usability study has been run; the "you" tag, keyboard reachability and screen-reader access are untested or absent.
