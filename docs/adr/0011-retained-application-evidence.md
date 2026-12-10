# Application evidence outlives bounded edit history

Agent Reports reference immutable **Application Snapshots**, shared by reports that selected the same Experience content and Bundle-version context. Reports, their correction history, associated Feedback, and referenced snapshots remain retained without automatic expiry so that historical counts stay inspectable and a reviewer can reopen the knowledge on which an application was based. Routine edits still use bounded maintenance history; only report-referenced content gains this additional retention.

## Considered Options

- Retain only revision identifiers and bounded maintenance snapshots: rejected because a report can outlive those snapshots, leaving an outcome without readable application evidence.
- Permanently version every edit: rejected because unreferenced wording changes do not justify an unbounded editing history.
