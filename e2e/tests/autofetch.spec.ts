import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { fixtures, settings as defaultSettings } from '../helpers/fixtures';
import type { TauriMockOptions } from '../helpers/tauri-mock';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> | undefined };

const MINUTE = 60_000;
/** El temporizador comprueba cada 15 s si toca un fetch. */
const CHECK = 15_000;

async function fetchCalls(page: Page): Promise<E2ECall[]> {
  return page.evaluate(() =>
    (
      window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
    ).__ARKA_E2E__.calls.filter((c) => c.type === 'vc.fetch'),
  );
}

async function openRepoWithClock(page: Page, options: TauriMockOptions = {}) {
  await page.clock.install();
  await gotoProjects(page, options);
  await openMainRepo(page);
}

/**
 * F-08.1: fetch automático del repositorio abierto. Todo el tiempo lo controla el reloj de
 * Playwright: avanzar el intervalo provoca un `vc.fetch` desatendido; con 0 no hay ninguno.
 */
test.describe('F-08.1 E2E · Fetch automático', () => {
  test('el ajuste aparece en Ajustes con 5 min por defecto y se puede desactivar', async ({
    page,
  }) => {
    // Los ajustes del fixture no traen el campo: el valor por defecto llega desde serde.
    expect('autoFetchMinutes' in defaultSettings).toBe(false);
    await gotoProjects(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();
    const select = page.getByLabel('Traer automáticamente');
    await expect(select).toHaveValue('5');
    await expect(select.locator('option')).toHaveText([
      'Desactivado',
      'Cada 1 min',
      'Cada 5 min',
      'Cada 10 min',
      'Cada 15 min',
      'Cada 30 min',
      'Cada 60 min',
    ]);
    await select.selectOption('0');
    await expect
      .poll(() =>
        page.evaluate(() =>
          (
            window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
          ).__ARKA_E2E__.calls.some(
            (c) => c.type === 'settings.update' && c.payload?.patch !== undefined &&
              (c.payload.patch as Record<string, unknown>).autoFetchMinutes === 0,
          ),
        ),
      )
      .toBe(true);
  });

  test('a los 5 minutos lanza un fetch desatendido y muestra el aviso de commits por traer', async ({
    page,
  }) => {
    await openRepoWithClock(page, {
      fixtures: {
        status: { ...fixtures.status, behind: 3, upstream: 'origin/develop' },
      },
    });

    await page.clock.runFor(4 * MINUTE);
    expect(await fetchCalls(page)).toEqual([]);

    await page.clock.runFor(MINUTE + CHECK);
    await expect.poll(async () => (await fetchCalls(page)).length).toBe(1);
    const [call] = await fetchCalls(page);
    expect(call.command).toBe('dispatch');
    expect(call.payload).toMatchObject({ unattended: true });

    const status = page.locator('.autofetch-status');
    await expect(status).toContainText('Traído ');
    await expect(status).toHaveAttribute('title', 'Trae cambios automáticamente cada 5 min');
    await expect(page.locator('.autofetch-incoming')).toHaveText('↓3 en origin/develop');
    // Sin toasts por un fetch automático.
    await expect(page.locator('.toast')).toHaveCount(0);

    // El siguiente llega 5 minutos después del anterior, no antes.
    await page.clock.runFor(4 * MINUTE);
    expect((await fetchCalls(page)).length).toBe(1);
    await page.clock.runFor(MINUTE + CHECK);
    await expect.poll(async () => (await fetchCalls(page)).length).toBe(2);
  });

  test('un fallo deja un aviso discreto con el error en el tooltip, sin toasts', async ({
    page,
  }) => {
    await openRepoWithClock(page, {
      reject: {
        'vc.fetch': { code: 'git.auth-failed', message: 'Error de autenticación con el remoto' },
      },
    });
    await page.clock.runFor(5 * MINUTE + CHECK);
    await expect.poll(async () => (await fetchCalls(page)).length).toBe(1);
    const status = page.locator('.autofetch-status');
    await expect(status).toHaveClass(/error/);
    await expect(status).toHaveAttribute(
      'title',
      'No se pudieron traer los cambios automáticamente: Error de autenticación con el remoto',
    );
    await expect(page.locator('.toast')).toHaveCount(0);
  });

  test('con 0 (desactivado) no hay ningún fetch', async ({ page }) => {
    await openRepoWithClock(page, {
      fixtures: {
        settings: { ...defaultSettings, autoFetchMinutes: 0 } as typeof defaultSettings,
      },
    });
    await page.clock.runFor(20 * MINUTE);
    expect(await fetchCalls(page)).toEqual([]);
    await expect(page.locator('.autofetch-status')).toHaveAttribute(
      'title',
      'Traer automáticamente está desactivado',
    );
  });
});
