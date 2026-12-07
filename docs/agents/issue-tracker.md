# Issue tracker: GitHub

Issues and specs live in GitHub Issues at `ngiokweng/Daedamnesis`. Use the `gh` CLI.

## Conventions

- Verify the target with `gh repo view --json nameWithOwner` before the first issue creation of a session. It must resolve to `ngiokweng/Daedamnesis`; use `--repo ngiokweng/Daedamnesis` when needed.
- Create: `gh issue create --title "..." --body-file <body-file>`. Write multiline bodies to a file first.
- Read: `gh issue view <number> --json number,title,body,labels,comments`.
- List: `gh issue list --state open --json number,title,body,labels,comments`, adding label and state filters as needed.
- Edit: `gh issue edit <number> --body-file <body-file>`.
- Comment: `gh issue comment <number> --body-file <body-file>`.
- Apply or remove labels: `gh issue edit <number> --add-label "..."` or `--remove-label "..."`. Use the mapping in `triage-labels.md`.
- Close: post the explanation as a comment, then run `gh issue close <number>`. Comment separately even if the issue is already closed.

## Relationships

- Parent/child: `gh issue create --parent <parent> ...`, or `gh issue edit <parent> --add-sub-issue <child>`.
- Blocking: use native dependencies with `gh issue create --blocked-by <number>,<number> ...` or `gh issue edit <child> --add-blocked-by <blocker>`.
- Count open blockers: `gh api repos/ngiokweng/Daedamnesis/issues/<number> --jq .issue_dependencies_summary.blocked_by`. Zero means unblocked.
- If native relationships are unavailable, put `Part of #<parent>` or `Blocked by: #<number>, #<number>` at the top of the child body. Also list children in the parent's task list. A ticket is unblocked when every blocker is closed.

## Pull requests as a triage surface

**PRs as a request surface: no.**

## Skill operations

"Publish to the issue tracker" means create a GitHub issue. "Fetch the relevant ticket" means read the issue and its comments.

## Wayfinding operations

Used by `/wayfinder`:

- Map: one issue labelled `wayfinder:map`, with Notes / Decisions-so-far / Fog in its body.
- Child ticket: link it to the map as a sub-issue. Use `wayfinder:<type>`, where type is `research`, `prototype`, `grilling`, or `task`. Assign claimed tickets to the driving developer.
- Frontier: take the first open child in map order with no assignee and no open blockers. Query native sub-issues with `gh api --paginate repos/ngiokweng/Daedamnesis/issues/<map>/sub_issues --jq '.[] | select(.state == "open" and (.assignees | length) == 0 and .issue_dependencies_summary.blocked_by == 0) | .number'`. For fallback relationships, inspect the map's task list and each child's blockers.
- Claim: `gh issue edit <number> --add-assignee "@me"`.
- Resolve: comment with the result, close the child, and append a brief finding and link to the map's Decisions-so-far.
