import { Conditions, ExperienceTags, SystemTime } from './ExperienceDetails';
import { BundleDetails } from './BundleInspector';
import { MarkdownPreview } from './MarkdownPreview';
import type { ReportDetail } from './reports';

/** Shows the agent's reason and outcome alongside the exact content used at the time. */
export function ReportEvidence({ detail, filterAgent }: { detail: ReportDetail; filterAgent: (agent: string) => void }) {
  const { report, snapshot, linked_feedback } = detail;
  const { start, completion, corrections, interpretations } = report;
  const { experience, bundles } = snapshot.selection;
  return <>
    <div className="reader-heading">
      <h2>{experience.title}</h2>
      <span className="badge" data-state={report.status}>{report.status}</span>
    </div>
    <p className="byline"><button onClick={() => filterAgent(start.agent)} title="Filter by agent">{start.agent}</button>
      <span>{start.task}</span> · <SystemTime value={report.started_at} /></p>
    <p className="reason">{start.reason}</p>
    {completion && <p className="tags" role="region" aria-label="Original completion">
      {corrections.length ? `Originally ${completion.outcome} · ` : ''}Ended <SystemTime value={completion.completed_at} />
    </p>}
    {corrections.length > 0 && <section aria-label="Report Corrections">
      <h3>Corrections</h3>
      <ol>{corrections.map((correction, i) => <li key={correction.activity_sequence}>
        <strong>{correction.outcome}</strong> · {correction.agent} · <SystemTime value={correction.recorded_at} />
        <p>{correction.reason}</p>
        {correction.feedback_id && <a href={`#feedback-${correction.feedback_id}`}>Feedback for correction {i + 1}</a>}
      </li>)}</ol>
    </section>}
    {linked_feedback.map(({ feedback, trace }) => <section id={`feedback-${feedback.id}`} key={feedback.id} className="feedback">
      <h3>Failure feedback</h3>
      <p>{feedback.observation}</p>
      <p className="tags">{feedback.initial_category.replaceAll('_', ' ')} · {feedback.analysis_context}</p>
      {feedback.triage !== 'reported' && Object.entries(feedback.triage).map(([status, triage]) =>
        <p key={status}>{status} {'category' in triage && String(triage.category).replaceAll('_', ' ')} · {triage.reason}</p>)}
      {feedback.external_result && <pre>{feedback.external_result.diagnostics}</pre>}
      {trace && <details><summary>Retrieval trace</summary><pre>{JSON.stringify(trace, null, 2)}</pre></details>}
    </section>)}
    {interpretations.map(note => <p key={note.activity_sequence}><strong>{note.reviewer}</strong> · {note.interpretation}</p>)}
    <h3 className="snapshot-heading">Experience at time of use</h3>
    <MarkdownPreview content={experience.content} />
    <Conditions value={experience.applicability} />
    <ExperienceTags tags={experience.tags} />
    {bundles.map(bundle => <BundleDetails key={bundle.reference.id + bundle.reference.version} bundle={bundle} />)}
    <details><summary>Report details</summary>
      <dl className="metadata">
        <dt>Session</dt><dd>{start.session}</dd>
        <dt>Source</dt><dd>{start.selection.source}</dd>
        <dt>Workspace</dt><dd>{report.workspace}</dd>
        <dt>Report</dt><dd>{report.id}</dd>
        <dt>Experience</dt><dd>{report.experience_id}</dd>
        <dt>Snapshot</dt><dd>{snapshot.id}</dd>
        <dt>Content</dt><dd>{snapshot.selection.content_id}</dd>
        <dt>Statistics group</dt><dd>{report.statistics_group}</dd>
        {start.selection.trace_id && <><dt>Retrieval trace</dt><dd>{start.selection.trace_id}</dd></>}
      </dl>
    </details>
  </>;
}
