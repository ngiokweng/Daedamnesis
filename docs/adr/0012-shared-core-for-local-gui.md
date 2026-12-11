# Shared application core for the local GUI and CLI

The local GUI uses a React and TypeScript frontend served by a Rust HTTP host, with compiled frontend assets distributed with Daedamnesis and opened by `ddm gui`. The HTTP host and existing CLI call the same Rust workspace application core, keeping knowledge operations consistent while allowing agents to use `ddm` independently of whether the GUI is running. This adds a browser interface without making a running GUI service the owner of the local knowledge workspace.

## Considered Options

- Have the GUI execute CLI subprocesses for knowledge operations: rejected because the shared core already supplies the operation boundary, while subprocess management adds a second invocation layer for every interactive request.
- Require agents to call the GUI server: rejected because ordinary CLI use should remain available when the GUI is closed.
