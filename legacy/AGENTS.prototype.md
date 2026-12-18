# Computational Medium

For requests to construct or change a world, interact with the running world through the local CLI. Human and agent clients open the same SQLite file. A viewer can be started with ./launch. Work from this directory.

1. Run ./medium discover for the protocol version, current revision, operations, example and registered capabilities.
2. Run ./medium list SPACE --prefix PREFIX to find existing objects. Inspect a specific definition and evaluated values with ./medium inspect SPACE ID.
3. Submit JSON to ./medium apply on standard input. Use a descriptive author ID, the observed integer base revision and an ordered ops array. On conflict, inspect current state and reconsider the edit. A failed batch changes nothing.
4. Verify the computation with inspect. Use ./medium export SPACE for the vector projection. Agent-authored spaces appear in the Spaces menu. For a contextual entrance create a text entity with action ["go","your-space"].
5. Register a useful space with a name and description. Instantiate it independently with use. Compare a fresh instance with the original. Use history and restore for checkpoints.

Coordinates are continuous world units in a default 900 × 540 frame. Text starts at its top left. A line begins at (x,y) with delta (w,h). A rect or ellipse uses its bounding box. Later entities draw on top. Colors are six-digit hex. Available shapes, fields and operators come from discover. State entities are invisible. Use label for semantics. Section titles, relationships, navigation and controls can all be ordinary entities.

A field can contain a literal or prefix expression. ["@","id","value"] reads a field in the same space. ["*",2,["@","count","value"]] is a reactive binding. Expressions are pure. Both branches of if are evaluated. A clickable entity can use ["set","count",["+",["@","count","value"],1]]. Activation stores the resolved value. Use ["go","space"] for navigation. Register snapshots an entire valid space. References between entities remain local in a new instance.

Transactions are limited to 512 operations. World size is bounded. The last 32 revisions are retained. Restore is a new transaction and affects the whole world. External capabilities are absent. Changes to source code, dependencies or kernel permissions are outside the world protocol. A CLI-capable agent is still subject to its own host permissions.
