export type Lifecycle = 'active' | 'deprecated' | 'retired';
export type ReportMetrics = { usage: number; success: number; failure: number; pending: number; cancelled: number; inconclusive: number };
export type ManagedExperience = {
  id: string;
  title: string;
  lifecycle: Lifecycle;
  applicability: { facets: Record<string, string | null>; conditions: string[] };
  tags: string[];
  created_at: number;
  updated_at: number;
  report_metrics: ReportMetrics;
};
export type ManagementPage = { items: ManagedExperience[]; total: number; offset: number; page_size: number };
export type Experience = Omit<ManagedExperience, 'report_metrics'> & {
  content: string;
  bundle_references: { id: string; version: string }[];
  lifecycle_reason: string | null;
  review_source: 'human' | { trusted_automation: { pipeline: string } };
  revisions: { id: string; kind: string | Record<string, unknown>; context: { reason: string; summary: string; triggering_feedback: string | null } }[];
};
export type CurrentExperience = { experience: Experience; state_token: string };

/** Keeps the selected workspace explicit for every Experience read or future maintenance request. */
export function experiencesUrl(workspace: string): string {
  return `/api/workspaces/${encodeURIComponent(workspace)}/experiences`;
}
