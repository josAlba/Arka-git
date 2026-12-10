import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { ghStatus } from '../helpers/fixtures';

test.describe('#276 / #278 E2E · Vista GitHub', () => {
  test('con sesión: cabecera común con un solo «Actualizar»', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openRepoTab(page, 'GitHub');

    const view = page.locator('.gh-view');
    await expect(view.locator('.view-header h2')).toHaveText('GitHub');
    await expect(view.getByRole('button', { name: /^Actualizar$/ })).toHaveCount(1);
    await expect(view.getByRole('tab', { name: /Pull requests/ })).toBeVisible();
  });

  test('sin sesión: ni pestañas ni contadores, un único estado vacío', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { ghStatus: { ...ghStatus, authenticated: false, user: null } },
    });
    await openMainRepo(page);
    await openRepoTab(page, 'GitHub');

    const view = page.locator('.gh-view');
    await expect(view.locator('.empty')).toHaveCount(1);
    await expect(view.locator('.empty')).toContainText('Sin sesión de GitHub');
    await expect(view.locator('.empty')).toContainText('gh auth login');
    await expect(view.getByRole('tab')).toHaveCount(0);
    await expect(view.locator('.gh-tab-count')).toHaveCount(0);
    await expect(view.locator('.gh-notif-button')).toHaveCount(0);
    await expect(view.getByRole('button', { name: /^Actualizar$/ })).toHaveCount(1);
  });
});
