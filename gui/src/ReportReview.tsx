import { Select } from './Select';
import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { mutate, requestAttempt } from './api';
import { SystemTime } from './ExperienceDetails';
import { reportsUrl, type AgentReport, type ReportDetail } from './reports';
import { feedbackUrl, type Feedback, type FeedbackCategory, type FeedbackDiagnostics, type FeedbackTriage } from './review';
import './review.css';

const categories: FeedbackCategory[] = ['retrieval_mismatch', 'applicability_mismatch', 'experience_content_error', 'bundle_error'];
const readable = (value: string) => value.replaceAll('_', ' ');

/** Keeps human assessments and diagnostic triage separate from the Agent's original claim. */
export function ReportReview({ workspace, detail }: { workspace: string; detail: ReportDetail }) {
  const [reviewed, setReviewed] = useState(detail);
  useEffect(() => { setReviewed(detail); }, [detail]);
  return <section className="report-review">
    <h3>Linked Feedback</h3>
    {reviewed.linked_feedback.length ? reviewed.linked_feedback.map(diagnostics => <FeedbackReview key={diagnostics.feedback.id} workspace={workspace} diagnostics={diagnostics} />)
      : <p>No linked failure Feedback. Standalone Feedback does not declare an application.</p>}
    <h3>Human interpretations</h3>
    <p>Independent human readings preserve the Agent's original declaration and do not change its success or failure totals.</p>
    {reviewed.report.interpretations.length ? <ol className="review-interpretations">{reviewed.report.interpretations.map(interpretation => <li key={interpretation.activity_sequence}>
      <p><strong>{interpretation.reviewer}</strong> · <SystemTime value={interpretation.recorded_at} /></p>
      <p className="review-observation">{interpretation.interpretation}</p>
    </li>)}</ol> : <p>No human interpretations recorded.</p>}
    <InterpretationForm workspace={workspace} report={reviewed.report} onSaved={saved => {
      const interpretation = saved.interpretations[saved.interpretations.length - 1];
      // An intentional local review must not pull later Agent corrections into a frozen reading.
      setReviewed(previous => ({ ...previous, report: { ...previous.report, interpretations: previous.report.interpretations.some(i => i.activity_sequence === interpretation.activity_sequence) ? previous.report.interpretations : [...previous.report.interpretations, interpretation] } }));
    }} />
  </section>;
}

function InterpretationForm({ workspace, report, onSaved }: { workspace: string; report: AgentReport; onSaved: (report: AgentReport) => void }) {
  const id = useId();
  const [reviewer, setReviewer] = useState('');
  const [interpretation, setInterpretation] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [status, setStatus] = useState('');
  const errorSummary = useRef<HTMLParagraphElement>(null);
  const request = useRef<ReturnType<typeof requestAttempt>>(undefined);
  useEffect(() => { if (error) errorSummary.current?.focus(); }, [error]);
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setError(''); setStatus('');
    const input = { reviewer, interpretation };
    request.current = requestAttempt(request.current, input);
    setSaving(true);
    try {
      const saved = await mutate<{ value: AgentReport }>(`${reportsUrl(workspace)}/${encodeURIComponent(report.id)}/interpretations`, 'POST', { ...input, request_id: request.current.requestId });
      onSaved(saved.value); setInterpretation(''); request.current = undefined;
      setStatus('Interpretation saved. Agent outcome and totals are unchanged.');
    } catch (error) { setError((error as Error).message); }
    finally { setSaving(false); }
  }
  return <form className="review-form" aria-label="Add human interpretation" action={`${reportsUrl(workspace)}/${encodeURIComponent(report.id)}/interpretations`} method="post" onSubmit={submit}>
    {error && <p className="error" role="alert" ref={errorSummary} tabIndex={-1}>{error}</p>}
    <fieldset disabled={saving}><legend>Add an independent interpretation</legend>
      <label htmlFor={`${id}-reviewer`}>Reviewer</label><input id={`${id}-reviewer`} name="reviewer" autoComplete="name" required maxLength={1024} value={reviewer} onChange={event => setReviewer(event.target.value)} />
      <label htmlFor={`${id}-interpretation`}>Independent interpretation</label><textarea id={`${id}-interpretation`} name="interpretation" required maxLength={16384} rows={4} value={interpretation} onChange={event => setInterpretation(event.target.value)} />
      <button type="submit">{saving ? 'Saving interpretation…' : 'Add interpretation'}</button>
    </fieldset><p aria-live="polite">{status}</p>
  </form>;
}

