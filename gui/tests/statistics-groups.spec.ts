import { test, expect } from './fixtures';
import { join } from 'node:path';

test('meaningful edits refresh current-group totals and evidence links filter actual selected groups', async ({ page, host }) => {
  const args = ['--workspace', join(host.root, 'alpha')];
  const command = (operation: string[], input: unknown) => host.cliInput([...args, ...operation], input).result;
  const experience = command(['admit'], { title: 'Grouped imports', content: 'Original method', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).experience;
  const start = (request: string) => {
    const selection = host.cli(...args, 'report', 'selection', experience.id).result;
    return command(['report', 'start'], { request_id: request, selection: { source: 'current', experience_id: experience.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, agent: 'agent', task: 'task', session: 'session', reason: request }).report;
  };
  const original = start('Apply original method');
  command(['report', 'complete'], { request_id: 'success', report_id: original.id, outcome: 'success' });
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await page.getByRole('button', { name: 'Grouped imports', exact: true }).click();
  const detail = page.getByRole('complementary', { name: 'Experience details' });
  const lifetime = detail.getByRole('region', { name: 'Lifetime Agent Report totals', exact: true });
  const current = detail.getByRole('region', { name: 'Current group Agent Report totals', exact: true });
  await expect(current.locator('div').filter({ hasText: /^Success1$/ })).toBeVisible();
  await detail.getByRole('button', { name: 'Edit Experience', exact: true }).click();
  const form = page.getByRole('form', { name: 'Edit Experience' });
  await form.getByLabel('Markdown body (required)').fill('Revised method');
  await form.getByLabel('Meaningful revision', { exact: true }).check();
  await form.getByLabel('Revision reason (required)').fill('Method changed');
  await form.getByLabel('Revision summary (required)').fill('New method');
  await form.getByRole('button', { name: 'Save changes', exact: true }).click();
  await expect(current.locator('div').filter({ hasText: /^Usage0$/ })).toBeVisible();
  await expect(lifetime.locator('div').filter({ hasText: /^Success1$/ })).toBeVisible();
  const row = page.getByRole('row').filter({ has: page.getByRole('button', { name: 'Grouped imports', exact: true }) });
  await expect(row.getByRole('cell').nth(2)).toContainText('Usage 1');
  await expect(row.getByRole('cell').nth(3)).toContainText('Usage 0');
  const revised = start('Apply revised method');
  command(['report', 'complete'], { request_id: 'cancel', report_id: revised.id, outcome: 'cancelled' });
  command(['report', 'correct'], { request_id: 'late-correction', report_id: original.id, agent: 'agent', reason: 'Review was inconclusive', outcome: 'inconclusive' });
  await detail.getByRole('button', { name: 'Refresh report totals', exact: true }).click();
  await expect(lifetime.locator('div').filter({ hasText: /^Usage2$/ })).toBeVisible();
  await expect(lifetime.locator('div').filter({ hasText: /^Inconclusive1$/ })).toBeVisible();
  await expect(current.locator('div').filter({ hasText: /^Usage1$/ })).toBeVisible();
  await expect(current.locator('div').filter({ hasText: /^Cancelled1$/ })).toBeVisible();
  const group = host.cli(...args, 'report', 'selection', experience.id).result.statistics_group;
  for (const theme of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name: theme }).click();
    await expect(current.getByText(group, { exact: true })).toBeVisible();
  }
  await current.scrollIntoViewIfNeeded();
  await page.screenshot({ path: test.info().outputPath('statistics-groups.png'), fullPage: true });
  const link = current.getByRole('link', { name: 'View current group Agent Reports for Grouped imports', exact: true });
  await link.focus(); await page.keyboard.press('Enter');
  await expect(page.getByLabel('Statistics group identity', { exact: true })).toHaveValue(group);
  await expect(page.getByRole('status')).toContainText('1 report');
  await expect(page.getByRole('button', { name: /Apply revised method/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /Apply original method/ })).toHaveCount(0);
  await page.getByLabel('Statistics group identity', { exact: true }).fill('');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('2 reports');
  await page.getByRole('button', { name: /Apply original method/ }).click();
  await expect(page.getByRole('complementary', { name: 'Agent Report details' }).getByText('Original method', { exact: true })).toBeVisible();
});
