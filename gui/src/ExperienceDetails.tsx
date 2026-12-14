import { Pencil } from 'lucide-react';
import { BundleInspector } from './BundleInspector';
import { ExperienceActions } from './ExperienceActions';
import { ExperienceMetrics } from './ExperienceMetrics';
import type { CurrentExperience, ExperienceReportMetrics, Experience } from './experiences';
import { MarkdownPreview } from './MarkdownPreview';

/** Formats a stored timestamp for local display while retaining its ISO value. */
export function SystemTime({ value }: { value: number }) {
  const date = new Date(value);
  return <time dateTime={date.toISOString()}>{date.toLocaleString()}</time>;
}

/** Displays experience tags in source order in the list and reader. */
export function ExperienceTags({ tags }: { tags: string[] }) {
  return tags.length ? <span className="experience-tags">
    {tags.map(tag => <span key={tag}>{tag}</span>)}
  </span> : null;
}

/** Renders only the applicable conditions supplied with the selected content. */
export function Conditions({ value }: { value: Experience['applicability'] }) {
  const facets = Object.entries(value.facets).filter(([, item]) => item);
  if (!facets.length && !value.conditions.length) return null;
  return <section className="conditions" aria-label="Applicability">
    {facets.map(([key, item]) => <span className="badge" key={key}>{key} · {item?.replaceAll('_', ' ')}</span>)}
    {value.conditions.map((item, index) => <p key={index}>{item}</p>)}
  </section>;
}

/** Puts the method and its reported outcomes before provenance and change history. */
export function ExperienceDetails({ workspace, current, metrics, onEdit, onRemoved }: {
  workspace: string; current: CurrentExperience; metrics: ExperienceReportMetrics; onEdit: () => void; onRemoved: () => void;
}) {
  const e = current.experience;
  return <>
    <div className="reader-heading">
      <h2>{e.title}</h2>
      <button aria-label="Edit Experience" onClick={onEdit}><Pencil />Edit</button>
      <ExperienceActions workspace={workspace} current={current} onRemoved={onRemoved} />
    </div>
    <ExperienceTags tags={e.tags} />
    {e.lifecycle !== 'active' && <p><span className="badge" data-state={e.lifecycle}>{e.lifecycle}</span> {e.lifecycle_reason}</p>}
    <ExperienceMetrics workspace={workspace} id={e.id} metrics={metrics} />
    <MarkdownPreview content={e.content} />
    <Conditions value={e.applicability} />
    {e.bundle_references.length > 0 && <BundleInspector workspace={workspace} pins={e.bundle_references} />}
    <details><summary>Details and history</summary>
      <dl className="metadata">
        <dt>Identity</dt><dd><code>{e.id}</code></dd>
        <dt>Created</dt><dd><SystemTime value={e.created_at} /></dd>
        <dt>Updated</dt><dd><SystemTime value={e.updated_at} /></dd>
        <dt>Reviewed by</dt><dd>{e.review_source === 'human' ? 'Human' : e.review_source.trusted_automation.pipeline}</dd>
      </dl>
      {e.revisions.map(({ id, context }) => <p key={id}><strong>{context.summary}</strong><br />{context.reason}
        {context.triggering_feedback && <code> · {context.triggering_feedback}</code>}</p>)}
    </details>
  </>;
}
