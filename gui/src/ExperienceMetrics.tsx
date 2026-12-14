import { Activity, ArrowUpRight } from 'lucide-react';
import { workspaceUrl } from './api';
import type { ExperienceReportMetrics, ReportMetrics } from './experiences';

export const outcomes = ['success', 'failure', 'pending', 'cancelled', 'inconclusive'] as const;

/** Shows outcomes with counts, keeping pending and neutral declarations separate. */
export function Outcomes({ metrics }: { metrics: ReportMetrics }) {
  return <span className="outcomes">
    {outcomes.filter(key => metrics[key]).map(key =>
      <span key={key} className="outcome" data-state={key}>{metrics[key]} {key}</span>)}
  </span>;
}

/** Links each distinct set of counts to the reports behind it. */
export function ExperienceMetrics({ workspace, id, metrics }: {
  workspace: string; id: string; metrics: ExperienceReportMetrics;
}) {
  const url = `${workspaceUrl(workspace)}&view=reports&experience_id=${encodeURIComponent(id)}`;
  const { lifetime, current_group, statistics_group } = metrics;
  if (!lifetime.usage) return <p className="no-usage"><Activity />No AI uses yet</p>;

  function counts(label: string, totals: ReportMetrics, href: string) {
    return <div className="usage-line">
      <a href={href}><Activity />{label} ({totals.usage})<ArrowUpRight /></a>
      <Outcomes metrics={totals} />
    </div>;
  }
  return <section aria-label="AI usage" className="usage-summary">
    {counts('All uses', lifetime, url)}
    {current_group.usage !== lifetime.usage && counts('Current revision', current_group, `${url}&statistics_group=${statistics_group}`)}
  </section>;
}
