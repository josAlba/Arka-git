import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo, repoPath } from '../helpers/app';
import { settings as defaultSettings } from '../helpers/fixtures';
import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

/**
 * F-42 (#258): Arka en segundo plano y restauración del estado.
 *
 * La bandeja, el botón de cerrar de la ventana, la instancia única y la geometría viven en el
 * shell de Tauri y no se pueden probar en Playwright: aquí se prueba el ajuste de General y que,
 * tras recargar (equivale a relanzar la app), vuelven las pestañas, la vista, el asistente, los
 * paneles y las terminales.
 */

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
const SHOTS = process.env.BACKGROUND_SHOTS;

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

async function calls(page: Page): Promise<E2ECall[]> {
  return page.evaluate(
    () => (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls,
  );
}

async function expectNoSeriousViolations(page: Page, scope: string) {
  for (const theme of ['dark', 'light']) {
    await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
    const results = await new AxeBuilder({ page }).include(scope).withTags(WCAG_AA).analyze();
    const serious = results.violations
      .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
      .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
    expect(serious).toEqual([]);
  }
}

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
}

async function gotoGeneral(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await expect(page.getByRole('heading', { name: 'General' })).toBeVisible();
}

test.describe('F-42 E2E · Al cerrar la ventana', () => {
  test('f_42_1 el ajuste de General guarda «Salir» y vuelve a «segundo plano»', async ({ page }) => {
    await gotoGeneral(page, { fixtures: { settings: { ...defaultSettings } } });
    const select = page.getByLabel('Al cerrar la ventana');
    await expect(select).toHaveValue('background');
    await expect(page.locator('.close-behavior-no-tray')).toHaveCount(0);

    await select.selectOption('quit');
    await expect
      .poll(async () =>
        (await calls(page))
          .filter((c) => c.type === 'settings.update')
          .map((c) => (c.payload.patch as Record<string, unknown>).closeBehavior),
      )
      .toContain('quit');
    await expect(page.getByLabel('Al cerrar la ventana')).toHaveValue('quit');

    await page.getByLabel('Al cerrar la ventana').selectOption('background');
    await expect(page.getByLabel('Al cerrar la ventana')).toHaveValue('background');
  });

  test('f_42_2 sin bandeja avisa una vez y lo explica en el ajuste', async ({ page }) => {
    await gotoGeneral(page, {
      fixtures: {
        settings: { ...defaultSettings },
        backgroundInfo: { trayAvailable: false, warnNoTray: true },
      },
    });
    await expect(page.locator('.toast', { hasText: 'Sin bandeja del sistema' })).toBeVisible();
    await expect(page.locator('.close-behavior-no-tray')).toContainText(
      'Este sistema no tiene bandeja',
    );
    await page.getByLabel('Al cerrar la ventana').selectOption('quit');
    await expect(page.locator('.close-behavior-no-tray')).toHaveCount(0);
  });

  test('f_42_1 axe del ajuste en los dos temas', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoGeneral(page, {
      fixtures: {
        settings: { ...defaultSettings },
        backgroundInfo: { trayAvailable: false, warnNoTray: false },
      },
    });
    const field = page.locator('.field', { has: page.locator('.close-behavior-select') });
    await expect(field).toBeVisible();
    await field.scrollIntoViewIfNeeded();
    await shot(page, 'ajuste-oscuro');
    await expectNoSeriousViolations(page, '.field:has(.close-behavior-select)');
    await expectNoSeriousViolations(page, '.close-behavior-no-tray');
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await shot(page, 'ajuste-claro');
  });
});

test.describe('F-42 E2E · Restaurar el estado al relanzar', () => {
  test('f_42_5 tras recargar vuelven pestaña, vista, asistente, paneles y terminales', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    // Vista «Cambios», asistente abierto, terminal abierta y panel de detalle oculto.
    await page.keyboard.press('Control+2');
    await expect(page.locator('.changes')).toBeVisible();
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
    await page.locator('.tool', { hasText: 'Terminal' }).first().click();
    await expect(page.locator('.terminal-tab')).toHaveCount(1);

    const saved = await page.evaluate(() => localStorage.getItem('arka.session'));
    expect(JSON.parse(saved ?? '{}')).toMatchObject({
      version: 1,
      active: { kind: 'repo', path: repoPath() },
      repos: {
        [repoPath()]: {
          view: 'changes',
          assistantOpen: true,
          terminalPanelOpen: true,
          terminals: [{ cwd: repoPath() }],
        },
      },
    });

    // «Relanzar»: el mock se reinstala y el estado sale de localStorage.
    await page.reload();
    await expect(
      page.locator('.titlebar-tabs .tab-main', { hasText: 'arka-git' }),
    ).toHaveAttribute('aria-current', 'page');
    await expect(page.locator('.changes')).toBeVisible();
    await expect(page.locator('.assistant-panel')).toBeVisible();
    await expect(page.locator('#terminal-panel')).toHaveClass(/open/);
    await expect(page.locator('.terminal-tab')).toHaveCount(1);
    await expect(page.locator('.toast', { hasText: 'Terminales reabiertas: 1' })).toBeVisible();
    const reopened = (await calls(page)).filter((c) => c.command === 'terminal_open');
    expect(reopened).toHaveLength(1);
    await shot(page, 'restaurado');
  });

  test('f_42_5 datos corruptos no rompen el arranque', async ({ page }) => {
    await installTauriMock(page);
    await page.addInitScript(() => {
      localStorage.setItem('arka.session', '{esto no es json');
    });
    await page.goto('/');
    await expect(page.locator('.home')).toBeVisible();
  });
});
