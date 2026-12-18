# Computational Medium

To build or change anything in the world, use the engine through `./medium` in this folder. A person is watching the same world live. Do not write scripts or files to generate content; express it as objects in the world.

0. `./medium presence YOUR-NAME origin "what you are about to do"` — first, so the person sees you have started.
1. `./medium discover` — revision, vocabulary, spaces, capabilities.
2. `./medium guide` — patterns and rules. Read it once before building.
3. `./medium look SPACE` for an outline; `./medium look SPACE ID... --resolved` for exact fields and computed values.
4. `./medium apply` with a JSON batch on standard input: `{"base": REVISION, "author": "your-name", "ops": [...]}`.
5. Verify with `look` before reporting.
6. If another agent is working here too: `./medium board`, claim your part with `./medium tell YOUR-NAME claim SPACE/GROUP`, and post what you need as `./medium tell YOUR-NAME need SPACE/ID 'SHAPE'`. See "Working with other agents" in the guide.

The person sees the world in a window opened with `./launch`. `./medium see SPACE` writes a picture you can open to check how your work looks. Announce what you are doing with `./medium presence YOUR-NAME SPACE "short intent"`.

If the `medium` MCP server is connected, its tools are the same verbs; use whichever is available. Changes to the engine's source code are a different job from working in the world: do not edit `crates/` to fulfil a request about the world.
