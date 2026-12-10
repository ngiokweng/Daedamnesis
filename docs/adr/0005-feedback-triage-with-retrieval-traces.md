# Feedback triage with retrieval traces

Feedback classification is a contextual diagnosis, not an automatic mutation rule. Daedamnesis records the submitter's initial category together with a **Retrieval Trace** containing the query, candidates, Applicability matches, ranking factors, and retrieval-rule or index version. **Feedback Triage** may confirm or reclassify the report, or leave it unresolved when the evidence is insufficient. The system must not infer a retrieval failure merely because removing the current Experience causes another candidate to rank higher; that counterfactual is expected and does not identify the cause.

Human review preserves the applying agent's original report and records its interpretation and reasons separately, even when the reviewer disagrees with the reported outcome. Reviewing evidence must not silently replace what the agent originally declared.

Retrieval omissions and inappropriate candidates may still be diagnosed through standalone Feedback without claiming an application or increasing usage totals. Feedback about a failed application is associated with its Agent Report.

## Consequences

- Retrieval and maintenance decisions remain auditable against the exact context that produced a result.
- Synthetic cases must cover missing expected results, an incorrectly returned result, an Applicability boundary failure, a content error, and insufficient evidence.
- Negative Feedback remains a maintenance event and never directly rewrites an Experience, Applicability, ranking rule, or Bundle.
