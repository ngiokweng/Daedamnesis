import { test, expect } from './fixtures';
import { join } from 'node:path';

test('workspace search filters by name and path', async ({ page, host }) => {
  const path = join(host.root, 'archive');
  host.cli('--workspace', path, 'init');
  host.cli('workspace', 'add', 'samples', path);
  await page.goto(host.url);
  const search = page.getByRole('searchbox', { name: 'Search workspaces' });
  await search.fill('ARCHIVE');
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('link', { name: 'Open samples' })).toBeVisible();
  await search.fill('missing');
  await page.getByRole('button', { name: 'Clear search' }).click();
  await expect(page.getByRole('article')).toHaveCount(3);
  await search.fill('alp');
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('link', { name: 'Open alpha' })).toBeVisible();
});

test('narrow layouts keep Experience details and report summaries reachable', async ({ page, host }) => {
  const title = 'Inspect recorded imports';
  const args = ['--workspace', join(host.root, 'alpha')];
  host.cliInput([...args, 'admit'], {
    title, content: 'Review the selected file.', applicability: { facets: {}, conditions: [] }, tags: ['imports'], review: 'human',
  });
  await page.setViewportSize({ width: 375, height: 760 });
  await page.goto(host.url);
  const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
  await page.getByRole('link', { name: 'Open alpha' }).waitFor();
  expect(await fits()).toBe(true);
  await page.getByRole('link', { name: 'Open alpha' }).click();
  const record = page.getByRole('button', { name: title });
  await record.click();
  const details = page.getByRole('complementary', { name: 'Experience details' });
  await expect(details.getByRole('heading', { name: title })).toBeInViewport();
  await expect.poll(async () => (await details.boundingBox())?.y).toBeLessThan(150);
  expect(await fits()).toBe(true);
  await details.getByRole('button', { name: 'Back to list' }).click();
  await expect(record).toBeFocused();
  await expect(details.getByText('No AI uses yet')).toBeVisible();
  await page.getByRole('link', { name: 'AI usage' }).click();
  await expect(page.getByRole('status')).toContainText('0 reports');
  expect(await fits()).toBe(true);
});

test('filter menus support dismissal and direct pointer and keyboard selection', async ({ page, host }) => {
  await page.goto(`${host.url}workspace?workspace=alpha`);
  const field = page.getByRole('combobox', { name: 'Lifecycle' });
  await field.focus();
  await page.keyboard.press('Space');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Escape');
  await expect(field).toHaveValue('active');
  await field.click();
  await page.getByRole('option', { name: 'Retired' }).click();
  await expect(field).toHaveValue('retired');
  await page.getByRole('button', { name: /Graphite/ }).click();
  await field.focus();
  await page.keyboard.press('Space');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  await expect(field).toHaveValue('deprecated');
  await expect(page.getByRole('button', { name: 'Apply filters' })).toHaveCount(0);
});
