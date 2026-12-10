# Maintenance and Bundles

Read when comparison requires maintenance or extraction yields a reusable tool. Follow the bundled [extraction standard](extraction-standard.md); consult installed `ddm help --json` for exact request shapes. Replace example identities and content with actual values.

## Revise content

Read the current Experience and take its `state_token`. `update-content` replaces complete content while preserving identity, Applicability, tags, and pins. Retain valid knowledge and the three required content headings.

```json
{
  "request_id": "UNIQUE_REVISION_REQUEST",
  "experience_id": "EXPERIENCE_UUID",
  "expected_state": "STATE_TOKEN_FROM_CURRENT_READ",
  "content": "## Problem or observation\nTrace a PE import call.\n\n## Conclusion or method\nFollow import references, then inspect each wrapper's arguments before interpreting the caller.\n\n## Limitations\nRequires an analyzable import table; dynamically resolved APIs need separate analysis.",
  "change": {"meaningful_revision": {
    "reason": "Argument inspection complements the existing method within unchanged Applicability.",
    "summary": "Clarify how wrappers affect interpretation.",
    "triggering_feedback": null
  }}
}
```

Meaningful changes require nonblank `reason` and `summary`, each at most 1024 bytes. For wording-only edits, explicitly use `"change":"textual_correction"`; `change` is required. Ordinary content or lifecycle maintenance may use null `triggering_feedback`; a supplied Feedback must belong to this Experience and have a qualifying confirmed or reclassified diagnosis. Extraction comparison is not usage Feedback.

CLI `update-content` changes only the body. The GUI/shared-core general editor also supports title, Applicability, and tags. Classify body or free-text-condition changes explicitly and follow [Content meaning and statistics groups](extraction-standard.md#content-meaning-and-statistics-groups) for meaningful revisions, forced facet/pin resets, and cosmetic edits. Inspect `history`, then a retained `snapshot`, before considering `recover-snapshot`; ordinary history is bounded while report evidence remains retained.

## Distinguish maintenance operations

- **Independent knowledge:** use reviewed `admit` with a mandatory title, even when related to an existing Experience. Preserve actual human or explicitly trusted named automation review.
- **Narrowing:** `narrow-applicability` requires strict narrowing and actual, confirmed or reclassified `applicability_mismatch` Feedback belonging to the source Experience. Comparison alone does not meet this requirement.
- **Diagnosed splitting:** `split-experience` requires the source's current token, qualifying diagnosed applicability/content Feedback, a distinct-knowledge rationale, and actual review of the new knowledge. It preserves the source and does not inherit its pins.
- **Disagreement:** read both current Experiences and use `declare-conflict`. It records disagreement without choosing a winner or changing either lifecycle.

```json
{
  "request_id": "UNIQUE_CONFLICT_REQUEST",
  "left": "LEFT_EXPERIENCE_UUID",
  "right": "RIGHT_EXPERIENCE_UUID",
  "expected_left_state": "LEFT_CURRENT_STATE_TOKEN",
  "expected_right_state": "RIGHT_CURRENT_STATE_TOKEN",
  "reason": "The conclusions disagree about argument preservation under the same Applicability."
}
```

## Publish and pin Bundles

Create a Bundle only for an independently reusable tool. Daedamnesis manages metadata; package storage and execution remain external.

1. **Reuse:** obtain the existing ID and exact version from library results, confirm with `bundle read`, and copy `result.bundle.reference` into the draft's `bundle_references`. Preserve case; never invent an ID or substitute `latest`.
2. **Draft new metadata:** put `name`, `version`, `usage_contract`, `environment`, and `compatibility` in the draft's `bundles`, without request IDs or assigned identities. Describe a real external package and its actual location. If unavailable, return a Bundle draft without claiming the package was saved.
3. **Define the contract:** specify package location, invocation, inputs, output interpretation, failures, dependencies, and relevant side effects. Use supported compatibility facets. Distinguish instructions from observed execution results.
4. **Publish:** add a fresh request ID to metadata for `bundle create`. For a new version of the same tool, use `bundle publish` with its existing ID and complete new metadata. Retain the returned exact reference; publication never upgrades Experience pins.
5. **Associate:** after reviewed admission, read the Experience and use `set-bundle-pins` with the complete intended set. Verify pins with `read` and exact metadata with `bundle read`. Empty draft Bundle arrays require neither publication nor pin maintenance.

Illustrative `bundle create` input; adapt it to an actual package:

```json
{
  "request_id": "UNIQUE_BUNDLE_REQUEST",
  "name": "Import thunk inspector",
  "version": "1.0.0",
  "usage_contract": {"instructions":"Locate the external thunk-inspector/1.0.0 package. Run python inspect.py INPUT_PE. Read stdout JSON for call sites and argument transfers; a nonzero exit indicates failure."},
  "environment": [{"name":"Python","requirement":">=3.12"}],
  "compatibility": {"format":"pe"}
}
```

Use the actual `result.bundle.reference` in `set-bundle-pins`:

```json
{
  "request_id": "UNIQUE_PINS_REQUEST",
  "experience_id": "EXPERIENCE_UUID",
  "expected_state": "STATE_TOKEN_FROM_CURRENT_READ",
  "references": [{"id":"BUNDLE_UUID","version":"1.0.0"}],
  "context": {"reason":"This method requires the exact tool version.","summary":"Set the complete intended Bundle pin set.","triggering_feedback":null}
}
```

`references` replaces all pins. Preserve other applicable references; `[]` removes all. Changed exact pins start a fresh statistics group; the same canonical set preserves it. Unknown versions cause no partial replacement. Exact published versions are immutable, and successful metadata publication proves neither package storage nor execution.

## Supersede safely

Finish and verify the reviewed replacement and required pins before changing the old Experience. Then read the old state and call `lifecycle` with its current token, a fresh request ID, and a meaningful revision identifying the replacement. Use `deprecated` when historical or specialized usefulness remains, or `retired` when no longer recommended. Both preserve the record.

These commands are separate transactions. On partial failure, retain returned identities and completed steps, keep the old Experience usable until the replacement is ready, and resume from the failed step. Retry uncertain writes identically. A new `stale_state` failure requires rereading and reconsideration with a new request ID; historical or replayed tokens may be stale.
