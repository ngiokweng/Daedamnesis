import { test, expect } from './fixtures';
import { join } from 'node:path';

for (const theme of ['Ink', 'Graphite']) {
  test(`permanent deletion confirms and preserves referenced evidence in ${theme}`, async ({ page, host }) => {
    const args = ['--workspace', join(host.root, 'alpha')];
    const admit = (title: string) => host.cliInput([...args, 'admit'], { request_id: title, title, content: 'Inspect imports.', applicability: { facets: {}, conditions: [] }, tags: [], review: 'human' }).result.experience;
    const disposable = admit('Disposable method');
    const retained = admit('Retained method');
    const selection = host.cli(...args, 'report', 'selection', retained.id).result;
    host.cliInput([...args, 'report', 'start'], { request_id: 'apply', selection: { source: 'current', experience_id: retained.id, content_id: selection.content_id, statistics_group: selection.statistics_group }, agent: 'agent', task: 'task', session: 'session', reason: 'Inspect imports' });
    await page.goto(`${host.url}workspace?workspace=alpha`);
    await page.getByRole('button', { name: new RegExp(theme) }).click();
    const dialog = page.getByRole('dialog');
    for (const item of [disposable, retained]) {
      await page.getByRole('button', { name: item.title, exact: true }).click();
      await page.getByRole('button', { name: 'Retire' }).click();
      await dialog.getByLabel('Reason').fill('Superseded');
      await dialog.getByRole('button', { name: 'Retire' }).click();
      await expect(page.getByRole('button', { name: item.title })).toHaveCount(0);
    }
    await page.getByLabel('Lifecycle').selectOption('retired');
    const remove = page.getByRole('button', { name: 'Delete permanently' });
    await page.getByRole('button', { name: disposable.title }).click();
    await remove.click();
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(dialog).not.toBeVisible();
    await remove.click();
    await dialog.getByRole('button', { name: 'Delete permanently' }).click();
    await expect(page.getByRole('button', { name: disposable.title })).toHaveCount(0);
    await expect(page.getByRole('heading', { name: retained.title })).toBeVisible();
    await remove.click();
    await dialog.getByRole('button', { name: 'Delete permanently' }).click();
    await expect(dialog.getByRole('alert')).toContainText('Other records');
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    expect(host.cli(...args, 'read', retained.id).result.experience.lifecycle).toBe('retired');
    expect(host.cliInput([...args, 'report', 'list'], {}).result.total).toBe(1);
  });
}
