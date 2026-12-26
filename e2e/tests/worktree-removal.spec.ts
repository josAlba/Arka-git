import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { REPO_BACKUP } from '../helpers/fixtures';

/** #400: `REMOVAL_SHOTS=<carpeta>` guarda capturas para la PR. */
const SHOTS = process.env.REMOVAL_SHOTS;

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
  // Recorte de la barra de estado (el chip se ve pequeño en la captura completa).
  await page
    .locator('.statusbar')
    .screenshot({ path: path.join(SHOTS, `${name}-footer.png`), scale: 'device' });
}

async function finishRemoval(page: Page, error?: string) {
  await page.evaluate((e) => {
    const api = (window as unknown as { __ARKA_E2E__: { finishRemoval?: (e?: string) => void } })
      .__ARKA_E2E__;
    api.finishRemoval?.(e);
  }, error);
}

/** Abre el wizard del worktree secundario y confirma hasta dejar el borrado en curso. */
async function startRemoval(page: Page) {
  await page.setViewportSize({ width: 1400, height: 900 });
  await gotoProjects(page, { fixtures: { removeWorktreeHold: true } });
  await openMainRepo(page);
  await page.locator('.worktree-switch').click();
  const tab = page.locator('.worktab', { hasText: 'feature/backup' });
  await tab.hover();
  await tab.getByRole('button', { name: 'Eliminar worktree' }).click();
  const wizard = page.locator('.wizard-dialog');
  await wizard.getByRole('button', { name: /Siguiente/ }).click();
  await wizard.getByRole('button', { name: 'Eliminar worktree' }).click();
  await expect(wizard.locator('.worktree-delete-progress')).toContainText('Borrando la carpeta');
  return wizard;
}

test.describe('#400 E2E · Eliminar worktree en segundo plano', () => {
  test('se envía a segundo plano, se reabre desde el footer y termina', async ({ page }) => {
    const wizard = await startRemoval(page);
    const background = wizard.getByRole('button', { name: 'En segundo plano' });
    await expect(background).toBeVisible();
    await shot(page, '1-wizard-borrando');

    await background.click();
    await expect(wizard).toHaveCount(0);
    const chip = page.locator('.statusbar .statusbar-removal');
    await expect(chip).toHaveClass(/running/);
    await expect(chip).toContainText('Eliminando feature/backup');
    await expect(chip.locator('.statusbar-removal-clock')).toHaveText(/^\d\d:\d\d$/);
    await shot(page, '2-footer-borrando');

    await chip.click();
    const detail = page.getByRole('dialog');
    await expect(detail.locator('.worktree-delete-progress')).toContainText('Borrando la carpeta');
    await expect(detail).toContainText(REPO_BACKUP);
    await shot(page, '3-detalle-reabierto');
    await detail.getByRole('button', { name: 'En segundo plano' }).click();

    await finishRemoval(page);
    await expect(chip).toHaveClass(/done/);
    await expect(chip).toContainText('Completado');
    await shot(page, '4-footer-completado');
    await expect(chip).toHaveCount(0, { timeout: 8_000 });
  });

  test('un error de git deja el chip en error con «Ver detalle»', async ({ page }) => {
    const wizard = await startRemoval(page);
    await wizard.getByRole('button', { name: 'En segundo plano' }).click();
    await finishRemoval(page, 'fatal: Permission denied');
    const chip = page.locator('.statusbar .statusbar-removal');
    await expect(chip).toHaveClass(/failed/);
    await expect(chip).toContainText('Ver detalle');
    await shot(page, '5-footer-error');
    await chip.click();
    await expect(page.getByRole('dialog')).toContainText('fatal: Permission denied');
    await shot(page, '6-detalle-error');
    await page.getByRole('dialog').getByRole('button', { name: 'Cerrar' }).click();
    await expect(chip).toHaveCount(0);
  });
});

test('el selector de worktrees muestra la ruta, respeta movimiento reducido y devuelve el foco', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await gotoProjects(page);
  await openMainRepo(page);
  const trigger = page.locator('.worktree-switch');
  await trigger.click();
  const menu = page.locator('.worktree-popover');
  await expect(menu).toHaveCSS('animation-name', 'none');
  await expect(menu.locator('.worktab-path', { hasText: REPO_BACKUP })).toBeVisible();
  await expect(menu.locator('.worktab-tab').first()).toHaveCSS('outline-style', 'none');
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
});

test('F-16.1 · el buscador filtra los worktrees y se maneja con el teclado', async ({ page }) => {
  await gotoProjects(page);
  await openMainRepo(page);
  const trigger = page.locator('.worktree-switch');
  await trigger.click();
  const menu = page.locator('.worktree-popover');
  const search = menu.getByRole('searchbox', { name: 'Buscar worktrees' });
  const rows = menu.locator('.worktab-tab');
  await expect(search).toBeFocused();
  const total = await rows.count();
  expect(total).toBeGreaterThan(1);

  await search.fill('BACKUP');
  await expect(rows).toHaveCount(1);
  await expect(rows.first().locator('strong')).toHaveText('feature/backup');
  await expect(rows.first().locator('strong mark')).toHaveText('backup');
  await shot(page, '7-buscador-worktrees');

  await search.fill('no-existe');
  await expect(rows).toHaveCount(0);
  await expect(menu).toContainText('Ningún resultado para «no-existe»');

  await page.keyboard.press('Escape');
  await expect(search).toHaveValue('');
  await expect(search).toBeFocused();
  await expect(rows).toHaveCount(total);
  await page.keyboard.press('ArrowDown');
  await expect(rows.first()).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await expect(trigger).toBeFocused();

  await trigger.click();
  await search.fill('backup');
  await page.keyboard.press('Enter');
  await expect(menu).toHaveCount(0);
  // El mock responde siempre la misma rama en `vc.status`: se comprueba la fila activa.
  await trigger.click();
  await expect(search).toHaveValue('');
  await expect(menu.locator('.worktab.active strong')).toHaveText('feature/backup');
});
