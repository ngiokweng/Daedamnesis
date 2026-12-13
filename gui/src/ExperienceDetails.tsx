import { Pencil } from 'lucide-react';
import type { CurrentExperience } from './experiences';
import { MarkdownPreview } from './MarkdownPreview';

/** Shows persisted system time in local display form with an unambiguous machine-readable value. */
export function SystemTime({ value }: { value: number }) {
  const date = new Date(value);
  return <time dateTime={date.toISOString()} title={date.toISOString()}>{date.toLocaleDateString()} <span>{date.toLocaleTimeString()}</span></time>;
}

/** Reads the complete current Experience without substituting application metrics or historical content. */
export function ExperienceDetails({ current, onEdit }: { current: CurrentExperience; onEdit?: () => void }) {
  const experience = current.experience;
  const facets = Object.entries(experience.applicability.facets).filter(([, value]) => value !== null);
  return <>
    <p className="eyebrow">EXPERIENCE DETAILS</p>
    <h2>{experience.title}</h2>
    {onEdit && <button type="button" onClick={onEdit}><Pencil />Edit Experience</button>}
    <p><span className="badge" data-state={experience.lifecycle}>{experience.lifecycle}</span></p>
    <dl className="experience-metadata">
      <dt>Identity</dt><dd><code>{experience.id}</code></dd>
      <dt>Created</dt><dd><SystemTime value={experience.created_at} /></dd>
      <dt>Updated</dt><dd><SystemTime value={experience.updated_at} /></dd>
      <dt>Lifecycle reason</dt><dd>{experience.lifecycle_reason ?? 'Active at admission'}</dd>
      <dt>Originating analysis review</dt><dd>{experience.review_source === 'human' ? 'Human' : `Trusted automation: ${experience.review_source.trusted_automation.pipeline}`}</dd>
    </dl>
    <h3>Content</h3><MarkdownPreview content={experience.content} />
    <details><summary>Markdown source</summary><pre className="experience-content">{experience.content}</pre></details>
    <h3>Applicability</h3>
    {facets.length ? <dl>{facets.map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{value?.replaceAll('_', ' ')}</dd></div>)}</dl> : <p>No structured facet restrictions.</p>}
    {experience.applicability.conditions.length ? <ul>{experience.applicability.conditions.map((condition, index) => <li key={index}>{condition}</li>)}</ul> : <p>No additional conditions.</p>}
    <h3>Tags</h3><p>{experience.tags.length ? experience.tags.join(', ') : 'None'}</p>
    <h3>Bundle references</h3>
    {experience.bundle_references.length ? <ul>{experience.bundle_references.map(reference => <li key={`${reference.id}/${reference.version}`}><code>{reference.id}</code> · {reference.version}</li>)}</ul> : <p>No pinned Bundle versions.</p>}
    <details><summary>Maintenance reasons ({experience.revisions.length})</summary>
      {experience.revisions.length ? <ol>{experience.revisions.map(revision => <li key={revision.id}><strong>{revision.context.summary}</strong><p>{revision.context.reason}</p>{revision.context.triggering_feedback && <p>Triggering Feedback: <code>{revision.context.triggering_feedback}</code></p>}</li>)}</ol> : <p>No meaningful revisions recorded.</p>}
    </details>
  </>;
}
