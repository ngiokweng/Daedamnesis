import { test, expect } from './fixtures';
import { join } from 'node:path';

test('Agent Reports reads paginated exact CLI evidence and keeps reading position across themes', async ({ page, context, host }) => {
  const path = join(host.root, 'alpha');
  const experience = host.cliInput(['--workspace', path, 'admit'], { title: 'Original import method', content: `Original selected method.\n\n${'Inspect the original import table before naming the runtime.\n'.repeat(60)}`, applicability: { facets: { platform: 'linux' }, conditions: [] }, tags: ['imports'], review: 'human' }).result.experience;
  const selection = host.cli('--workspace', path, 'report', 'selection', experience.id).result;
  for (let index = 0; index < 26; index++) {
    host.cliInput(['--workspace', path, 'report', 'start'], { request_id: `application/${index}`, selection: { source: 'current', experience_id: experience.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, reason: `Use preserved method ${index}`, agent: index % 2 ? 'agent-two' : 'agent-one', task: 'runtime', session: 'session-a' });
  }
  const current = host.cli('--workspace', path, 'read', experience.id).result;
  host.cliInput(['--workspace', path, 'update-content'], { request_id: 'later-edit', experience_id: experience.id, expected_state: current.state_token, content: 'A newer method that was never selected.', change: { meaningful_revision: { reason: 'Replace the applied method', summary: 'A new method follows the retained selection', triggering_feedback: null } } });
  await page.goto(`${host.url}workspace?workspace=alpha`);
  await page.getByRole('link', { name: 'Agent Reports', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Agent Reports', exact: true })).toBeVisible();
  await expect(page.getByRole('status')).toContainText('26 reports');
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  const selected = page.getByRole('button', { name: /Use preserved method 0 ·/ });
  await selected.focus(); await page.keyboard.press('Enter');
  const detail = page.getByRole('complementary', { name: 'Agent Report details' });
  await expect(detail.getByRole('heading', { name: 'Original import method', exact: true })).toBeVisible();
  await expect(detail.getByText('Original selected method.', { exact: false })).toBeVisible();
  await expect(detail.getByText('A newer method that was never selected.', { exact: false })).toHaveCount(0);
  await expect(detail.getByText('Pending', { exact: true })).toBeVisible();
  await detail.evaluate(element => { element.scrollTop = 550; });
  const scroll = await detail.evaluate(element => element.scrollTop); expect(scroll).toBeGreaterThan(0);
  for (const theme of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name: theme }).click();
    await expect(selected).toHaveAttribute('aria-pressed', 'true');
    expect(await detail.evaluate(element => element.scrollTop)).toBe(scroll);
    await expect(page.getByRole('status')).toContainText('26–26 shown');
  }
  await page.getByLabel('Agent identity').fill('agent-two');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('13 reports');
  const other = await context.newPage();
  await other.goto(`${host.url}workspace?workspace=beta&view=reports`);
  await expect(other.getByRole('status')).toContainText('0 reports');
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});
