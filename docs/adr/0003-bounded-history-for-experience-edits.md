# Bounded history for Experience edits

The current content of an **Experience** may be updated in place, while meaningful changes record a concise **Revision Record** and retain a limited stable snapshot. Daedamnesis does not create an immutable permanent version for every textual edit. This keeps iterative knowledge maintenance from accumulating slop while preserving enough causality to interpret Feedback, investigate regressions, recover a bad revision, and understand Bundle-version context.

Agent Reports identify the content revision on which an application was based, allowing historical totals to be distinguished from evidence about the current content. Retaining this identity does not require keeping every past revision's full text.

Application statistics start a new group for meaningful changes to the method, Applicability, or pinned Bundle versions. Title, tag, formatting, and typo corrections retain the existing group, while each report still identifies the actual content applied and historical totals remain available. This prevents cosmetic maintenance from discarding relevant application evidence.

The maintenance caller explicitly declares whether changes to the body or free-text conditions are textual corrections or meaningful revisions; string differences alone cannot reliably determine that distinction. Structured Applicability facet changes and pinned Bundle-version changes are always meaningful. Report-linked evidence is retained independently of this bounded editing history, as described in [Application evidence outlives bounded edit history](0011-retained-application-evidence.md).

## Considered Options

- Immutable version for every edit: rejected because routine wording changes would create a large, low-value history.
- No history: rejected because later Feedback and regressions could not be tied to the content or Bundle used at the time.
