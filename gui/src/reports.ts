import type { FeedbackDiagnostics } from './review';

export type ReportStatus = 'pending' | 'success' | 'failure' | 'cancelled' | 'inconclusive';
export type AgentReport = {
  id: string; sequence: number; activity_sequence: number; workspace: string; experience_id: string; snapshot_id: string;
  statistics_group: string; started_at: number; status: ReportStatus;
  completion: { outcome: Exclude<ReportStatus, 'pending'>; completed_at: number; feedback_id: string | null } | null;
  corrections: { activity_sequence: number; agent: string; reason: string; outcome: Exclude<ReportStatus, 'pending'>; recorded_at: number; feedback_id: string | null }[];
  interpretations: { activity_sequence: number; reviewer: string; interpretation: string; recorded_at: number }[];
  start: { reason: string; agent: string; task: string; session: string; selection: { source: string; trace_id?: string } };
};
export type ReportPage = { items: AgentReport[]; total: number; offset: number; page_size: number; activity_cursor: number };
export type ReportLivePage = { page: ReportPage; activity_cursor: number; new_activity: number; latest_report_id: string | null };
export type ReportDetail = {
  report: AgentReport;
  linked_feedback: FeedbackDiagnostics[];
  snapshot: { id: string; selection: {
    content_id: string;
    experience: { experience_id: string; title: string; content: string; applicability: { facets: Record<string, string | null>; conditions: string[] }; tags: string[]; bundle_references: { id: string; version: string }[] };
    bundles: { reference: { id: string; version: string }; name: string; usage_contract: { instructions: string }; environment: { name: string; requirement: string }[]; compatibility: Record<string, string | null> }[];
  } };
};

/** Resolves every report operation against the window's explicit workspace registration. */
export function reportsUrl(workspace: string): string {
  return `/api/workspaces/${encodeURIComponent(workspace)}/reports`;
}
