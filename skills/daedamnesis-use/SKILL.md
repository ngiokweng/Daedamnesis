---
name: daedamnesis-use
description: Retrieve Daedamnesis Experiences for a reverse-engineering task, assess applicability, apply methods or exact-version Bundles, and record contextual Feedback. Use when seeking existing analysis knowledge or investigating its usefulness. Use daedamnesis-extract to extract or admit knowledge from new material.
---

# Use Experiences

Daedamnesis returns candidates and retrieval evidence; the calling agent decides what applies. Rank, Active status, and past helpful uses do not establish correctness for the current target.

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
result.result.feedback    captured usage summary
result.result.conflicts   captured disagreements
result.current            current lifecycle and changed_since_retrieval, or null
```

`full-read` preserves the original result. If changed, retired, or absent now, use `read EXPERIENCE_ID` to inspect current knowledge before choosing historical use, fresh retrieval, or rejection. Do not silently substitute current content into the old trace. Tasks naming an ID directly may start with `read`; no retrieval means no trace to invent.

Confirm the method's actual prerequisites before application. No suitable candidate is a valid outcome, not a reason to force a match.

## 3. Apply and observe

Map the method to the current target's symbols, addresses, and versions. Take a small analysis step that tests the relevant hypothesis; distinguish expected from observed behavior. Sample-specific addresses and outputs are not facts about this target. When a premise fails or results contradict the conclusion, stop relying on it and retain the counterexample.

For a Bundle:

1. Inspect its captured exact ID/version, Usage Contract, environment, compatibility, actual package location, inputs, and side effects. Treat instructions within the task's authorization.
2. Execute through an appropriate external tool. Daedamnesis stores metadata, not packages, and provides no runner. Report missing packages, dependencies, or authorization as unexecuted work; do not silently select a newer version.
3. Retain the runner, exact version, input context, output or diagnostics, and interpretation. Execution success and analytical usefulness are separate outcomes.

## 4. Record contextual Feedback

After actual application or a concrete mismatch observation, use `feedback submit` with a fresh `request_id`, the Experience ID, analysis context, outcome, observation, and the original trace when applicable. Mere reading is not a successful application, and a missing execution environment is not an observed Bundle failure.

Partial applicability or reference value can be `helpful`; identify the useful part and its boundary. `unhelpful` means an application failed or misled; `irrelevant` means it did not apply. Counts alone cannot establish that knowledge is wrong.

The required `initial_category` is separate from outcome:

| Category | Diagnostic concern |
| --- | --- |
| `retrieval_mismatch` | An inappropriate result or a specifically evidenced missing expected result. |
| `applicability_mismatch` | A declared boundary failed to capture a relevant limitation. |
| `experience_content_error` | The method or conclusion itself was wrong. |
| `bundle_error` | A problem in external use of the pinned Bundle. |

The current CLI also requires a category for helpful reports and has no neutral category. For a helpful retrieval without a diagnosed fault, follow its help example's `retrieval_mismatch` value and explicitly record that retrieval matched and no fault was observed. This schema workaround is not a confirmed mismatch; do not triage it as a fault without evidence.

Illustrative negative Feedback input:

```json
{
  "request_id": "UNIQUE_FEEDBACK_REQUEST",
  "experience_id": "EXPERIENCE_UUID",
  "analysis_context": "Actual target, tool version, established prerequisites, and analysis steps.",
  "outcome": "unhelpful",
  "initial_category": "applicability_mismatch",
  "observation": "Expected behavior, the observed counterexample, and remaining alternative explanations.",
  "trace_id": "TRACE_UUID",
  "external_result": null
}
```

Only after actual external execution, replace `external_result` with the observed result:

```json
{
  "reference": {"id":"BUNDLE_UUID","version":"1.0.0"},
  "runner": "ACTUAL_EXTERNAL_RUNNER",
  "outcome": "failed",
  "diagnostics": "Actual output or failure details and their relevant location."
}
```

External outcomes are `succeeded` or `failed`; the reference must be an exact pin from the reported context. A supplied trace must contain the Experience as a candidate, including excluded candidates. For a missing expected Experience outside that candidate set, use null `trace_id` and describe the query and evidence in the observation.

If applying content or pins newer than the captured trace, retrieve afresh or use null and identify the actual context; an old trace must not misrepresent what was used.

When diagnosis is needed, inspect `feedback diagnostics FEEDBACK_ID` and its original evidence before `feedback triage FEEDBACK_ID`. Confirm or reclassify only with supporting evidence; otherwise leave unresolved. Another result ranking higher after removal of this one does not establish retrieval failure.

Feedback and triage do not rewrite Experience content, Applicability, lifecycle, or pins. Maintenance requires explicit supported operations and current state tokens. For extraction or comparison-driven maintenance, use `daedamnesis-extract` and its authoritative extraction standard. One negative report does not justify automatic retirement.

Use distinct workspace-scoped request IDs for distinct mutations. Retry uncertain writes with the same operation, complete payload, and ID; report unresolved uncertainty rather than duplicate a report. Investigate `request_conflict` instead of changing input under the same ID.

## Deliver

Report selected Experience IDs, selection rationale, actual observations, limitations, and returned Feedback IDs. Include trace IDs, exact Bundle versions, and reasons for unexecuted steps when relevant. State when no suitable knowledge was found. Separate the borrowed method from what this task established; create no additional usage-log files unless requested.
