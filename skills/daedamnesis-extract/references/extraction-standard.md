# Experience and Bundle extraction standard

This is the authoritative authoring and operating standard for agents extracting reusable reverse-engineering knowledge into Daedamnesis. It defines draft format, admission preparation, and comparison with existing knowledge. The installed `ddm help --json` defines the executable CLI contract; this document does not add CLI fields or commands.

## Knowledge boundary

Extract an independently reusable conclusion or method with a clear problem and applicability. Separate knowledge that can usefully be retrieved on its own; do not copy an analysis transcript or create a Bundle for every Experience.

The originating analysis must actually be reviewed by a human or an explicitly trusted, named automated pipeline before a new Experience is admitted. Review is a declaration of work already performed, not a placeholder used to satisfy validation. An extraction agent may also perform review only when authorized as trusted automation and after actually performing it.

An Experience does not require an Evidence section, source locators, hashes, logs, or a Verification attachment. Review assesses whether the extracted knowledge represents the analysis appropriately; it does not certify universal validity. Later contextual Feedback drives improvement to content, Applicability, retrieval, Bundles, and lifecycle.

## Draft format

Produce one JSON object per proposed Experience:

```json
{
  "experience": {
    "title": "Trace statically imported PE APIs through wrappers",
    "content": "## Problem or observation\nLocate uses of a statically imported API in a PE binary.\n\n## Conclusion or method\nFind the API's import entry, follow its code references, and inspect any intervening wrappers before interpreting the calling code.\n\n## Limitations\nDynamically resolved APIs and obfuscated dispatch require additional analysis.",
    "applicability": {
      "facets": {
        "domain": "executable",
        "platform": "windows",
        "format": "pe",
        "toolchain": "disassembler",
        "stage": "static_analysis"
      },
      "conditions": []
    },
    "tags": ["import-tracing"]
  },
  "bundles": [],
  "bundle_references": []
}
```

The outer object is an extraction interchange format, not input to `ddm admit`. Its three fields are required:

- `experience`: exactly `title`, `content`, `applicability`, and `tags`, as illustrated above. It has no assigned Experience identity or review declaration.
- `bundles`: zero or more new Bundle metadata drafts using the shape below. They are associated with this proposed Experience and do not contain assigned Bundle identities.
- `bundle_references`: zero or more existing exact `{"id": "Bundle UUID", "version": "published version"}` references, read from the library rather than invented.

Keep review information and command inputs separate from this draft. Empty Bundle arrays are valid. Do not add source-evidence fields, similarity scores, search reports, lifecycle state, or storage-generated history to the draft.

### Experience content and applicability

Every draft and admission requires a nonblank, recognizable `title` identifying the method or conclusion. The title is an independent field, not a replacement for the complete content.

Use these Markdown headings inside the nonblank `content` string:

1. `## Problem or observation`: the reusable situation or question.
2. `## Conclusion or method`: the conclusion, or sufficient steps and interpretation to apply the method.
3. `## Limitations`: known limits, failure conditions, and uncertainty that affect use.

If a section has nothing established to report, state that briefly rather than inventing facts. Do not imply that absence of known limitations establishes universal validity. Keep the formal applicability classification in `applicability`; use the prose to explain its meaning when necessary.

`applicability` requires both `facets` and `conditions`. Facets may contain only the following keys and serialized values:

| Key | Values |
| --- | --- |
| `domain` | `executable`, `firmware`, `protocol` |
| `platform` | `android`, `linux`, `mac_os`, `windows`, `bare_metal` |
| `format` | `apk`, `elf`, `mach_o`, `pe`, `raw` |
| `toolchain` | `disassembler`, `decompiler`, `debugger` |
| `stage` | `triage`, `static_analysis`, `dynamic_analysis` |

