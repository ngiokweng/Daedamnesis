# Local-first single-user MVP

The first Daedamnesis implementation is a single-user local workspace with import and export. It focuses on the knowledge loop: admission, retrieval, Feedback, revision, and retirement. It does not include multiplayer synchronization, permission management, or conflict merging. This keeps the initial storage and consistency model small while leaving an explicit interchange boundary for future collaboration features.

The default workspace is shared across a user's analysis projects because Experiences are intended to transfer between analyses. Callers may explicitly select a separate workspace when isolation is needed, and responses identify the selected workspace so an agent can tell where it is reading or writing.

The GUI selects its workspace independently within each browser window and does not update the CLI's saved default. Browsing another knowledge collection must not redirect an unrelated agent's subsequent operations.

## Considered Options

- Start as a shared service: deferred because collaboration concerns would obscure the core knowledge loop before its semantics are proven.
- Store only unindexed Markdown: rejected because the primary goal is bounded-cost retrieval as the collection grows.

