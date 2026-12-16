import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import type { TauriMockOptions } from '../helpers/tauri-mock';

/** F-44.1: Herramientas → Engram. */
async function openEngram(page: Page, options: TauriMockOptions = {}) {
  await gotoProjects(page, options);
  await openMainRepo(page);
  await openRepoTab(page, /Engram/);
  await expect(page.locator('.engram-view')).toBeVisible();
}

/** F-43: Ajustes → Software de terceros. */
async function openThirdParty(page: Page, options: TauriMockOptions = {}, load = true) {
  if (load) await gotoProjects(page, options);
  await page.getByRole('button', { name: /Ajustes/ }).first().click();
  await page.locator('.settings nav').getByRole('button', { name: /Software de terceros/ }).click();
  await expect(page.locator('.third-party-card')).toHaveCount(3);
}

const shot = async (page: Page, name: string) => {
  await page.waitForTimeout(350);
  await page.screenshot({
    path: path.resolve(process.cwd(), '../docs/images', `${name}.png`),
    animations: 'disabled',
  });
};

test.describe('Engram (F-44.1)', () => {
  test('lista las observaciones del proyecto y muestra el detalle por secciones', async ({ page }) => {
    await openEngram(page);
    await expect(page.locator('.engram-status')).toContainText('3.7.2');
    // Solo las del proyecto del repositorio (5 de 6), la más reciente seleccionada.
    await expect(page.locator('.engram-row')).toHaveCount(5);
    await expect(page.locator('.engram-row.current')).toContainText('Instalar herramientas sin shell');
    const detail = page.locator('.engram-detail');
    await expect(detail.locator('.engram-section-label')).toHaveText(['Qué', 'Por qué', 'Dónde', 'Aprendido']);
    await expect(detail).toContainText('#111');
    await expect(detail).toContainText('architecture/third-party-install');
    await expect(detail).toContainText('2 revisiones');

    await page.locator('.engram-row', { hasText: 'isError' }).click();
    await expect(detail.locator('.engram-detail-title')).toHaveText(/isError/);
  });

  test('busca con Enter y cambia a todos los proyectos', async ({ page }) => {
    await openEngram(page);
    const search = page.locator('.engram-search-input');
    await search.fill('stdin');
    await search.press('Enter');
    await expect(page.locator('.engram-row')).toHaveCount(1);
    await search.fill('');
    await search.press('Enter');
    await page.getByRole('radio', { name: 'Todos los proyectos' }).click();
    await expect(page.locator('.engram-row')).toHaveCount(6);
    await expect(page.locator('.engram-row', { hasText: 'Releases con GitFlow' })).toContainText('otro-proyecto');
  });

  test('sin Engram explica qué es y lleva a Software de terceros', async ({ page }) => {
    await openEngram(page, { fixtures: { engramStatus: { installed: false, running: false } } });
    await expect(page.locator('.engram-view')).toContainText('Engram no está instalado');
    await page.locator('.engram-open-third-party').click();
    await expect(page.locator('.third-party-card')).toHaveCount(3);
  });

  test('instalado pero parado ofrece iniciarlo', async ({ page }) => {
    await openEngram(page, { fixtures: { engramStatus: { installed: true, running: false, version: '3.7.2' } } });
    await expect(page.locator('.engram-start')).toBeVisible();
  });
});

test.describe('Software de terceros (F-43)', () => {
  test('muestra estado, versión y cómo instalar lo que falta', async ({ page }) => {
    await openThirdParty(page);
    const git = page.locator('.third-party-card.git');
    await expect(git.locator('.third-party-status')).toContainText('2.47.1');
    await expect(git.locator('.third-party-method')).toHaveCount(0);
    const engram = page.locator('.third-party-card.engram');
    await expect(engram.locator('.third-party-status')).toContainText('No instalada');
    await expect(engram.locator('.third-party-method.brew .third-party-install-btn')).toBeVisible();
    // `go` no está disponible: solo instrucciones.
    await expect(engram.locator('.third-party-method.go .third-party-install-btn')).toHaveCount(0);
    await expect(engram.locator('.third-party-method.go')).toContainText('go install');
  });

  test('instalar pide confirmación con el comando exacto', async ({ page }) => {
    await openThirdParty(page);
    await page.locator('.third-party-card.engram .third-party-method.brew .third-party-install-btn').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('brew install gentleman-programming/tap/engram');
    await dialog.locator('.third-party-confirm').click();
    await expect(dialog).toHaveCount(0);
    const sent = await page.evaluate(() =>
      (window as unknown as { __ARKA_E2E__: { calls: Array<{ type: string; payload: unknown }> } }).__ARKA_E2E__.calls.filter(
        (c) => c.type === 'system.installThirdPartyTool',
      ),
    );
    expect(sent[0].payload).toEqual({ tool: 'engram', method: 'brew' });
  });
});

/** Capturas para la PR y la documentación: `SCREENSHOTS=1 npx playwright test tests/engram.spec.ts`. */
test.describe('Capturas de Engram y Software de terceros', () => {
  test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');

  test('genera las capturas', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page);
    await openMainRepo(page);
    await page.locator('.viewtabs-more-btn').click();
    await expect(page.locator('.viewtabs-menu').getByRole('menuitemradio', { name: /Engram/ })).toBeVisible();
    await shot(page, 'engram-menu-herramientas');
    await page.locator('.viewtabs-menu').getByRole('menuitemradio', { name: /Engram/ }).click();
    await expect(page.locator('.engram-row.current')).toBeVisible();
    await shot(page, 'engram');
    await openThirdParty(page, {}, false);
    await shot(page, 'software-de-terceros');
    await page.locator('.third-party-card.engram .third-party-method.brew .third-party-install-btn').click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await shot(page, 'software-de-terceros-instalar');
  });
});