Use supported classifications based on the analysis. An omitted or null Experience facet imposes no restriction for that dimension; it does not encode unknown applicability. Leave a draft pending when an important applicability boundary remains unknown. If a restriction cannot be expressed by a facet, use a condition and explain it in the content.

`conditions` contains short, stable application prerequisites with fixed spelling, such as `native_library_present`. Reuse an existing condition's exact spelling when the same prerequisite is intended. Conditions are required premises for using the Experience, not a list of optional observations. The current retriever requires every condition to occur as an exactly equal string in the query's `context`; it does not interpret paraphrases or infer prerequisites. Only put confirmed premises in query context.

An absent query facet likewise supplies no conflicting value; it does not prove that an Experience applies. The calling agent still evaluates applicability before use.

`tags` is an array of a few stable retrieval terms, including an empty array when appropriate. Each tag must begin and end with an alphanumeric character and contain only alphanumeric characters, hyphens, or underscores. Avoid redundant facet labels and unstable target-specific names when they add no retrieval value.

### Bundle metadata

Each entry in `bundles` uses this shape:

```json
{
  "name": "PE import inspection",
  "version": "1.0.0",
  "usage_contract": {
    "instructions": "Locate the externally maintained pe-import-inspection/1.0.0 package. Run python inspect_imports.py INPUT_PE. Read the JSON array on stdout as import names and referencing call sites; a nonzero exit means analysis failed."
  },
  "environment": [
    {"name": "Python", "requirement": ">=3.12"}
  ],
  "compatibility": {"platform": "windows", "format": "pe"}
}
```

This example describes a hypothetical external package; adapt metadata to a real reusable tool from the analysis. Do not assert that an uncreated package exists. No Bundle is needed when extraction yields knowledge without a reusable tool.

All five fields are required. `name` and `usage_contract.instructions` must be nonblank. The version is an exact, case-sensitive identifier of 1–128 ASCII bytes, with alphanumeric endpoints and only letters, digits, `.`, `-`, `_`, or `+` inside. Each environment entry requires a nonblank `name` and `requirement`; an empty environment array is allowed when no dependency is required. `compatibility` uses the same facet keys and values as Experience applicability.

The Usage Contract explains how an external tool locates the package, invokes it, supplies inputs, and interprets outputs and failures. Record actual environment requirements and compatibility. Daedamnesis publishes metadata; package storage, file layout, runtime adapters, and execution remain external.

For an existing tool, obtain its stable identity and exact version from library results, then confirm its metadata with `bundle read` before copying `result.bundle.reference` into `bundle_references`. Multiple Experiences can reuse that same reference. Do not invent an identity, substitute `latest`, change the version's case, or silently select a newer version when the requested one is absent.

## Candidate comparison

After drafting and before knowledge mutations, query `ddm retrieve` using discriminating words from the method or conclusion and confirmed applicability context. For example:

```json
{
  "keywords": ["import", "wrapper"],
  "facets": {"format": "pe"},
  "tags": [],
  "context": [],
  "max_results": 5
}
```

Use keywords for recall. Query `tags` are mandatory exact filters, so do not automatically copy all draft tags into the query. The current search is lexical and can miss differently worded knowledge. It excludes Retired Experiences, known facet or pinned Bundle compatibility conflicts, unmet exact conditions, and Experiences missing required query tags. It is not a semantic uniqueness check.

The default shortlist is five and the per-query maximum is 100. Use a positive bound for comparison. Select potentially related summaries, then send this object to `ddm full-read`, replacing both values with identities returned by retrieval:

```json
{
  "trace_id": "TRACE_UUID_FROM_RETRIEVAL",
  "experience_id": "EXPERIENCE_UUID_FROM_RETRIEVAL"
}
```

Examine the captured full content; do not decide from the truncated excerpt alone. `full-read` returns the original captured result and a separate current-change indicator, not a current maintenance token. Use `ddm read EXPERIENCE_UUID` before relying on current content and before maintenance, and take `state_token` from that current read. A bounded refinement of keywords is allowed when needed; exhaustive traversal is not required.

