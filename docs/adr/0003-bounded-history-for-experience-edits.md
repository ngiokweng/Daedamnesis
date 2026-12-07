# Bounded history for Experience edits

The current content of an **Experience** may be updated in place, while meaningful changes record a concise **Revision Record** and retain a limited stable snapshot. Daedamnesis does not create an immutable permanent version for every textual edit. This keeps iterative knowledge maintenance from accumulating slop while preserving enough causality to interpret Feedback, investigate regressions, recover a bad revision, and understand Bundle-version context.

## Considered Options

- Immutable version for every edit: rejected because routine wording changes would create a large, low-value history.
- No history: rejected because later Feedback and regressions could not be tied to the content or Bundle used at the time.