function FeedbackReview({ workspace, diagnostics }: { workspace: string; diagnostics: FeedbackDiagnostics }) {
  const [feedback, setFeedback] = useState(diagnostics.feedback);
  useEffect(() => { setFeedback(diagnostics.feedback); }, [diagnostics]);
  const { trace } = diagnostics;
  const triage = feedback.triage;
  const state = typeof triage === 'string' ? triage : Object.keys(triage)[0];
  const diagnosis = typeof triage === 'string' ? undefined : Object.values(triage)[0] as { reason: string; category?: FeedbackCategory };
  return <section id={`feedback-${feedback.id}`} tabIndex={-1} className="feedback-review">
    <h4>Diagnostic submission</h4>
    <dl><dt>Feedback identity</dt><dd><code>{feedback.id}</code></dd><dt>Submitted category</dt><dd>{readable(feedback.initial_category)}</dd><dt>Submitted outcome</dt><dd>{feedback.outcome}</dd><dt>Analysis context</dt><dd className="review-observation">{feedback.analysis_context}</dd></dl>
    <p className="review-observation">{feedback.observation}</p>
    <h4>Retrieval evidence</h4>
    {trace ? <><dl><dt>Real Retrieval Trace</dt><dd><code>{trace.id}</code></dd><dt>Retrieval rule</dt><dd>{trace.rule_version}</dd><dt>Index version</dt><dd>{trace.index_version}</dd></dl>
      <details><summary>Complete preserved Retrieval Trace</summary><pre className="experience-content">{JSON.stringify(trace, null, 2)}</pre></details></>
      : <p>No Retrieval Trace was supplied. The selected application snapshot and submitted observation are the available evidence.</p>}
    <h4>Selected diagnostic Bundle pins</h4>
    {feedback.bundle_references.length ? <ul>{feedback.bundle_references.map(pin => <li key={`${pin.id}/${pin.version}`}><code>{pin.id}</code> · {pin.version}</li>)}</ul> : <p>No Bundle versions were selected.</p>}
    {feedback.external_result && <><h4>External runner result</h4><p>{feedback.external_result.runner} · {feedback.external_result.outcome}</p><p><code>{feedback.external_result.reference.id}</code> · {feedback.external_result.reference.version}</p><pre className="experience-content">{feedback.external_result.diagnostics}</pre></>}
    <h4>Current triage</h4><p>{readable(state)}{diagnosis?.category && ` · ${readable(diagnosis.category)}`}</p>{diagnosis && <p className="review-observation">{diagnosis.reason}</p>}
    <TriageForm workspace={workspace} feedback={feedback} onSaved={setFeedback} />
  </section>;
}

function TriageForm({ workspace, feedback, onSaved }: { workspace: string; feedback: Feedback; onSaved: (feedback: Feedback) => void }) {
  const id = useId();
  const [diagnosis, setDiagnosis] = useState('');
  const [category, setCategory] = useState('');
  const [reason, setReason] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [status, setStatus] = useState('');
  const errorSummary = useRef<HTMLParagraphElement>(null);
  const request = useRef<ReturnType<typeof requestAttempt>>(undefined);
  useEffect(() => { if (error) errorSummary.current?.focus(); }, [error]);
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); setError(''); setStatus('');
    const triage: FeedbackTriage = diagnosis === 'reclassified' ? { reclassified: { category: category as FeedbackCategory, reason } } : diagnosis === 'confirmed' ? { confirmed: { reason } } : { unresolved: { reason } };
    request.current = requestAttempt(request.current, triage);
    setSaving(true);
    try {
      const result = await mutate<{ value: Feedback }>(`${feedbackUrl(workspace, feedback.id)}/triage`, 'POST', { request_id: request.current.requestId, triage });
      onSaved(result.value); setStatus('Triage saved. Submitted category and Agent outcome are unchanged.');
    } catch (error) { setError((error as Error).message); }
    finally { setSaving(false); }
  }
  return <form className="review-form" aria-label="Feedback Triage" action={`${feedbackUrl(workspace, feedback.id)}/triage`} method="post" onSubmit={submit}>
    {error && <p className="error" role="alert" ref={errorSummary} tabIndex={-1}>{error}</p>}
    <fieldset disabled={saving}><legend>Review diagnosis</legend>
      <label htmlFor={`${id}-diagnosis`}>Triage diagnosis</label><Select id={`${id}-diagnosis`} name="diagnosis" required value={diagnosis} onChange={event => setDiagnosis(event.target.value)}><option value="">Choose a diagnosis</option><option value="confirmed">Confirm submitted category</option><option value="reclassified">Reclassify cause</option><option value="unresolved">Insufficient evidence</option></Select>
      {diagnosis === 'reclassified' && <><label htmlFor={`${id}-category`}>Reclassified category</label><Select id={`${id}-category`} name="category" required value={category} onChange={event => setCategory(event.target.value)}><option value="">Choose a different cause</option>{categories.filter(category => category !== feedback.initial_category).map(category => <option key={category} value={category}>{readable(category)}</option>)}</Select></>}
      <label htmlFor={`${id}-reason`}>Triage reason</label><textarea id={`${id}-reason`} name="reason" required rows={3} value={reason} onChange={event => setReason(event.target.value)} />
      <button type="submit">{saving ? 'Saving triage…' : 'Save triage'}</button>
    </fieldset><p aria-live="polite">{status}</p>
  </form>;
}
