import { test, expect } from './fixtures';
import { join } from 'node:path';

test('completed applications expose lifetime totals and original report evidence in both themes', async ({ page, host }) => {
  const path = join(host.root, 'alpha');
  const command = (operation: string[], input: unknown) => host.cliInput(['--workspace', path, ...operation], input).result;
  const experience = command(['admit'], { title: 'Completion evidence', content: 'Inspect the original imports.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).experience;
  const selected = host.cli('--workspace', path, 'report', 'selection', experience.id).result;
  for (const outcome of ['success', 'cancelled', 'inconclusive', 'pending']) {
    const report = command(['report', 'start'], { request_id: `start/${outcome}`, selection: { source: 'current', experience_id: experience.id, content_id: selected.content_id, statistics_group: selected.statistics_group }, reason: `Inspect imports for ${outcome}`, agent: 'completion-agent', task: 'imports', session: 'one' }).report;
    if (outcome !== 'pending') command(['report', 'complete'], { request_id: `complete/${outcome}`, report_id: report.id, outcome });
  }
  await page.goto(`${host.url}workspace?workspace=alpha`);
  const row = page.getByRole('button', {name: 'Completion evidence'});
  await expect(row).toContainText('4 AI uses');
  const totals = page.getByRole('region', { name: 'AI usage' });
  for (const name of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name }).click();
    for (const status of ['success', 'cancelled', 'inconclusive', 'pending']) {
      await expect(totals).toContainText(`1 ${status}`);
    }
  }
  await totals.getByRole('link', { name: 'All uses (4)' }).click();
  expect(new URL(page.url()).searchParams.get('experience_id')).toBe(experience.id);
  await expect(page.getByRole('status')).toContainText('4 reports');
  await page.getByRole('button', { name: /success 1/i }).click();
  await expect(page.getByRole('status')).toContainText('1 report');
  await expect(page.getByRole('button', { name: 'Failure 0' })).toBeVisible();
  await page.getByRole('button', { name: /Inspect imports for success/ }).click();
  const detail = page.getByRole('complementary', { name: 'Agent Report details' });
  await expect(detail.getByText('success', { exact: true })).toBeVisible();
  await expect(detail.getByText(/Ended/)).toBeVisible();
  await expect(detail.locator('time')).toHaveCount(2);
  await expect(detail.getByText('Inspect the original imports.', { exact: true })).toBeVisible();
});
