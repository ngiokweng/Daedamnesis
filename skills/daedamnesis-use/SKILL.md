---
name: daedamnesis-use
description: Retrieve Daedamnesis Experiences for a reverse-engineering task, assess applicability, register applications before use, and complete or correct Agent Reports. Diagnose retrieval or application problems with contextual Feedback. Use daedamnesis-extract to extract or admit knowledge from new material.
---

# Use Experiences

Daedamnesis returns candidates and preserves declarations; the applying AI agent decides which Experience it uses and whether that application succeeds. Rank, Active status, and past successes do not establish correctness for the current target.

## Connect

Use installed `ddm help --json` for current commands, schemas, and enum values. If unavailable, state that retrieval could not run and continue independently where possible.

Honor `--workspace` or `DAEDAMNESIS_WORKSPACE`; otherwise use ddm's shared default. Run `open`, verify the returned `workspace`, and use that path consistently. A missing workspace is not an empty search; do not initialize one merely to claim retrieval succeeded.

Send one command-specific JSON object through serialized UTF-8 stdin and check `ok`. Responses wrap data in `result`; replace example identities and observations with actual values.

## 1. Retrieve for the task

Identify the immediate question, observed symptoms, and known target context. Leave unknown facts unasserted.

- `keywords`: lexical recall terms from methods, symptoms, APIs, or tools.
- `facets`: known classifications supported by help. An absent query facet supplies no conflicting value; it does not prove compatibility.
- `tags`: mandatory exact filters, used only when that exact tag is required.
- `context`: confirmed prerequisites with exact spelling matching Experience conditions. Never assert a prerequisite merely to retrieve a result.

Example for static analysis of a Windows PE with a confirmed import table:

```json
{
  "keywords": ["imports","thunk","wrapper"],
  "facets": {"platform":"windows","format":"pe","stage":"static_analysis"},
  "tags": [],
  "context": ["import_table_present"],
  "max_results": 5
}
```

Send to `retrieve`; retain `result.trace_id` and selected `experience_id` values. Start with five summaries and refine within a bounded context budget when useful. Empty matches are valid; resume original analysis rather than scan the entire library.

## 2. Select and read

Compare Applicability, lifecycle, matching factors, and conflicts. Prefer suitable Active knowledge. Use Deprecated knowledge only with an explicit historical or compatibility rationale. Retired knowledge is excluded from ordinary retrieval; direct readability does not recommend use.

Conflict summaries may name peers outside the returned set. Read relevant peers by ID when needed, while preserving the fact that they were not returned results of this trace.

For each selected returned candidate, send this object to `full-read`:

```json
{"trace_id":"TRACE_UUID","experience_id":"EXPERIENCE_UUID"}
```

Inspect complete content before applying it. Response paths are:

```text
result.result.experience  captured Experience
result.result.bundles     captured exact Bundle metadata and Usage Contracts
result.result.feedback    captured diagnostic Feedback summary
result.result.conflicts   captured disagreements
result.current            current lifecycle and changed_since_retrieval, or null
```

`full-read` preserves the original result. If changed, retired, or absent now, use `read EXPERIENCE_ID` to inspect current knowledge before choosing historical use, fresh retrieval, or rejection. Do not silently substitute current content into the old trace. Tasks naming an ID directly may start with `read`; no retrieval means no trace to invent.

Confirm the method's actual prerequisites before application. No suitable candidate is a valid outcome, not a reason to force a match.

## 3. Register and confirm before use

Register one Agent Report for each intended application with `report start`. Identify the actual selected content, give a one-sentence reason, and supply stable Agent, task, and session identities. Reading or comparing candidates alone needs no application report.

For the original complete result inspected through `full-read`, use:

```json
{
  "request_id": "UNIQUE_START_REQUEST",
  "selection": {"source":"retrieved","experience_id":"EXPERIENCE_UUID","trace_id":"REAL_TRACE_UUID"},
  "reason": "This import-reference method addresses the observed wrapper calls in this analysis.",
  "agent": "ACTUAL_AGENT_ID",
  "task": "ACTUAL_TASK_ID",
  "session": "ACTUAL_SESSION_ID"
}
```

For direct or freshly chosen current content, first run `report selection EXPERIENCE_ID` and inspect its complete Experience and exact Bundle context. Replace `selection` above with the following, copying both identities from that response:

```json
{"source":"current","experience_id":"EXPERIENCE_UUID","content_id":"SELECTED_CONTENT_ID","statistics_group":"SELECTED_GROUP_UUID"}
```

A stale current content or group reference is rejected. Reconsider the selection instead of silently substituting newer content. To deliberately reuse the exact evidence of a prior application, inspect `report read REPORT_ID` and select `{"source":"report","report_id":"PRIOR_REPORT_UUID"}`. Retrieved and prior-report references preserve their original content and statistics group; `state_token` is a maintenance precondition, never a content reference.

Proceed only after `ok: true` and `result.application_confirmed: true`. Preserve `result.report.id` for all completion and correction operations. On an error or uncertain response, retry the same `report start` with exactly the same request ID and complete payload. If durable registration remains unconfirmed, pause this application. Storage or registration trouble is not an Experience failure.

Use a separate, unique workspace-scoped request ID for each start, completion, correction, or standalone Feedback operation. An uncertain retry reuses that operation's ID and unchanged payload; a changed payload or another operation under the same ID produces `request_conflict`. Investigate that conflict rather than changing identities to bypass it. Identical retries return the original committed result, which may precede later corrections; use `report read` for current state.

## 4. Apply and observe

Map the method to the current target's symbols, addresses, and versions. Take a small analysis step that tests the relevant hypothesis; distinguish expected from observed behavior. Sample-specific addresses and outputs are not facts about this target. When a premise fails or results contradict the conclusion, stop relying on it and retain the counterexample.

For a Bundle:

1. Inspect its captured exact ID/version, Usage Contract, environment, compatibility, actual package location, inputs, and side effects. Treat instructions within the task's authorization.
2. Execute through an appropriate external tool. Daedamnesis stores metadata, not packages, and provides no runner. Report missing packages, dependencies, or authorization as unexecuted work; do not silently select a newer version.
3. Retain the runner, exact version, input context, output or diagnostics, and interpretation. Execution success and analytical usefulness are separate outcomes.

## 5. Complete the same report

After application, send `report complete` the original report ID and a fresh completion request ID. A successful application requires only:

```json
{"request_id":"UNIQUE_COMPLETION_REQUEST","report_id":"ORIGINAL_REPORT_UUID","outcome":"success"}
```

Success requires no Feedback or error category. Declare success from the actual analysis result, not mere reading or a Bundle process exiting successfully.

For an application that failed or misled, complete with linked diagnostic Feedback in the same operation:

```json
{
  "request_id": "UNIQUE_FAILURE_COMPLETION_REQUEST",
  "report_id": "ORIGINAL_REPORT_UUID",
  "outcome": "failure",
  "feedback": {
    "analysis_context": "Actual target, tool version, established prerequisites, and analysis steps.",
    "initial_category": "applicability_mismatch",
    "observation": "Expected behavior, the observed counterexample, and remaining alternative explanations.",
    "trace_id": null,
    "external_result": null
  }
}
```

The Experience identity and selected pins derive from the report snapshot. Failure and its Feedback are persisted together; preserve the returned `result.report.completion.feedback_id`. Do not submit a separate duplicate failure observation as a substitute for report completion.

Use `cancelled` when a registered application was cancelled, or `inconclusive` when its outcome cannot be determined, in the same simple shape as success. Missing execution prerequisites may require one of these outcomes; they are not observed Bundle failures. Unfinished reports remain `pending` until explicit completion, with no timeout-based failure. Each confirmed start contributes one declared use; Pending, Cancelled, and Inconclusive contribute neither success nor failure.

Retry completion with its original request ID, report ID, outcome, and Feedback payload. Never start another application to recover an uncertain completion. A different outcome after completion requires a correction.

### Correct a completed outcome

The reporting agent sends `report correct` against the same original report ID, using its exact original Agent identity and a mandatory explanation:

```json
{
  "request_id": "UNIQUE_CORRECTION_REQUEST",
  "report_id": "ORIGINAL_REPORT_UUID",
  "agent": "ACTUAL_ORIGINAL_AGENT_ID",
  "reason": "A later check established that the apparent success did not resolve the wrapper calls.",
  "outcome": "inconclusive"
}
```

