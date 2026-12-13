import { useEffect, useState } from 'react';
import { get, workspaceUrl } from './api';
import { experiencesUrl, type ManagedExperience, type ReportMetrics, type ExperienceReportMetrics } from './experiences';

/** Links totals to reports selecting exactly the requested Experience and optional group. */
function ReportEvidenceLink({ workspace, experienceId, title, statisticsGroup }: { workspace: string; experienceId: string; title: string; statisticsGroup?: string }) {
  const params = new URLSearchParams({ view: 'reports', experience_id: experienceId });
  if (statisticsGroup) params.set('statistics_group', statisticsGroup);
  return <a href={`${workspaceUrl(workspace)}&${params}`} aria-label={`View ${statisticsGroup ? 'current group ' : ''}Agent Reports for ${title}`}>{statisticsGroup ? 'View current group Agent Reports' : 'View Agent Reports'}</a>;
}

const metricNames: (keyof ReportMetrics)[] = ['usage', 'success', 'failure', 'pending', 'cancelled', 'inconclusive'];

export function ReportSummary({ workspace, experience, currentGroup }: {
  workspace: string; experience: ManagedExperience; currentGroup?: boolean;
}) {
  const { lifetime, current_group, statistics_group } = experience.report_metrics;
  const metrics = currentGroup ? current_group : lifetime;
  return <details className="report-summary">
    <summary>Usage {metrics.usage}</summary>
    {metricNames.slice(1).map(key => <span key={key}>{key[0].toUpperCase() + key.slice(1)} <strong>{metrics[key]}</strong></span>)}
    {currentGroup && <code>{statistics_group}</code>}
    <ReportEvidenceLink workspace={workspace} experienceId={experience.id} title={experience.title} statisticsGroup={currentGroup ? statistics_group : undefined} />
  </details>;
}

/** Presents all six effective-status counts without inferring outcomes from elapsed time. */
function MetricCounts({ metrics }: { metrics: ReportMetrics }) {
  return <dl className="report-metrics">{metricNames.map(key => <div key={key}><dt>{key[0].toUpperCase() + key.slice(1)}</dt><dd>{metrics[key]}</dd></div>)}</dl>;
}

/** Reads validated lifetime and current-group evidence after current-record changes or refresh. */
export function ExperienceMetrics({ workspace, experienceId, title, stateToken }: { workspace: string; experienceId: string; title: string; stateToken: string }) {
  const [metrics, setMetrics] = useState<ExperienceReportMetrics>();
  const [error, setError] = useState('');
  const [refresh, setRefresh] = useState(0);
  useEffect(() => {
    const abort = new AbortController();
    setMetrics(undefined); setError('');
    get<ExperienceReportMetrics>(`${experiencesUrl(workspace)}/${encodeURIComponent(experienceId)}/report-metrics`, abort.signal).then(setMetrics).catch(error => {
      if (!abort.signal.aborted) setError(error.message);
    });
    return () => abort.abort();
  }, [workspace, experienceId, stateToken, refresh]);
  return <div className="experience-report-metrics">
    <section aria-label="Lifetime Agent Report totals">
      <h3>Lifetime Agent Reports</h3>
      <p>All registered applications across historical content groups. Pending, Cancelled and Inconclusive contribute no success or failure.</p>
      {metrics && <MetricCounts metrics={metrics.lifetime} />}
      <p><ReportEvidenceLink workspace={workspace} experienceId={experienceId} title={title} /></p>
    </section>
    <section aria-label="Current group Agent Report totals">
      <h3>Current group Agent Reports</h3>
      <p>Applications selecting the current meaningful content group. Late completion and correction stay in their originally selected group.</p>
      {metrics && <><p>Statistics group: <code>{metrics.statistics_group}</code></p><MetricCounts metrics={metrics.current_group} /><p><ReportEvidenceLink workspace={workspace} experienceId={experienceId} title={title} statisticsGroup={metrics.statistics_group} /></p></>}
    </section>
    {error && <p role="alert" className="error">{error}</p>}
    <button type="button" onClick={() => setRefresh(value => value + 1)}>Refresh report totals</button>
  </div>;
}
