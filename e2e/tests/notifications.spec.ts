import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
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
    await page.getByRole('tab', { name: 'GitHub', exact: true }).click();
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
