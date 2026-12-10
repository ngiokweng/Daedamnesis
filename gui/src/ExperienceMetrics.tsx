import { useEffect, useState } from 'react';
import { get } from './api';
import { experiencesUrl, type ReportMetrics } from './experiences';

/** Links lifetime totals to the original reports across every historical content group. */
export function ReportEvidenceLink({ workspace, experienceId, title }: { workspace: string; experienceId: string; title: string }) {
  const params = new URLSearchParams({ workspace, view: 'reports', experience_id: experienceId });
  return <a href={`/workspace?${params}`} aria-label={`View Agent Reports for ${title}`}>View report evidence</a>;
}

/** Reads authoritative lifetime counts independently of mutable Experience editing state. */
export function ExperienceMetrics({ workspace, experienceId, title }: { workspace: string; experienceId: string; title: string }) {
  const [metrics, setMetrics] = useState<ReportMetrics>();
  const [error, setError] = useState('');
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    const abort = new AbortController();
    setMetrics(undefined); setError('');
    get<ReportMetrics>(`${experiencesUrl(workspace)}/${encodeURIComponent(experienceId)}/report-metrics`, abort.signal).then(setMetrics).catch(error => {
      if (!abort.signal.aborted) setError(error.message);
    });
    return () => abort.abort();
  }, [workspace, experienceId, refresh]);
  return <section aria-label="Lifetime Agent Report totals">
    <h3>Lifetime Agent Reports</h3>
    <p>All registered applications across historical content groups. Pending, Cancelled and Inconclusive contribute no success or failure.</p>
    {metrics && <dl className="report-metrics">{(Object.keys(metrics) as (keyof ReportMetrics)[]).map(key => <div key={key}><dt>{key[0].toUpperCase() + key.slice(1)}</dt><dd>{metrics[key]}</dd></div>)}</dl>}
    {error && <p role="alert" className="error">{error}</p>}
    <p><ReportEvidenceLink workspace={workspace} experienceId={experienceId} title={title} /></p>
    <button type="button" onClick={() => setRefresh(value => value + 1)}>Refresh report totals</button>
  </section>;
}