The agent compares underlying conclusions or methods and Applicability, not just wording; the CLI does not classify semantic relationships. The agent chooses the following actions without requiring per-operation human approval, subject to actual review before new admission and the existing maintenance contracts:

| Comparison | Action |
| --- | --- |
| Existing knowledge completely covers the draft; no substantive new information | Reuse the existing Experience. Do not admit a duplicate or make a meaningless revision. |
| The draft adds or corrects knowledge within the existing Experience's applicability | Revise the existing Experience, retaining its identity and a meaningful Revision Record. |
| New knowledge supersedes the old Experience | Admit the reviewed replacement, complete any required Bundle pins, then explicitly mark the old Experience Deprecated or Retired according to its remaining usefulness. Preserve the old record and explain the replacement in the revision reason. |
| Related Experiences differ in useful applicability or independently reusable knowledge | Retain separate Experiences through normal reviewed admission. |
| Conclusions disagree under the same applicability | Retain both and explicitly declare their conflict with a reason. |
| No relevant candidate, or the relationship cannot be determined | Follow normal reviewed admission of a new Experience. |

There is no additional requirement to record an empty search or an indeterminate comparison. The retriever still produces its normal Retrieval Trace. An empty shortlist or indeterminate relationship does not guarantee uniqueness. An indeterminate relationship to another Experience permits admission when the proposed knowledge's own Applicability is known; an important unknown applicability boundary still leaves the draft pending.

## Admission and maintenance requests

Before execution, discover the installed input shapes with `ddm help --json`. Send exactly one command-specific JSON object to each command's stdin. The extraction wrapper, Markdown fences, explanatory prose, and fields for other commands are not part of those objects.

For a new admission, take `title`, `content`, `applicability`, and `tags` directly from the reviewed `experience` draft, then add a fresh `request_id` and the truthful `review` declaration. For example:

```json
{
  "request_id": "extract-import-tracing-admit-001",
  "title": "Trace statically imported PE APIs through wrappers",
  "content": "## Problem or observation\nLocate uses of a statically imported API in a PE binary.\n\n## Conclusion or method\nFind the API's import entry, follow its code references, and inspect any intervening wrappers before interpreting the calling code.\n\n## Limitations\nDynamically resolved APIs and obfuscated dispatch require additional analysis.",
  "applicability": {
    "facets": {"domain": "executable", "platform": "windows", "format": "pe", "toolchain": "disassembler", "stage": "static_analysis"},
    "conditions": []
  },
  "tags": ["import-tracing"],
  "review": "human"
}
```

Use `"human"` only after actual human review. The other admissible declaration is `{"trusted_automation": {"pipeline": "name-of-actually-authorized-reviewer"}}`; do not invent authorization or use an empty name. Unreviewed drafts are not admission requests.

### Bundle publication and association

For knowledge without a reusable tool, keep both draft Bundle arrays empty, admit the reviewed Experience, and finish without publication or pin maintenance. CLI `admit` creates no Bundle pins, including when the extraction draft contains Bundle metadata or references. The GUI/shared-core admission can validate initial pins in the admission itself; preserve the same actual originating-analysis review in either interface.

For a new tool, send only its metadata plus a fresh `request_id` to `bundle create`. For the illustrative package above, the command-specific object is:

```json
{
  "request_id": "extract-import-inspection-create-001",
  "name": "PE import inspection",
  "version": "1.0.0",
  "usage_contract": {
    "instructions": "Locate the externally maintained pe-import-inspection/1.0.0 package. Run python inspect_imports.py INPUT_PE. Read the JSON array on stdout as import names and referencing call sites; a nonzero exit means analysis failed."
  },
  "environment": [{"name": "Python", "requirement": ">=3.12"}],
  "compatibility": {"platform": "windows", "format": "pe"}
}
```

