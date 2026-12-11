import { test, expect } from './fixtures';
import { join } from 'node:path';

test('independent CLI activity is live until reading history, then follows only by choice', async ({ page, context, host }) => {
  const path = join(host.root, 'alpha');
  const experience = host.cliInput(['--workspace', path, 'admit'], { title: 'Live import evidence', content: `Original method\n${'Inspect the preserved import table.\n'.repeat(80)}`, applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).result.experience;
  const selection = host.cli('--workspace', path, 'report', 'selection', experience.id).result;
  const start = (index: number, overrides = {}) => host.cliInput(['--workspace', path, 'report', 'start'], { request_id: `live/${index}`, selection: { source: 'current', experience_id: experience.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, reason: `Live application ${index}`, agent: 'agent-live', task: 'task-live', session: 'session-live', ...overrides }).result.report;
  for (let index = 0; index < 26; index++) start(index);
  await page.goto(`${host.url}workspace?workspace=alpha&view=reports`);
  await expect(page.getByRole('status')).toContainText('26 reports');
  start(26);
  await expect(page.getByRole('status')).toContainText('27 reports', { timeout: 3000 });
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  const oldest = page.getByRole('button', { name: /Live application 0 ·/ });
  await oldest.click();
  const detail = page.getByRole('complementary', { name: 'Agent Report details' });
  await expect(detail.getByRole('heading', { name: 'Live import evidence' })).toBeVisible();
  await detail.evaluate(element => { element.scrollTop = 500; });
  const scroll = await detail.evaluate(element => element.scrollTop);
  const other = await context.newPage();
  await other.goto(`${host.url}workspace?workspace=beta&view=reports`);
  start(27);
  await expect(page.getByRole('status')).toContainText('1 new activity', { timeout: 3000 });
  await expect(page.getByRole('status')).toContainText('26–27 shown');
  await expect(oldest).toHaveAttribute('aria-pressed', 'true');
  expect(await detail.evaluate(element => element.scrollTop)).toBe(scroll);
  await expect(other.getByRole('status')).toContainText('0 reports');
  for (const theme of [/Graphite/, /Ink/]) {
    await page.getByRole('button', { name: theme }).click();
    await expect(page.getByRole('status')).toContainText('1 new activity');
    expect(await detail.evaluate(element => element.scrollTop)).toBe(scroll);
  }
  await page.getByRole('button', { name: 'Previous page', exact: true }).click();
  await expect(page.getByRole('button', { name: /Live application 26 ·/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /Live application 27 ·/ })).toHaveCount(0);
  await expect(page.getByRole('status')).toContainText('1 new activity');
  await page.getByLabel('Agent identity', { exact: true }).fill('agent-live');
  await page.getByLabel('Task identity', { exact: true }).fill('task-live');
  await page.getByLabel('Session identity', { exact: true }).fill('session-live');
  await page.getByLabel('Report status', { exact: true }).selectOption('pending');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('1 new activity');
  await expect(detail.getByRole('heading', { name: 'Live import evidence' })).toBeVisible();
  start(28, { agent: 'unrelated' });
  start(29);
  await expect(page.getByRole('status')).toContainText('2 new activities', { timeout: 3000 });
  expect(await detail.evaluate(element => element.scrollTop)).toBe(scroll);
  await page.getByRole('button', { name: 'Follow latest activity', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('29 reports');
  await expect(detail.getByText('Live application 29', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: /Live application 29 ·/ })).toHaveAttribute('aria-pressed', 'true');
  expect(await detail.evaluate(element => element.scrollTop)).toBe(0);
});

test('completion activity crosses status filters without replacing the report being read', async ({ page, host }) => {
  const path = join(host.root, 'alpha');
  const experience = host.cliInput(['--workspace', path, 'admit'], { title: 'Completion evidence', content: `Preserved method\n${'Inspect the preserved runtime.\n'.repeat(80)}`, applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).result.experience;
  const selection = host.cli('--workspace', path, 'report', 'selection', experience.id).result;
  let oldest: any;
  let newest: any;
  for (let index = 0; index < 26; index++) {
    const report = host.cliInput(['--workspace', path, 'report', 'start'], { request_id: `completion/${index}`, selection: { source: 'current', experience_id: experience.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, reason: `Completion application ${index}`, agent: 'completion-agent', task: 'completion-task', session: 'completion-session' }).result.report;
    if (index === 0) oldest = report;
    if (index === 25) newest = report;
  }
  await page.goto(`${host.url}workspace?workspace=alpha&view=reports&experience_id=${experience.id}`);
  await expect(page.getByLabel('Experience identity')).toHaveValue(experience.id);
  await page.getByLabel('Report status').selectOption('pending');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('26 reports');
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await page.getByRole('button', { name: /Completion application 0 ·/ }).click();
  const detail = page.getByRole('complementary', { name: 'Agent Report details' });
  await expect(detail.getByText('Pending', { exact: true })).toBeVisible();
  await detail.evaluate(element => { element.scrollTop = 500; });
  const scroll = await detail.evaluate(element => element.scrollTop);
  const finish = { request_id: 'external-completion', report_id: oldest.id, outcome: 'success' };
  host.cliInput(['--workspace', path, 'report', 'complete'], finish);
  host.cliInput(['--workspace', path, 'report', 'complete'], finish);
  await expect(page.getByRole('status')).toContainText('1 new activity', { timeout: 3000 });
  await expect(page.getByRole('status')).toContainText('26–26 shown');
  await expect(detail.getByText('Pending', { exact: true })).toBeVisible();
  expect(await detail.evaluate(element => element.scrollTop)).toBe(scroll);
  await page.getByLabel('Report status').selectOption('success');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('0 reports');
  await expect(page.getByRole('status')).toContainText('1 new activity');
  await expect(detail.getByText('Pending', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: /Graphite/ }).click();
  expect(await detail.evaluate(element => element.scrollTop)).toBe(scroll);
  await page.getByRole('button', { name: 'Follow latest activity', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('1 report');
  await expect(detail.getByRole('region', { name: 'Original completion' })).toContainText('success');
  await expect(page.getByRole('button', { name: /Completion application 0 ·/ })).toHaveAttribute('aria-pressed', 'true');
  await page.getByLabel('Report status').selectOption('pending');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('25 reports');
  await expect(detail.getByText('Completion application 25', { exact: true })).toBeVisible();
  await page.getByLabel('Report status').selectOption('');
  await page.getByRole('button', { name: 'Apply filters', exact: true }).click();
  await expect(detail.getByText('Completion application 0', { exact: true })).toBeVisible();
  host.cliInput(['--workspace', path, 'report', 'complete'], { request_id: 'newest-completion', report_id: newest.id, outcome: 'inconclusive' });
  await expect(detail.getByText('Completion application 25', { exact: true })).toBeVisible({ timeout: 3000 });
  await expect(detail.getByRole('region', { name: 'Original completion' })).toContainText('inconclusive');
  await expect(page.getByRole('button', { name: /Completion application 25 ·/ })).toHaveAttribute('aria-pressed', 'true');
});


test('pause waits for a real initial baseline and freezes rows while independent CLI activity accumulates', async ({ page, host }) => {
  const path = join(host.root, 'alpha');
  const experience = host.cliInput(['--workspace', path, 'admit'], { title: 'Initial baseline', content: 'Read retained baseline evidence.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).result.experience;
  const selected = host.cli('--workspace', path, 'report', 'selection', experience.id).result;
  const start = (index: number) => host.cliInput(['--workspace', path, 'report', 'start'], {
    request_id: `baseline/${index}`, selection: { source: 'current', experience_id: experience.id, content_id: selected.content_id, statistics_group: selected.statistics_group },
    agent: 'baseline-agent', task: 'imports', session: 'baseline', reason: `Baseline application ${index}`,
  });
  for (let index = 0; index < 26; index++) start(index);
  let release!: () => void;
  let captured!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  const responseCaptured = new Promise<void>(resolve => { captured = resolve; });
  await page.route('**/reports/live?*', async route => {
    const response = await route.fetch();
    captured();
    await held;
    await route.fulfill({ response });
  }, { times: 1 });
  await page.goto(`${host.url}workspace?workspace=alpha&view=reports`);
  await responseCaptured;
  try {
    await expect(page.getByRole('button', { name: 'Pause live updates', exact: true })).toBeDisabled();
    await expect(page.getByText('Reading history; position preserved', { exact: true })).toHaveCount(0);
  } finally { release(); }
  const pause = page.getByRole('button', { name: 'Pause live updates', exact: true });
  await expect(pause).toBeEnabled();
  await pause.click();
  await expect(page.getByRole('status')).toContainText('26 reports');
  await expect(page.getByRole('status')).toContainText('0 new activities');
  const table = page.getByRole('region', { name: 'Agent Reports table' });
  await table.evaluate(element => { element.scrollTop = 120; });
  const position = await table.evaluate(element => element.scrollTop);
  const rows = await table.locator('tbody').innerText();
  start(26);
  await expect(page.getByRole('status')).toContainText('1 new activity', { timeout: 3000 });
  await expect(page.getByRole('status')).toContainText('26 reports');
  expect(await table.locator('tbody').innerText()).toBe(rows);
  expect(await table.evaluate(element => element.scrollTop)).toBe(position);
  await page.getByRole('button', { name: 'Follow latest activity', exact: true }).click();
  await expect(page.getByRole('status')).toContainText('27 reports');
  await expect(page.getByRole('button', { name: /Baseline application 26/ })).toHaveAttribute('aria-pressed', 'true');
  expect(await table.evaluate(element => element.scrollTop)).toBe(0);
});
