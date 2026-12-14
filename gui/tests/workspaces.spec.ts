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

test('Ink and Graphite preserve workspace search', async ({ page, host }) => {
  await page.goto(host.url);
  await page.getByRole('searchbox').fill('beta');
  await page.getByRole('button', { name: 'B · Graphite' }).click();
  await expect(page.getByRole('button', { name: 'B · Graphite' })).toHaveAttribute('aria-pressed', 'true');
  expect(await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme)).toBe('dark');
  await expect(page.getByRole('searchbox')).toHaveValue('beta');
  await expect(page.getByRole('link', { name: 'Open beta' })).toBeVisible();
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});

test('an unavailable registration reports its core error and lets the user choose another workspace by keyboard', async ({ page, host }) => {
  await page.goto(host.url);
  await expect(page.getByRole('link', { name: 'Open alpha' })).toBeVisible();
  renameSync(join(host.root, 'alpha'), join(host.root, 'moved-alpha'));
  await page.getByRole('link', { name: 'Open alpha' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toContainText('initialize it with ddm --workspace PATH init');
  await expect(page.getByRole('button', { name: 'New Experience' })).toHaveCount(0);
  await page.getByRole('link', { name: 'Choose another workspace' }).click();
  await page.getByRole('link', { name: 'Open beta' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'beta', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'New Experience' })).toBeVisible();
  expect(host.cli('workspace', 'list').result.current).toBe('alpha');
});


test('a rebound registration never retargets an already selected window or its unsaved admission', async ({ page, context, host }) => {
  await page.goto(host.url);
  await page.getByRole('link', { name: 'Open alpha', exact: true }).click();
  await expect(page.getByRole('button', { name: 'New Experience' })).toBeVisible();
  await page.getByRole('button', { name: 'New Experience', exact: true }).click();
  const form = page.getByRole('form', { name: 'New Experience', exact: true });
  await form.getByLabel('Title').fill('Unsaved original method');
  await form.getByLabel('Markdown body').fill('Belongs only in the original workspace.');
  await form.getByLabel('I reviewed the original analysis').check();
  const originalUrl = page.url();
  const other = await context.newPage();
  await other.goto(host.url);
  await other.getByRole('button', { name: 'Remove registration alpha', exact: true }).click();
  await other.getByRole('button', { name: 'Confirm removal alpha', exact: true }).click();
  await other.getByRole('button', { name: 'Initialize new workspace', exact: true }).click();
  await other.getByLabel('Registry name (required)').fill('alpha');
  await other.getByLabel('Absolute directory path (required)').fill(join(host.root, 'replacement-\u77e5\u8b58'));
  await other.getByRole('button', { name: 'Initialize and open', exact: true }).click();
  await expect(other.getByRole('button', { name: 'New Experience' })).toBeVisible();
  await form.getByRole('button', { name: 'Save Experience', exact: true }).click();
  await expect(form.getByRole('alert')).toContainText('registration changed');
  await expect(form.getByLabel('Title')).toHaveValue('Unsaved original method');
  expect(host.cli('--workspace', join(host.root, 'replacement-\u77e5\u8b58'), 'export').experiences).toEqual([]);
  expect(host.cli('--workspace', join(host.root, 'alpha'), 'export').experiences).toEqual([]);
  await page.getByRole('link', { name: 'AI usage', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('registration changed');
  await page.reload();
  await expect(page.getByRole('alert')).toContainText('registration changed');
  await page.goto(originalUrl);
  await expect(page.getByRole('alert')).toContainText('registration changed');
  await page.getByRole('link', { name: 'Choose another workspace', exact: true }).click();
  await page.getByRole('link', { name: 'Open alpha', exact: true }).click();
  await expect(page.getByRole('button', { name: 'New Experience' })).toBeVisible();
  expect(new URL(page.url()).searchParams.get('path')).toBe(new URL(other.url()).searchParams.get('path'));
  expect(host.cli('workspace', 'current').result.current).toBe('alpha');
});
