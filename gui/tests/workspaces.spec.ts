import { test, expect } from './fixtures';
import { renameSync } from 'node:fs';
import { join } from 'node:path';

test('two windows independently open real workspaces and preserve the CLI saved selection', async ({ page, context, host }) => {
  const other = await context.newPage();
  await page.goto(host.url);
  await other.goto(host.url);
  await expect(page.getByRole('heading', { name: 'Choose a workspace' })).toBeVisible();
  await page.getByRole('link', { name: 'Open alpha' }).click();
  await other.getByRole('link', { name: 'Open beta' }).click();
  await expect(page.getByRole('heading', { name: 'alpha', exact: true })).toBeVisible();
  await expect(other.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'alpha', exact: true })).toBeVisible();
  await expect(other.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});

test('Ink and Graphite preserve chooser disclosures and workspace reading state', async ({ page, host }) => {
  await page.goto(host.url);
  await page.getByText('Register a workspace with the CLI', { exact: true }).click();
  await page.getByRole('button', { name: 'B · Graphite' }).click();
  await expect(page.getByRole('button', { name: 'B · Graphite' })).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme)).toBe('dark');
  await expect(page.locator('details')).toHaveAttribute('open', '');
  await page.getByRole('link', { name: 'Open beta' }).click();
  await page.setViewportSize({ width: 1000, height: 500 });
  await page.getByRole('button', { name: 'CLI access', exact: true }).click();
  await page.getByText('Connection details', { exact: true }).click();
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  const readingPosition = await page.evaluate(() => window.scrollY);
  expect(readingPosition).toBeGreaterThan(0);
  await page.getByRole('button', { name: 'A · Ink' }).click();
  await expect(page.getByRole('button', { name: 'CLI access', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('details')).toHaveAttribute('open', '');
  await expect(page.getByRole('heading', { name: 'beta', exact: true })).toBeAttached();
  expect(await page.evaluate(() => window.scrollY)).toBe(readingPosition);
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme)).toBe('light');
  await page.getByRole('button', { name: 'B · Graphite' }).click();
  await expect(page.getByRole('button', { name: 'CLI access', exact: true })).toHaveAttribute('aria-pressed', 'true');
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});

test('an unavailable registration reports its core error and lets the user choose another workspace by keyboard', async ({ page, host }) => {
  await page.goto(host.url);
  await expect(page.getByRole('link', { name: 'Open alpha' })).toBeVisible();
  renameSync(join(host.root, 'alpha'), join(host.root, 'moved-alpha'));
  await page.getByRole('link', { name: 'Open alpha' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toContainText('initialize it with ddm --workspace PATH init');
  await expect(page.getByText('Workspace ready', { exact: true })).toHaveCount(0);
  await page.getByRole('link', { name: 'Choose another workspace' }).click();
  await page.getByRole('link', { name: 'Open beta' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  await expect(page.getByText('Workspace ready', { exact: true })).toBeVisible();
  expect(host.cli('workspace', 'list').result.current).toBe('alpha');
});