Check `ok`, then retain `result.bundle.reference`, including its assigned `id` and exact `version`. If the response is lost, repeat this same create request unchanged; a new request identifier would create another independent identity. A later Admission or pin failure does not undo successful publication, so continue using the returned reference rather than creating the Bundle again.

To reuse a published version, send its known reference to `bundle read`:

```json
{"id": "EXISTING_BUNDLE_UUID_FROM_LIBRARY", "version": "Case-1"}
```

Inspect `result.bundle` for its Usage Contract, environment, and compatibility, and copy its actual `reference` into the draft. `Case-1` is an illustrative exact version; use the version actually read from the library. An unknown identity or unpublished version fails `not_found`; it does not resolve to another version.

After the reviewed Admission shown above, use its returned `result.experience.id` with `read EXPERIENCE_ID`. Take `result.state_token` from that current read, then call `set-bundle-pins` with the complete intended set of new and existing exact Bundle references. For a draft using both the newly created tool and an existing tool, substitute actual response values into:

```json
{
  "request_id": "extract-import-tracing-pins-001",
  "experience_id": "EXPERIENCE_UUID_FROM_ADMISSION",
  "expected_state": "STATE_TOKEN_FROM_CURRENT_READ",
  "references": [
    {"id": "BUNDLE_UUID_FROM_PUBLICATION", "version": "1.0.0"},
    {"id": "EXISTING_BUNDLE_UUID_FROM_LIBRARY", "version": "Case-1"}
  ],
  "context": {
    "reason": "Associate the applicable external tools with this method.",
    "summary": "Pin the newly published and reused exact Bundle versions.",
    "triggering_feedback": null
  }
}
```

Placeholder values above must be replaced, not submitted literally. Check the pin result, then `read EXPERIENCE_ID` to verify `result.experience.bundle_references`; read each exact reference with `bundle read` to obtain its external Usage Contract. These commands publish and associate metadata; they do not execute the illustrative package.

When adding a tool to an existing Experience, start with its current read's `bundle_references`, retain every other applicable reference, and include the new reference in the complete `references` array. Sending only the new reference replaces the old set. An explicit empty array removes all pins; a changed exact pin set starts a new statistics group. Reordering, repeating, or resubmitting the same pins does not create a Revision Record, change the state token, or reset the group. Unknown versions and stale requests leave the pins unchanged. After `stale_state`, reread and reconsider the entire intended set with a new request identifier.

Publish a new version of the same external package through `bundle publish`, using its existing identity and the complete metadata for that version. For example:

```json
{
  "request_id": "extract-import-inspection-publish-002",
  "id": "BUNDLE_UUID_FROM_PUBLICATION",
  "name": "PE import inspection",
  "version": "2.0.0",
  "usage_contract": {
    "instructions": "Locate the externally maintained pe-import-inspection/2.0.0 package. Run python inspect_imports.py --input INPUT_PE. Read the JSON array on stdout as import names and referencing call sites; a nonzero exit means analysis failed."
  },
  "environment": [{"name": "Python", "requirement": ">=3.12"}],
  "compatibility": {"platform": "windows", "format": "pe"}
}
```

This version is also illustrative: publish only metadata for an actual external package. Read the returned reference. Existing published versions are immutable, and publication leaves all Experience pins unchanged. Experiences sharing `1.0.0` continue to use it until individually updated through `set-bundle-pins`. To upgrade one, read its current state, replace the selected reference with the actual `2.0.0` publication reference, preserve its other applicable pins, and submit a distinct pin request. Read both Experiences to verify that the other still references `1.0.0`.

### Comparison maintenance

Use these existing commands for comparison outcomes:

