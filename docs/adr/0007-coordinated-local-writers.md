# Coordinated writers in a single-user workspace

A single-user workspace may be used concurrently by several local AI agents, so workspace ownership does not imply a single writing process. Mutations must coordinate writes and reject updates based on superseded Experience content rather than silently overwrite another agent's changes. This keeps the local-first deployment model while requiring a stale caller to reread the Experience and reconsider its proposed change; it does not introduce multiplayer synchronization or automatic conflict merging.
