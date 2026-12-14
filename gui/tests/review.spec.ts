import { test, expect } from './fixtures';
import { join } from 'node:path';

test('human review preserves the Agent failure and exposes honest linked diagnosis in both themes', async ({ page, host }) => {
  const path = join(host.root, 'alpha');
  const command = (args: string[], input: unknown) => host.cliInput(['--workspace', path, ...args], input).result;
  const experience = command(['admit'], { title: 'Failure review evidence', content: 'Original import method.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).experience;
  const selection = host.cli('--workspace', path, 'report', 'selection', experience.id).result;
  const report = command(['report', 'start'], { request_id: 'start', selection: { source: 'current', experience_id: experience.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, reason: 'Identify runtime from imports', agent: 'applying-agent', task: 'imports', session: 'one' }).report;
  command(['report', 'complete'], { request_id: 'failure', report_id: report.id, outcome: 'failure', feedback: { analysis_context: 'Packed PE compiler identification', initial_category: 'experience_content_error', observation: 'Imports produced an incorrect compiler claim', trace_id: null, external_result: null } });
  const feedback = host.cli('--workspace', path, 'report', 'read', report.id).result.linked_feedback[0].feedback;
  command(['feedback', 'triage', feedback.id], { triage: { unresolved: { reason: 'Need an independent reproduction' } } });
  command(['report', 'interpret'], { request_id: 'review', report_id: report.id, reviewer: 'Human analyst', interpretation: 'Evidence is insufficient.' });
  await page.goto(`${host.url}workspace?workspace=alpha&view=reports`);
  await page.getByRole('button', { name: 'Failure 1' }).click();
  const detail = page.getByRole('complementary', { name: 'Agent Report details' });
  await expect(detail.getByText('Imports produced an incorrect compiler claim')).toBeVisible();
  await expect(detail.getByText(/Need an independent reproduction/)).toBeVisible();
  await expect(detail.getByRole('form')).toHaveCount(0);
  await expect(detail.getByText('Retrieval trace')).toHaveCount(0);
  for (const theme of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name: theme }).click();
    await expect(detail.getByText('failure', { exact: true })).toBeVisible();
    await expect(detail.getByText('Human analyst', { exact: true })).toBeVisible();
  }
  const metrics = host.cli('--workspace', path, 'report', 'metrics', experience.id).result.lifetime;
  expect(metrics).toMatchObject({ usage: 1, failure: 1, success: 0 });
  const saved = host.cli('--workspace', path, 'report', 'read', report.id).result;
  expect(saved.report.completion.outcome).toBe('failure');
  expect(saved.linked_feedback[0].feedback.initial_category).toBe('experience_content_error');
  expect(saved.linked_feedback[0].feedback.triage).toEqual({ unresolved: { reason: 'Need an independent reproduction' } });
  const trace = command(['retrieve'], { facets: {}, tags: [], context: [], max_results: 10 });
  const retrieved = command(['report', 'start'], { request_id: 'retrieved-start', selection: { source: 'retrieved', experience_id: experience.id, trace_id: trace.trace_id }, reason: 'Inspect real retrieval diagnosis', agent: 'applying-agent', task: 'imports', session: 'one' }).report;
  command(['report', 'complete'], { request_id: 'retrieved-failure', report_id: retrieved.id, outcome: 'failure', feedback: { analysis_context: 'Original trace context', initial_category: 'retrieval_mismatch', observation: 'Returned guidance was inappropriate', trace_id: null, external_result: null } });
  await page.reload();
  await page.getByRole('button', { name: /Inspect real retrieval diagnosis/ }).click();
  await detail.getByText('Retrieval trace', { exact: true }).filter({visible:true}).click();
  await expect(detail.locator('pre').filter({ hasText: '"candidates"' })).toContainText('"results"');
  await expect(detail.locator('pre')).toContainText(trace.trace_id);
});
