import { useEffect, useId, useRef, useState, type FormEvent } from 'react';
import { mutate, requestAttempt } from './api';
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
type Outcome = { value: CurrentExperience };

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
  const [classification, setClassification] = useState('');
  const [reason, setReason] = useState('');
  const [summary, setSummary] = useState('');
  const [preview, setPreview] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const request = useRef<ReturnType<typeof requestAttempt>>(undefined);
  useEffect(() => { heading.current?.focus(); }, []);
  useEffect(() => { if (error) errorSummary.current?.focus(); }, [error]);
  const parsedConditions = original && conditions === original.applicability.conditions.join('\n')
    ? original.applicability.conditions
    : conditions.split('\n').filter(value => value.trim());
  const facetChanged = !!original && Object.keys(facets).some(key => (original.applicability.facets[key] ?? null) !== (selectedFacets[key] ?? null));
  const textChanged = !!original && (content !== original.content || JSON.stringify(parsedConditions) !== JSON.stringify(original.applicability.conditions));
  const meaningful = facetChanged || (textChanged && classification === 'meaningful_revision');
  const name = current ? 'Edit Experience' : 'New Experience';

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setError('');
    const fields = { title, content, applicability: { facets: selectedFacets, conditions: parsedConditions }, tags: tags.split(',').map(value => value.trim()).filter(Boolean) };
    const change = meaningful
      ? { meaningful_revision: { reason, summary, triggering_feedback: null } }
      : textChanged ? 'textual_correction' : null;
    const input = current ? { expected_state: current.state_token, edit: { ...fields, change } } : { ...fields, bundle_references: [], review: 'human' };
    // A lost response must retry the same decision; editing the payload starts a new request.
    request.current = requestAttempt(request.current, input);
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
        <label htmlFor={`${id}-title`}>Title</label>
        <input id={`${id}-title`} name="title" required value={title} onChange={event => setTitle(event.target.value)} />
        <label htmlFor={`${id}-content`}>Markdown body</label>
        <textarea id={`${id}-content`} name="content" required rows={8} value={content} onChange={event => setContent(event.target.value)} />
        <button type="button" aria-expanded={preview} aria-controls={`${id}-preview`} onClick={() => setPreview(!preview)}>{preview ? 'Hide preview' : 'Preview Markdown'}</button>
        {preview && <section id={`${id}-preview`} aria-label="Markdown preview" className="editor-preview"><MarkdownPreview content={content} /></section>}
        <label htmlFor={`${id}-tags`}>Tags</label>
        <input id={`${id}-tags`} name="tags" placeholder="Comma separated" value={tags} onChange={event => setTags(event.target.value)} />
        <details><summary>Applicability</summary>
          <div className="editor-facets">
            {Object.entries(facets).map(([key, values]) => <div key={key}>
              <label htmlFor={`${id}-${key}`}>{key[0].toUpperCase() + key.slice(1)}</label>
              <select id={`${id}-${key}`} name={key} value={selectedFacets[key] ?? ''} onChange={event => setSelectedFacets({ ...selectedFacets, [key]: event.target.value || null })}>
                <option value="">Any</option>{values.map(value => <option key={value} value={value}>{value.replaceAll('_', ' ')}</option>)}
              </select>
            </div>)}
          </div>
          <label htmlFor={`${id}-conditions`}>Additional conditions</label>
          <textarea id={`${id}-conditions`} name="conditions" placeholder="One per line" rows={3} value={conditions} onChange={event => setConditions(event.target.value)} />
        </details>
        {!current && <label className="editor-choice"><input type="checkbox" required />I reviewed the original analysis</label>}
        {textChanged && !facetChanged && <fieldset><legend>What changed?</legend>
          <label className="editor-choice"><input type="radio" name="change" required value="textual_correction" checked={classification === 'textual_correction'} onChange={event => setClassification(event.target.value)} />Textual correction</label>
          <label className="editor-choice"><input type="radio" name="change" required value="meaningful_revision" checked={classification === 'meaningful_revision'} onChange={event => setClassification(event.target.value)} />Meaningful revision</label>
        </fieldset>}
        {meaningful && <>
          <label htmlFor={`${id}-summary`}>Revision summary</label>
          <input id={`${id}-summary`} name="summary" required maxLength={1024} value={summary} onChange={event => setSummary(event.target.value)} />
          <label htmlFor={`${id}-reason`}>Revision reason</label>
          <input id={`${id}-reason`} name="reason" required maxLength={1024} value={reason} onChange={event => setReason(event.target.value)} />
        </>}
        <div className="actions"><button type="submit" className="primary">{saving ? 'Saving…' : current ? 'Save changes' : 'Save Experience'}</button><button type="button" onClick={onCancel}>Cancel</button></div>
      </fieldset>
    </form>
  </section>;
}
