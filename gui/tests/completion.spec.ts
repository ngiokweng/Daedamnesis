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
  const row = page.getByRole('row').filter({ has: page.getByRole('button', { name: 'Completion evidence', exact: true }) });
  await expect(row).toContainText('Usage 4');
  await expect(row).toContainText('Success 1');
  await expect(row).toContainText('Failure 0');
  await expect(row).toContainText('Pending 1');
  await expect(row).toContainText('Cancelled 1');
  await expect(row).toContainText('Inconclusive 1');
  await page.getByRole('button', { name: 'Completion evidence', exact: true }).click();
  const totals = page.getByRole('region', { name: 'Lifetime Agent Report totals' });
  await expect(totals.locator('div').filter({ hasText: /^Usage4$/ })).toBeVisible();
  for (const name of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name }).click();
    await expect(totals.locator('div').filter({ hasText: /^Success1$/ })).toBeVisible();
  }
  await totals.getByRole('link', { name: 'View Agent Reports for Completion evidence' }).click();
  await expect(page.getByLabel('Experience identity', { exact: true })).toHaveValue(experience.id);
  await expect(page.getByRole('status')).toContainText('4 reports');
  await page.getByLabel('Report status', { exact: true }).selectOption('success');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('1 report');
  await page.getByRole('button', { name: /Inspect imports for success/ }).click();
  const detail = page.getByRole('complementary', { name: 'Agent Report details' });
  await expect(detail.getByText('Success', { exact: true })).toBeVisible();
  await expect(detail.getByText('success', { exact: true })).toBeVisible();
  await expect(detail.getByText('Ended', { exact: true })).toBeVisible();
  await expect(detail.locator('time')).toHaveCount(2);
  await expect(detail.getByText('Inspect the original imports.', { exact: true })).toBeVisible();
});
