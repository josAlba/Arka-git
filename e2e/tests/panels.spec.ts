import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, repoPath } from '../helpers/app';
import { installTauriMock } from '../helpers/tauri-mock';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

const calls = (page: Page) =>
  page.evaluate(
    () =>
      (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls,
  );

/** El punto central del elemento lo ocupa él mismo (no está recortado ni tapado). */
const hitsItself = (page: Page, selector: string) =>
  page.evaluate((sel) => {
    const el = document.querySelector(sel);
    if (!el) return false;
    const r = el.getBoundingClientRect();
    const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return !!hit && (hit === el || el.contains(hit));
  }, selector);

test.describe('Historial y paneles', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
  });

  test('el menú «Columnas» se abre por completo y aplica los cambios', async ({ page }) => {
    const button = page.locator('button[aria-controls="history-columns"]');
    await button.click();
    await expect(button).toHaveAttribute('aria-expanded', 'true');
    const menu = page.locator('#history-columns');
    await expect(menu).toBeVisible();
    // Antes la barra de la leyenda lo recortaba: estaba en el DOM pero no se veía.
    expect(await hitsItself(page, '#history-columns label:last-of-type')).toBe(true);

    await menu.getByLabel('Hash').uncheck();
    await expect(page.locator('.graph-col-label', { hasText: /^Hash$/i })).toHaveCount(0);
    await menu.getByLabel('Hash').check();
  });

  test('la barra lateral se pliega y se abre desde el botón de su borde', async ({ page }) => {
    const repo = page.locator('.repo');
    const toggle = page.locator('.sidebar-edge-toggle');
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    expect(await hitsItself(page, '.sidebar-edge-toggle')).toBe(true);

    await toggle.click();
    await expect(repo).toHaveClass(/sidebar-hidden/);
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    expect(await hitsItself(page, '.sidebar-edge-toggle')).toBe(true);

    await toggle.click();
    await expect(repo).not.toHaveClass(/sidebar-hidden/);
  });

  test('el asistente se redimensiona y su pie no se corta', async ({ page }) => {
    await page.keyboard.press('Control+I');
    const panel = page.locator('.assistant-panel');
    await expect(panel).toBeVisible();

    const splitter = page.locator('.assistant-splitter');
    await expect(splitter).toHaveAttribute('aria-valuenow', '380');
    const before = (await panel.boundingBox())!.width;
    await splitter.focus();
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');
    await expect(splitter).toHaveAttribute('aria-valuenow', '412');
    await expect.poll(async () => (await panel.boundingBox())!.width).toBeGreaterThan(before);

    // Arrastrar hacia la derecha lo estrecha hasta el mínimo.
    const box = (await splitter.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + 200);
    await page.mouse.down();
    await page.mouse.move(box.x + 250, box.y + 200, { steps: 8 });
    await page.mouse.up();
    await expect(splitter).toHaveAttribute('aria-valuenow', '300');

    // Con el panel al mínimo, todos los botones del pie siguen dentro del panel.
    const panelBox = (await panel.boundingBox())!;
    for (const b of await panel.locator('.assistant-actions > *').all()) {
      const r = await b.boundingBox();
      if (!r) continue;
      expect(r.x + r.width).toBeLessThanOrEqual(panelBox.x + panelBox.width + 1);
    }

    // El ancho se recuerda.
    expect(
      await page.evaluate(() => localStorage.getItem('arka.panel.assistant.width')),
    ).toBe('300');
  });

  test('el asistente se abre en una ventana aparte', async ({ page }) => {
    await page.keyboard.press('Control+I');
    await page.getByRole('button', { name: 'Abrir en una ventana aparte' }).click();
    await expect(page.locator('.assistant-panel')).toBeHidden();
    const open = (await calls(page)).filter((c) => c.type === 'shell.openAssistantWindow');
    expect(open).toHaveLength(1);
    expect(open[0].payload.repo).toBe(repoPath());
  });
});

test('la ventana aparte solo muestra el asistente del repositorio', async ({ page }) => {
  await installTauriMock(page);
  await page.goto(`/?assistant=${encodeURIComponent(repoPath())}`);
  const panel = page.locator('.detached-assistant .assistant-panel');
  await expect(panel).toBeVisible();
  await expect(panel.locator('.assistant-head-sub')).toHaveText('arka-git');
  await expect(page.locator('.projects')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Abrir en una ventana aparte' })).toHaveCount(0);
});
