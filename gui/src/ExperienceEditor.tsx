import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { mutate } from './api';
import { experiencesUrl, type CurrentExperience } from './experiences';
import { MarkdownPreview } from './MarkdownPreview';
import './editing.css';

const facets: Record<string, string[]> = {
  domain: ['executable', 'firmware', 'protocol'],
  platform: ['android', 'linux', 'mac_os', 'windows', 'bare_metal'],
  format: ['apk', 'elf', 'mach_o', 'pe', 'raw'],
  toolchain: ['disassembler', 'decompiler', 'debugger'],
  stage: ['triage', 'static_analysis', 'dynamic_analysis'],
};
type Pin = { id: string; version: string };
type Outcome = { value: CurrentExperience; replayed: boolean };

/** Edits independent fields with explicit maintenance meaning and replay-safe submissions. */
export function ExperienceEditor({ workspace, current, onSaved, onCancel }: {
  workspace: string; current?: CurrentExperience; onSaved: (value: CurrentExperience) => void; onCancel: () => void;
}) {
  const original = current?.experience;
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const errorSummary = useRef<HTMLParagraphElement>(null);
  const [title, setTitle] = useState(original?.title ?? '');
  const [content, setContent] = useState(original?.content ?? '');
  const [conditions, setConditions] = useState(original?.applicability.conditions.join('\n') ?? '');
  const [selectedFacets, setSelectedFacets] = useState<Record<string, string | null>>(original?.applicability.facets ?? {});
  const [tags, setTags] = useState(original?.tags.join(', ') ?? '');
  const [pins, setPins] = useState<Pin[]>([]);
  const [review, setReview] = useState('');
  const [pipeline, setPipeline] = useState('');
  const [classification, setClassification] = useState('');
  const [reason, setReason] = useState('');
  const [summary, setSummary] = useState('');
  const [feedback, setFeedback] = useState('');
  const [preview, setPreview] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const request = useRef<{ serialized: string; requestId: string } | undefined>(undefined);
  useEffect(() => { heading.current?.focus(); }, []);
  useEffect(() => { if (error) errorSummary.current?.focus(); }, [error]);
  const parsedConditions = original && conditions === original.applicability.conditions.join('\n')
    ? original.applicability.conditions
    : conditions.split('\n').filter(value => value.trim());
  const facetChanged = !!original && Object.keys(facets).some(key => (original.applicability.facets[key] ?? null) !== (selectedFacets[key] ?? null));
  const textChanged = !!original && (content !== original.content || JSON.stringify(parsedConditions) !== JSON.stringify(original.applicability.conditions));
  const meaningful = facetChanged || classification === 'meaningful_revision';
  const name = current ? 'Edit Experience' : 'New Experience';

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError('');
    const fields = { title, content, applicability: { facets: selectedFacets, conditions: parsedConditions }, tags: tags.split(',').map(value => value.trim()).filter(Boolean) };
    const change = meaningful ? { meaningful_revision: { reason, summary, triggering_feedback: feedback.trim() || null } } : classification === 'textual_correction' ? 'textual_correction' : null;
    const input = current ? { expected_state: current.state_token, edit: { ...fields, change } } : { ...fields, bundle_references: pins, review: review === 'human' ? 'human' : { trusted_automation: { pipeline } } };
    // A lost response must retry the same decision; editing the payload starts a new request.
    const serialized = JSON.stringify(input);
    if (request.current?.serialized !== serialized) request.current = { serialized, requestId: crypto.randomUUID() };
    setSaving(true);
    try {
      const url = current ? `${experiencesUrl(workspace)}/${encodeURIComponent(current.experience.id)}/edit` : experiencesUrl(workspace);
      const result = await mutate<Outcome>(url, 'POST', { ...input, request_id: request.current.requestId });
      onSaved(result.value);
    } catch (error) {
      setError((error as Error).message);
    } finally { setSaving(false); }
  }

  return <section className="experience-editor">
    <h2 id={`${id}-heading`} ref={heading} tabIndex={-1}>{name}</h2>
    <form aria-labelledby={`${id}-heading`} action={experiencesUrl(workspace)} method="post" onSubmit={save}>
      {error && <p className="error" role="alert" ref={errorSummary} tabIndex={-1}>{error}</p>}
      <fieldset disabled={saving} className="editor-fields"><legend className="visually-hidden">Experience fields</legend>
        <label htmlFor={`${id}-title`}>Title (required)</label>
        <input id={`${id}-title`} name="title" required value={title} onChange={event => setTitle(event.target.value)} />
        <label htmlFor={`${id}-content`}>Markdown body (required)</label>
        <textarea id={`${id}-content`} name="content" required rows={12} value={content} onChange={event => setContent(event.target.value)} />
        <button type="button" aria-expanded={preview} aria-controls={`${id}-preview`} onClick={() => setPreview(!preview)}>{preview ? 'Hide preview' : 'Preview Markdown'}</button>
        {preview && <section id={`${id}-preview`} aria-label="Markdown preview" className="editor-preview"><MarkdownPreview content={content} /></section>}
        <fieldset className="editor-facets"><legend>Applicability facets</legend>
          {Object.entries(facets).map(([key, values]) => <div key={key}>
            <label htmlFor={`${id}-${key}`}>{key[0].toUpperCase() + key.slice(1)}</label>
            <select id={`${id}-${key}`} name={key} value={selectedFacets[key] ?? ''} onChange={event => setSelectedFacets({ ...selectedFacets, [key]: event.target.value || null })}>
              <option value="">Any</option>{values.map(value => <option key={value} value={value}>{value.replaceAll('_', ' ')}</option>)}
            </select>
          </div>)}
        </fieldset>
        <label htmlFor={`${id}-conditions`}>Additional conditions</label>
        <p id={`${id}-conditions-hint`} className="field-hint">One free-text condition per line.</p>
        <textarea id={`${id}-conditions`} name="conditions" aria-describedby={`${id}-conditions-hint`} rows={3} value={conditions} onChange={event => setConditions(event.target.value)} />
        <label htmlFor={`${id}-tags`}>Tags</label>
        <p id={`${id}-tags-hint`} className="field-hint">Comma separated labels with alphanumeric endpoints; interior hyphens and underscores allowed.</p>
        <input id={`${id}-tags`} name="tags" aria-describedby={`${id}-tags-hint`} value={tags} onChange={event => setTags(event.target.value)} />
        {!current && <>
          <fieldset><legend>Initial Bundle references</legend>
            <p className="field-hint">Pin existing published Bundle versions. References are validated together with admission.</p>
            {pins.map((pin, index) => <div className="editor-pin" key={index}>
              <div><label htmlFor={`${id}-pin-${index}`}>Bundle identity {index + 1}</label><input id={`${id}-pin-${index}`} name={`bundle-${index}`} required value={pin.id} onChange={event => setPins(pins.map((value, at) => at === index ? { ...value, id: event.target.value } : value))} /></div>
              <div><label htmlFor={`${id}-version-${index}`}>Version {index + 1}</label><input id={`${id}-version-${index}`} name={`version-${index}`} required value={pin.version} onChange={event => setPins(pins.map((value, at) => at === index ? { ...value, version: event.target.value } : value))} /></div>
              <button type="button" onClick={() => setPins(pins.filter((_, at) => at !== index))}>Remove reference {index + 1}</button>
            </div>)}
            <button type="button" onClick={() => setPins([...pins, { id: '', version: '' }])}>Add Bundle reference</button>
          </fieldset>
          <label htmlFor={`${id}-review`}>Originating analysis review (required)</label>
          <select id={`${id}-review`} name="review" required value={review} onChange={event => setReview(event.target.value)}><option value="">Declare completed review</option><option value="human">Reviewed by a human</option><option value="trusted_automation">Reviewed by trusted automation</option></select>
          {review === 'trusted_automation' && <><label htmlFor={`${id}-pipeline`}>Reviewing pipeline (required)</label><input id={`${id}-pipeline`} name="pipeline" required value={pipeline} onChange={event => setPipeline(event.target.value)} /></>}
        </>}
        {current && <fieldset><legend>Change meaning</legend>
          {facetChanged ? <p>Structured Applicability facets changed. This is a meaningful revision and requires a reason and summary.</p> : <>
            <p className="field-hint">Body or free-text condition changes require an explicit declaration.</p>
            <div className="editor-choice"><input id={`${id}-textual`} type="radio" name="change" value="textual_correction" required={textChanged} checked={classification === 'textual_correction'} onChange={event => setClassification(event.target.value)} /><label htmlFor={`${id}-textual`}>Textual correction</label></div>
            <div className="editor-choice"><input id={`${id}-meaningful`} type="radio" name="change" value="meaningful_revision" required={textChanged} checked={classification === 'meaningful_revision'} onChange={event => setClassification(event.target.value)} /><label htmlFor={`${id}-meaningful`}>Meaningful revision</label></div>
          </>}
          {meaningful && <>
            <label htmlFor={`${id}-reason`}>Revision reason (required)</label><textarea id={`${id}-reason`} name="reason" required maxLength={1024} rows={2} value={reason} onChange={event => setReason(event.target.value)} />
            <label htmlFor={`${id}-summary`}>Revision summary (required)</label><textarea id={`${id}-summary`} name="summary" required maxLength={1024} rows={2} value={summary} onChange={event => setSummary(event.target.value)} />
            <label htmlFor={`${id}-feedback`}>Triggering Feedback identity (optional)</label><input id={`${id}-feedback`} name="triggering_feedback" value={feedback} onChange={event => setFeedback(event.target.value)} />
            <p className="field-hint">Reason and summary: at most 1024 UTF-8 bytes each. Feedback must belong to this Experience and have a confirmed or reclassified diagnosis.</p>
          </>}
        </fieldset>}
        <div className="editor-actions"><button type="submit">{saving ? 'Saving…' : current ? 'Save changes' : 'Admit Experience'}</button><button type="button" onClick={onCancel}>Cancel editing</button></div>
      </fieldset>
    </form>
  </section>;
}
