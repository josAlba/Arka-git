import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { ghNotifications } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: unknown };

test.describe('F-13.1 E2E · Centro de notificaciones GitHub', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
  });

  test('muestra el badge, filtra y marca notificaciones como leídas', async ({
    page,
  }) => {
    await openRepoTab(page, 'GitHub');
    await expect(page.locator('.gh-view')).toBeVisible();

    const bell = page.getByRole('tab', { name: /Notificaciones/ });
    await expect(bell).toContainText('1');
    await bell.click();

    await expect(page.locator('.gh-notification')).toHaveCount(
      ghNotifications.length,
    );
    await expect(page.locator('.gh-notification.unread')).toHaveCount(1);
    await expect(page.locator('.gh-notification').first()).toContainText(
      'Arregla el login',
    );
    await expect(page.locator('.gh-notification').first()).toContainText(
      'ana-e2e/arka-git',
    );

    await page
      .getByRole('button', { name: 'Marcar «Arregla el login» como leída' })
      .click();
    await expect
      .poll(async () => {
        const calls = await page.evaluate(
          () =>
            (
              window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
            ).__ARKA_E2E__.calls,
        );
        return calls.some((call) => call.type === 'gh.markNotificationRead');
      })
      .toBe(true);

    await page.getByRole('button', { name: 'No leídas' }).click();
    await expect(page.locator('.gh-notification')).toHaveCount(1);

    await page.getByRole('button', { name: /Marcar todas/ }).click();
    await expect
      .poll(async () => {
        const calls = await page.evaluate(
          () =>
            (
              window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
            ).__ARKA_E2E__.calls,
        );
        return calls.some(
          (call) => call.type === 'gh.markAllNotificationsRead',
        );
      })
      .toBe(true);
  });
});

test('la campana se cierra fuera y con Escape sin bloquear la siguiente acción', async ({ page }) => {
  await gotoProjects(page);
  const actions = page.locator('.topbar-actions');
  const bell = actions.getByRole('button', { name: 'Notificaciones', exact: true });
  const popup = actions.getByRole('dialog', { name: 'Notificaciones' });
  const settings = actions.getByRole('button', { name: 'Ajustes', exact: true });
  for (const width of [1280, 600]) {
    await page.setViewportSize({ width, height: 700 });
    for (const btn of [actions.getByRole('button', { name: 'Terminal', exact: true }), bell, settings]) {
      const box = (await btn.boundingBox())!;
      expect(box.width).toBe(32);
      expect(box.height).toBe(32);
      const icon = (await btn.locator('svg').first().boundingBox())!;
      expect(Math.abs(icon.y + icon.height / 2 - box.y - box.height / 2)).toBeLessThan(1);
    }
    await bell.click();
    await expect(bell).toHaveAttribute('aria-expanded', 'true');
    await popup.locator('.popover-head').click();
    await expect(popup).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(popup).toBeHidden();
    await expect(bell).toBeFocused();
    await bell.click();
    await page.locator('.statusbar').click();
    await expect(popup).toBeHidden();
    await expect(bell).toHaveAttribute('aria-expanded', 'false');
  }
  await bell.click();
  await settings.click();
  await expect(popup).toBeHidden();
  await expect(settings).toHaveClass(/active/);
});