| Intent | Executable operation |
| --- | --- |
| Reuse | No knowledge mutation; retain the selected Experience identity. |
| Merge or correct content | `update-content`, with current `expected_state`, a fresh `request_id`, complete replacement content, and explicit `change` classification. |
| Replace obsolete knowledge | `admit` for the replacement, then `lifecycle` for the old identity with a current state token, target state, and reasoned `revision`. |
| Retain distinct knowledge | `admit` for the new Experience. |
| Record contradictory conclusions | `admit` when needed, current reads of both identities, then `declare-conflict` with both state tokens and a nonblank reason. |

For complementary or corrected knowledge within unchanged Applicability, send a complete replacement `content` to `ddm update-content`. For example, after reading the selected Experience's current content and substituting its identity and token:

```json
{
  "request_id": "extract-import-tracing-revise-001",
  "experience_id": "EXISTING_EXPERIENCE_UUID",
  "expected_state": "STATE_TOKEN_FROM_CURRENT_READ",
  "content": "## Problem or observation\nTrace a PE import call.\n\n## Conclusion or method\nFollow import references, then inspect each wrapper's arguments before interpreting the caller.\n\n## Limitations\nRequires an available import table; dynamically resolved APIs need separate analysis.",
  "change": {"meaningful_revision": {
    "reason": "Complement the existing method with argument inspection within the same Applicability.",
    "summary": "Improve the existing import-tracing method.",
    "triggering_feedback": null
  }}
}
```

`update-content` always requires an explicit `change`: `"textual_correction"` for wording, formatting, or typo corrections preserving meaning, or `{"meaningful_revision":{"reason":"...","summary":"...","triggering_feedback":null}}` for a changed method. Omitting `change`, using null, or supplying the old `revision` field is invalid.

This retains the Experience identity, title, Applicability, tags, and Bundle pins. Inspect `history` with `{"experience_id":"EXISTING_EXPERIENCE_UUID"}` for its bounded Revision Records and retained snapshots; use `snapshot` to inspect a retained pre-change state before any `recover-snapshot` operation. The existing history limits are eight revisions and two stable snapshots, not permanent storage of every edit. Reports separately retain the actual selected Application Snapshot beyond ordinary history pruning.

### Content meaning and statistics groups

The maintenance caller must classify changed body or free-text Applicability conditions explicitly as textual correction or meaningful revision. GUI/shared-core general edits support title, body, Applicability, and tags independently; title/tags-only edits need no text-change declaration. CLI `update-content` changes the body only. Use the general editor for other fields, or report a CLI limitation rather than editing stored files.

An actual meaningful method or condition change starts a fresh statistics group. Structured Applicability facet changes require meaningful revision context, and changed exact Bundle pins always start a fresh group; a textual-correction declaration cannot bypass either rule. Title, tags, formatting, and typo corrections preserve the group. An unchanged body or canonical pin set does not reset it. Lifecycle changes preserve the group. Snapshot recovery that changes method, conditions, facets, or pins starts a fresh group rather than reviving the old group's results.

Exact content identity and statistics group are separate: a textual correction may change `content_id` while preserving the group. Each Agent Report keeps its originally selected content and group, so late completion or correction does not credit a revised method. Lifetime metrics retain all applications; current-group metrics describe only the current meaningful content.

### Lifecycle and conflicts

For supersession, admit the reviewed replacement and complete and read back any required exact Bundle pins first. If any command fails, keep the old Experience usable while resolving the failure; continue with the returned replacement identity rather than admitting another copy. Then read the old Experience again and send `ddm lifecycle` a reasoned transition such as:

```json
{
  "request_id": "extract-import-tracing-supersede-001",
  "experience_id": "OLD_EXPERIENCE_UUID",
  "expected_state": "OLD_STATE_TOKEN_FROM_CURRENT_READ",
  "target": "deprecated",
  "revision": {
    "reason": "Superseded by REPLACEMENT_EXPERIENCE_UUID with its required exact Bundle pins verified; retain this method for legacy comparison.",
    "summary": "Prefer the admitted replacement for new analysis.",
    "triggering_feedback": null
  }
}
```

