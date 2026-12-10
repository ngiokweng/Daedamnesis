export type FeedbackCategory = 'retrieval_mismatch' | 'applicability_mismatch' | 'experience_content_error' | 'bundle_error';
export type FeedbackTriage = 'reported' | { confirmed: { reason: string } } | { unresolved: { reason: string } } | { reclassified: { category: FeedbackCategory; reason: string } };
export type Feedback = {
  id: string; report_id: string | null; experience_id: string; sequence: number;
  analysis_context: string; outcome: string; initial_category: FeedbackCategory; observation: string;
  trace_id: string | null; bundle_references: { id: string; version: string }[];
  external_result: { reference: { id: string; version: string }; runner: string; outcome: string; diagnostics: string } | null;
  triage: FeedbackTriage;
};
export type FeedbackDiagnostics = { feedback: Feedback; trace: { id: string; rule_version: string; index_version: string; query: unknown; candidates: unknown[]; results: unknown[] } | null };

/** Resolves diagnostic operations against the explicitly selected workspace. */
export function feedbackUrl(workspace: string, id: string): string {
  return `/api/workspaces/${encodeURIComponent(workspace)}/feedback/${encodeURIComponent(id)}`;
}

/** Preserves the same request identity when retrying a form after an uncertain response. */
export function reviewRequest(previous: { serialized: string; requestId: string } | undefined, input: unknown) {
  const serialized = JSON.stringify(input);
  return previous?.serialized === serialized ? previous : { serialized, requestId: crypto.randomUUID() };
}