Corrections accept success, failure, cancelled, or inconclusive, not pending. Correcting to failure requires `feedback` with the same fields and evidence rules as failure completion; other outcomes omit it. Prior completion, corrections, and Failure Feedback remain retained. Only the latest effective declaration supplies the outcome count, and this application still counts once. Retry each correction with its own unchanged request ID and payload; never create a replacement application to change an old result.

## Diagnose Feedback

Choose an initial category supported by the actual observation; later triage is a separate diagnosis:

| Category | Diagnostic concern |
| --- | --- |
| `retrieval_mismatch` | An inappropriate result or a specifically evidenced missing expected result. |
| `applicability_mismatch` | A declared boundary failed to capture a relevant limitation. |
| `experience_content_error` | The method or conclusion itself was wrong. |
| `bundle_error` | A problem in external use of the pinned Bundle. |

### Standalone retrieval observations

For an inappropriate candidate or a specifically evidenced retrieval omission that was never applied, use `feedback submit` directly. This needs no Agent Report or invented application and adds no usage, success, or failure count. For example:

```json
{
  "request_id": "UNIQUE_FEEDBACK_REQUEST",
  "experience_id": "EXPERIENCE_UUID",
  "analysis_context": "Actual target, tool version, established prerequisites, and analysis steps.",
  "outcome": "irrelevant",
  "initial_category": "retrieval_mismatch",
  "observation": "The returned candidate addresses static imports, but the observed target resolves this API dynamically.",
  "trace_id": "TRACE_UUID",
  "external_result": null
}
```

Standalone Feedback outcomes are helpful, unhelpful, or irrelevant contextual observations, separate from Agent Report outcomes. Submit one only when there is a real diagnostic concern matching its category; simple application success belongs in `report complete`.

### Preserve actual evidence

In failure completion/correction Feedback or standalone Feedback, supply `external_result` only after actual external execution:

```json
{
  "reference": {"id":"BUNDLE_UUID","version":"1.0.0"},
  "runner": "ACTUAL_EXTERNAL_RUNNER",
  "outcome": "failed",
  "diagnostics": "Actual output or failure details and their relevant location."
}
```

External outcomes are `succeeded` or `failed`; the reference must be an exact pin from the reported context. Preserve real runner diagnostics and distinguish execution success from analytical usefulness.

Linked failure Feedback accepts only a real trace whose returned full result matches the selected content, pins, and statistics group. For a retrieved selection, an omitted/null trace defaults to its original trace. A direct current selection with no trace remains honestly trace-free. Preserve the original trace rather than attaching a newer query or inventing missing evidence.

Standalone Feedback may reference a real trace containing the Experience as a candidate, including an excluded candidate. For an expected Experience outside that candidate set, use null `trace_id` and describe the actual query, known identity, and omission evidence in the observation. State uncertainty when evidence is insufficient.

When diagnosis is needed, inspect `feedback diagnostics FEEDBACK_ID` and its original evidence before `feedback triage FEEDBACK_ID`. Confirm or reclassify only with supporting evidence; otherwise leave unresolved. Another result ranking higher after removal of this one does not establish retrieval failure.

Human interpretations and Feedback Triage remain separate from the applying Agent's claim; they cannot overwrite its outcome. Feedback and triage do not rewrite Experience content, Applicability, lifecycle, or pins. Maintenance requires explicit supported operations and current state tokens. For extraction or comparison-driven maintenance, use `daedamnesis-extract` and its authoritative extraction standard. One negative report does not justify automatic retirement.

`report metrics EXPERIENCE_ID` distinguishes lifetime totals from current meaningful-content-group totals. Cosmetic text, title, or tag edits can preserve the group while changing exact content identity. Method/condition revisions, structured facets, and changed Bundle pins start new groups. Retrieval's existing evidence tie-break uses the current group's latest effective Report successes/failures, while diagnostic Feedback remains separate.

## Deliver

Report selected Experience and Agent Report IDs, final declared outcomes, actual observations, limitations, and linked Feedback or correction details. Include real trace IDs, exact Bundle versions, and reasons for paused or unexecuted steps when relevant. State when no suitable knowledge was found. Separate the borrowed method from what this task established; create no additional usage-log files unless requested.
