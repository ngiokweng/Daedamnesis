# Independent Bundles with external execution

**Bundles** are independently maintained and versioned assets that multiple **Experiences** may reference. Daedamnesis records each Bundle's usage contract, environment dependencies, compatibility, and version; it does not execute Bundle contents. An external tool owns execution so the system can support diverse Bundle types without embedding language- or runtime-specific adapters in the knowledge core.

## Consequences

- Experience retrieval and Bundle execution remain separate responsibilities.
- A referenced Bundle version cannot be silently removed or changed underneath an Experience.
- Integrations must exchange a stable Bundle identifier, version, usage contract, and execution result or **Feedback**.
