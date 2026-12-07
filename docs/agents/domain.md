# Domain docs

## Layout

Single-context: `GLOSSARY.md` at the repo root and shared decisions in `docs/adr/`.

## Before exploring the codebase

Read the root `GLOSSARY.md` and ADRs relevant to the area being explored.

If these files or directories do not exist, proceed silently. The `domain-modeling` skill creates them as terms and decisions are resolved.

## Vocabulary and decisions

- Use glossary terms for domain concepts in issue titles, proposals, hypotheses, code, and test names.
- For a missing term, reconsider whether it belongs to the domain; note a real gap for `domain-modeling`.
- Explicitly identify any proposal that conflicts with an ADR, and explain why the decision should be reopened.
