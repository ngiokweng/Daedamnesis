## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues at `ngiokweng/Daedamnesis`. Read `docs/agents/issue-tracker.md` before ticket operations.

### Triage labels

Use the five canonical triage labels. Read `docs/agents/triage-labels.md` before triaging or changing labels.

### Domain docs

Single-context layout: a root glossary and shared ADRs. Read `docs/agents/domain.md` before exploring the codebase.

## Documentation Policy

- **Code is the source of truth.** Do not create or modify documentation by default.
- Do not create Markdown files for implementation plans, progress reports, code analysis, debugging notes, TODOs, or temporary records.
- Do not document information that can be reasonably understood from source code, comments, types, tests, or configuration.
- Documentation is allowed only for essential information that cannot be adequately expressed in code, such as architectural rationale, non-obvious design decisions, or necessary operational procedures.
- Before adding documentation, verify that the information is essential, non-duplicative, and worth maintaining.
- Do not create, update, or reorganize documentation unless explicitly requested or strictly necessary to keep existing essential documentation accurate.
- Prefer updating an existing document over creating a new one.