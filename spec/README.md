# Conformance specification

Language-neutral cases that any kernel implementation must pass. They were extracted from the Python prototype's tests (`legacy/python/evaluate.py`, `legacy/python/tests/transactions.py`) and extended with the rejection behaviour found by reading the kernel.

    python3 spec/run_python.py

Every case starts from `fixtures/prototype-world.json` (a frozen copy of the prototype's starter world) in a temporary database. Nothing touches `.medium/world.sqlite`.

## Case format

A file is a JSON array of cases: `{"name": ..., "steps": [...]}`. Steps run in order.

| Step | Meaning |
|---|---|
| `{"apply": [ops], "fails": bool, "base": n}` | Commit a batch at the current revision (or `base`). When `fails` is true the batch must be rejected and the world must be byte-for-byte unchanged. `why` is documentation. |
| `{"apply_raw": "json text"}` | Parse and commit a request given as text (`$BASE` is replaced by the current revision). Must be rejected. Used for inputs strict JSON cannot carry, such as `NaN`. |
| `{"expect": {"space","id","field"}, "equals": v}` | The resolved field equals `v` (numbers compared to 1e-9 relative). `"differs_from": "$name"` compares against a captured value. |
| `{"capture": "name", "space","id","field"}` | Remember a resolved value as `$name`. |
| `{"mark": "name"}` | Remember the current revision as `$name`, usable inside later ops. |
| `{"expect_ids": "space", "has": [], "lacks": []}` | Entity ids present or absent in a space. |
| `{"expect_spaces": {"has": [], "lacks": []}}` | Spaces present or absent. |
| `{"expect_library": {"name": version}}` | Registered capability versions. |
| `{"expect_box": {"space","id"}, "equals": [x, y, w, h]}` | Where an entity ends up after layout, in space coordinates, with text sizes estimated (0.54 × size per character in sans, 0.6 in mono, lines 1.25 × size) so the result does not depend on installed fonts. |
| `{"export": "space", "contains": "text"}` | The SVG projection contains the text. |
| `"v2_only": true` (on a case) | Vocabulary or behaviour that only the Rust kernel has. The Python runner skips the case. |
| `"legacy_only": true` | Behaviour the next kernel deliberately changes (the 32-revision history window, and refusing a commit because an expression faults at run time; see ADR 0002). Other implementations skip the step. |

A string `"$name"` is substituted only when `name` was captured or marked, so literal text such as `"$ 30000"` is safe.

## Known prototype behaviour not encoded here

- `if` evaluates both branches. The next kernel makes it lazy, so no case depends on the eager behaviour.
- Error messages are free text. Cases assert only that a batch is rejected; structured error codes arrive with the Rust kernel and the cases will then gain a `code` field.
