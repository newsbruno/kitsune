# Representations and what each preserves

| Representation | How | Preserves | Loses |
|---|---|---|---|
| World JSON | `./medium world` | Everything in the world: entities, expressions, behaviours, structure, library | History, presence, proposals, policy (they live beside the world in the SQLite file) |
| SQLite file | copy `.medium/world.db` | All of the above plus full history and pending proposals | Nothing |
| SVG | `./medium export SPACE` | Geometry, colours, text and resolved values of one space at one revision; entity ids as element ids | Expressions, behaviours, group placement and scale, links, portals, exact font metrics. The exporter is the oldest projection and has not been updated for groups: grouped entities appear at their local coordinates |
| PNG | `./medium see SPACE` | Exactly what the viewer draws for a space or a box within it, including groups, links and portals two levels deep | Everything but pixels |

The world JSON is renderer-independent: `crates/kernel` evaluates it without any graphics code, and `crates/render` turns the result into a flat list of fills, strokes and clips that two different rasterisers (GPU in the viewer, CPU for `see`) consume unchanged.

Not built: WebAssembly packaging (the kernel has no I/O and one dependency, so it should compile, but this was not tried), document export, capability packages as separate files.
