import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { settings } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
      ).__ARKA_E2E__.calls.filter((call) => call.type === t),
    type,
  );
}

/** Simula que la ventana de Arka está (o no) en primer plano. */
async function setFocused(page: Page, focused: boolean) {
  await page.addInitScript((value) => {
    Document.prototype.hasFocus = () => value;
  }, focused);
}

const fetchFails = {
  reject: { 'vc.fetch': { code: 'git.network', message: 'No se pudo conectar con origin' } },
};

async function failFetch(page: Page) {
  await openMainRepo(page);
  await page.locator('.toolbar .tool', { hasText: 'Fetch' }).first().click();
  await expect.poll(async () => (await calls(page, 'vc.fetch')).length).toBe(1);
}

test.describe('F-28 E2E · Notificaciones del sistema', () => {
  test('sin foco, un fetch fallido envía una notificación', async ({ page }) => {
    await setFocused(page, false);
    await gotoProjects(page, fetchFails);
    await failFetch(page);
    await expect
      .poll(async () => (await calls(page, 'shell.notify')).map((c) => c.payload))
      .toEqual([{ title: 'Fetch ha fallado', body: 'No se pudo conectar con origin' }]);
  });

  test('con la ventana delante solo se ve el toast', async ({ page }) => {
    await setFocused(page, true);
    await gotoProjects(page, fetchFails);
    await failFetch(page);
    await expect(page.locator('.toast')).toContainText('Fetch ha fallado');
    expect(await calls(page, 'shell.notify')).toEqual([]);
  });

  test('desactivadas en Ajustes no se envían', async ({ page }) => {
    await setFocused(page, false);
    await gotoProjects(page, {
      ...fetchFails,
      fixtures: { settings: { ...settings, notificationsEnabled: false } as typeof settings },
    });
    await failFetch(page);
    await expect(page.locator('.toast')).toContainText('Fetch ha fallado');
    expect(await calls(page, 'shell.notify')).toEqual([]);
  });

  test('el ajuste viene activado y se guarda al desactivarlo', async ({ page }) => {
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();
    const toggle = page.getByLabel('Notificaciones del sistema');
    await expect(toggle).toBeChecked();
    await toggle.uncheck();
    await expect
      .poll(async () =>
        (await calls(page, 'settings.update')).map((c) => (c.payload.patch as Record<string, unknown>)?.notificationsEnabled),
      )
      .toContain(false);
  });
});