Use `retired` instead when the old knowledge is no longer recommended. Both states preserve the record; Deprecated knowledge remains discoverable, while ordinary retrieval excludes Retired knowledge. The CLI does not enforce replacement readiness across commands: admission, pinning, and lifecycle are separate operations whose order is the calling agent's responsibility.

For contradictory conclusions under the same Applicability, preserve both Experiences and send `ddm declare-conflict` current tokens for both:

```json
{
  "request_id": "extract-import-tracing-conflict-001",
  "left": "FIRST_EXPERIENCE_UUID",
  "expected_left_state": "FIRST_STATE_TOKEN_FROM_CURRENT_READ",
  "right": "SECOND_EXPERIENCE_UUID",
  "expected_right_state": "SECOND_STATE_TOKEN_FROM_CURRENT_READ",
  "reason": "Under the same Applicability, the conclusions disagree about whether the import thunk preserves the incoming argument."
}
```

The declaration preserves both contents and lifecycle states and exposes the disagreement in subsequent retrieval. It does not select a winning conclusion.

`narrow-applicability` requires strict narrowing and confirmed or reclassified applicability-mismatch Feedback; an extraction comparison is not such Feedback. Do not fabricate Feedback or describe an unsupported change as a successful merge. Choose a supported outcome that preserves the knowledge's applicability, use the general editor for an authorized field change, or report the unsupported part for resolution.

Meaningful revision reasons and summaries must be nonblank and at most 1024 bytes each. `triggering_feedback` may be null for ordinary content or lifecycle maintenance. If provided, it must reference a qualifying actual report belonging to that Experience. An extraction comparison alone is not a usage report. `split-experience` is for diagnosed, reviewed splitting under its own Feedback requirements; it is not required for ordinary coexistence through admission.

Read and inspect the `ok` result after every command. These sequences are not one transaction: finish and verify replacement admission and necessary pins before changing the old lifecycle, and retain returned identities when continuing after a partial failure. Supply distinct workspace-scoped request identifiers for distinct mutations. If a response is lost, retry the identical operation and payload with the same identifier. An identical committed retry returns the original result; reusing an identifier for a different operation or payload is rejected. If a new mutation fails `stale_state`, reread and reconsider with a new identifier; do not simply overwrite concurrent changes.

## Continuing quality

When comparison turns into actual application, follow `daedamnesis-use`: confirm `report start` for the selected content/group, one-sentence reason, Agent/task/session identities, and unique request ID before applying; preserve the report ID. The applying AI agent judges use and outcome. Complete that report with simple success, linked failure Feedback, cancelled, or inconclusive. Pending has no inferred timeout. Retry uncertain operations with the same identity and payload; pause an unconfirmed application and keep storage errors separate from Experience failure. A changed completed outcome uses `report correct` on that same report with the reporting Agent's identity and a required reason; Failure corrections require linked Feedback and preserve earlier declarations.

Comparison or a retrieval omission/inappropriate candidate that was never applied can produce standalone diagnostic Feedback without declaring application or increasing usage. Preserve real Retrieval Traces and observed context; report missing evidence honestly. Simple success needs no Helpful Feedback or invented category. Repeated non-applicability prompts diagnosis: retrieval, applicability, content, and Bundle problems need different corrections. Counts alone do not establish that the knowledge is wrong.

Diagnose Feedback against its original Retrieval Trace and observed analysis outcome. Confirm or reclassify only with supporting evidence; leave the diagnosis unresolved when evidence is insufficient. Another candidate ranking higher after removing the current Experience does not by itself establish retrieval failure.

Human interpretations and triage preserve the applying Agent's original claim separately; they cannot overwrite its reported outcome. Feedback and triage do not themselves change Experience content, Applicability, lifecycle, Bundle pins, or retrieval rules. The agent makes explicit maintenance decisions under the existing revision and recovery requirements; no lifecycle change is automatic.
