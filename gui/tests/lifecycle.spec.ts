import { test, expect } from './fixtures';
import { join } from 'node:path';

for (const theme of ['Ink', 'Graphite']) {
  test(`reasoned lifecycle maintenance and removal retain readable evidence in ${theme}`, async ({ page, host }) => {
    const args = ['--workspace', join(host.root, 'alpha')];
    const original = host.cliInput([...args, 'admit'], {
      title: 'Import maintenance', content: 'Follow import callers.',
      applicability: { facets: {}, conditions: [] }, tags: [], review: 'human',
    }).result.experience;
    await page.goto(`${host.url}workspace?workspace=alpha`);
    await page.getByRole('button', { name: new RegExp(theme) }).click();
    await page.getByRole('button', { name: 'Import maintenance', exact: true }).click();
    const form = page.getByRole('form', { name: 'Maintain lifecycle' });
    await form.getByRole('radio', { name: 'Deprecated', exact: true }).check();
    await form.getByRole('button', { name: 'Save lifecycle' }).click();
    await expect(form.getByLabel('Reason (required)')).toBeFocused();
    expect(host.cli(...args, 'read', original.id).result.experience.lifecycle).toBe('active');
    await form.getByLabel('Reason (required)').fill('Prefer relocation analysis');
    await page.getByRole('button', { name: theme === 'Ink' ? /Graphite/ : /Ink/ }).click();
    await expect(form.getByLabel('Reason (required)')).toHaveValue('Prefer relocation analysis');
    await form.getByRole('button', { name: 'Save lifecycle' }).click();
    await expect(page.getByRole('definition').filter({ hasText: 'Prefer relocation analysis' })).toBeVisible();
    await form.getByRole('radio', { name: 'Active', exact: true }).check();
    await form.getByLabel('Reason (required)').fill('Applicable with symbols');
    await form.getByRole('button', { name: 'Save lifecycle' }).click();
    await expect(page.getByRole('definition').filter({ hasText: 'Applicable with symbols' })).toBeVisible();
    await form.getByLabel('Reason (required)').fill('Superseded; retain history');
    await form.getByRole('button', { name: 'Remove Experience', exact: true }).click();
    await expect(page.getByRole('definition').filter({ hasText: 'Superseded; retain history' })).toBeVisible();
    await page.reload();
    await page.getByLabel('Lifecycle', { exact: true }).selectOption('retired');
    await page.getByRole('button', { name: 'Apply filters' }).click();
    await page.getByRole('button', { name: 'Import maintenance', exact: true }).click();
    await expect(page.getByText('Follow import callers.', { exact: true }).filter({ visible: true })).toBeVisible();
    await page.getByText('Maintenance reasons (3)', { exact: true }).click();
    await expect(page.getByText('Prefer relocation analysis', { exact: true })).toBeVisible();
    const current = host.cli(...args, 'read', original.id).result;
    host.cliInput([...args, 'lifecycle'], { request_id: 'external-reactivate', experience_id: original.id, expected_state: current.state_token, target: 'active', revision: { reason: 'External review', summary: 'Restore recommendation', triggering_feedback: null } });
    await form.getByRole('radio', { name: 'Deprecated', exact: true }).check();
    await form.getByLabel('Reason (required)').fill('Stale proposed lifecycle');
    await form.getByRole('button', { name: 'Save lifecycle' }).click();
    await expect(form.getByRole('alert')).toContainText('state changed');
    expect(host.cli(...args, 'read', original.id).result.experience.lifecycle).toBe('active');
    await form.getByRole('button', { name: 'Reload current Experience' }).click();
    await expect(page.getByRole('definition').filter({ hasText: 'External review' })).toBeVisible();
    await expect(form.getByLabel('Reason (required)')).toHaveValue('Stale proposed lifecycle');
  });
}
