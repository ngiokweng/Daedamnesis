# Feedback triage with retrieval traces

Feedback classification is a contextual diagnosis, not an automatic mutation rule. Daedamnesis records the submitter's initial category together with a **Retrieval Trace** containing the query, candidates, Applicability matches, ranking factors, and retrieval-rule or index version. **Feedback Triage** may confirm or reclassify the report, or leave it unresolved when the evidence is insufficient. The system must not infer a retrieval failure merely because removing the current Experience causes another candidate to rank higher; that counterfactual is expected and does not identify the cause.

## Consequences

- Retrieval and maintenance decisions remain auditable against the exact context that produced a result.
- Synthetic cases must cover missing expected results, an incorrectly returned result, an Applicability boundary failure, a content error, and insufficient evidence.
- Negative Feedback remains a maintenance event and never directly rewrites an Experience, Applicability, ranking rule, or Bundle.
