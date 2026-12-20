import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { REPO, largeFiles, lfsStatus, submodules } from '../helpers/fixtures';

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

async function openDeps(page: Page, fixtures?: Record<string, unknown>) {
  await gotoProjects(page, fixtures ? { fixtures } : undefined);
  await openMainRepo(page);
  await openRepoTab(page, 'Dependencias');
  await expect(page.locator('.deps-view')).toBeVisible();
}

test.describe('F-26 E2E · Dependencias (#229)', () => {
  test('métricas, estructura del repositorio y estado por submódulo', async ({ page }) => {
    await openDeps(page, {
      submodules: submodules.map((s, i) => (i === 0 ? { ...s, dirty: true } : s)),
    });

    await expect(page.locator('.deps-count')).toHaveText(String(submodules.length));
    // Solo el anidado está al día: vendor/lib tiene cambios locales y docs/theme sin inicializar.
    await expect(page.locator('.deps-sync')).toHaveText(`1 / ${submodules.length}`);
    await expect(page.locator('.deps-updates')).toHaveText('1 actualización disponible');
    await expect(page.locator('.deps-lfs-size')).toHaveText('57 MB');

    const graph = page.locator('.deps-graph');
    await expect(graph.locator('.deps-root')).toBeVisible();
    await expect(graph.locator('.deps-level-0 > .deps-node')).toHaveCount(2);
    // El anidado cuelga de su padre con la ruta relativa.
    await expect(graph.locator('.deps-node .deps-node')).toContainText('deps/core');

    const lib = page.locator('.submodule-row[aria-label="vendor/lib"]');
    // #278: un único chip por submódulo; los cambios locales mandan sobre «↓2».
    await expect(lib.locator('.submodule-state')).toHaveCount(1);
    await expect(lib.locator('.submodule-state.submodule-dirty')).toHaveText('Cambios locales');
    await expect(lib.locator('.deps-dot')).toHaveClass(/warn/);
    await expect(lib.getByRole('button', { name: 'Abrir el submódulo como repositorio' })).toBeEnabled();
  });

  test('«Ver 2 commits nuevos» compara versiones del submódulo', async ({ page }) => {
    await openDeps(page);
    await page
      .locator('.submodule-row[aria-label="vendor/lib"]')
      .getByRole('button', { name: 'Ver 2 commits nuevos' })
      .click();
    await expect(page.getByRole('dialog', { name: 'Actualizar vendor/lib al remoto' })).toBeVisible();
  });

  test('el menú «Más acciones» se cierra con Escape', async ({ page }) => {
    await openDeps(page);
    const row = page.locator('.submodule-row[aria-label="vendor/lib"]');
    await row.getByRole('button', { name: 'Más acciones' }).click();
    const menu = row.getByRole('menu');
    await expect(menu.getByRole('menuitem')).toHaveCount(4);
    await menu.getByRole('menuitem').first().focus();
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);
  });

  test('la barra de LFS se desglosa por tipo de archivo', async ({ page }) => {
    await openDeps(page);
    await expect(page.locator('.lfs-bar .lfs-seg')).toHaveCount(lfsStatus.breakdown.length);
    await expect(page.locator('.lfs-legend li')).toHaveText([/Vídeo y audio/, /Imágenes/]);
  });

  test('se oculta sin submódulos ni Git LFS', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        submodules: [],
        lfsStatus: {
          usesLfs: false,
          installed: true,
          version: null,
          patterns: [],
          files: [],
          totalBytes: 0,
          breakdown: [],
        },
      },
    });
    await openMainRepo(page);
    await expect(page.locator('.viewtabs').getByRole('tab', { name: 'Dependencias' })).toHaveCount(0);
    await page.locator('.viewtabs-more-btn').click();
    const menu = page.locator('.viewtabs-menu');
    await expect(menu).toBeVisible();
    await expect(menu.getByRole('menuitemradio', { name: 'Dependencias' })).toHaveCount(0);
  });

  test('solo con Git LFS sigue visible y su estado vacío permite añadir submódulo', async ({ page }) => {
    await openDeps(page, { submodules: [] });
    await expect(page.locator('.deps-empty .deps-illustration')).toBeVisible();
    await page.locator('.deps-empty-add').click();
    await expect(page.getByRole('dialog', { name: 'Añadir un submódulo' })).toBeVisible();
    await page.getByRole('dialog').getByRole('button', { name: 'Cancelar' }).click();
  });

  test('solo con submódulos sigue visible y permite configurar LFS', async ({ page }) => {
    await openDeps(page, {
      lfsStatus: {
        usesLfs: false,
        installed: true,
        version: null,
        patterns: [],
        files: [],
        totalBytes: 0,
        breakdown: [],
      },
    });
    await expect(page.locator('.deps-lfs-empty')).toBeVisible();
    await page.locator('.deps-lfs-empty .lfs-configure').click();
    const wizard = page.getByRole('dialog', { name: 'Configurar Git LFS' });
    await expect(wizard.getByRole('switch', { name: 'Activar Git LFS en este repositorio' })).toBeChecked();
    await wizard.getByRole('button', { name: '*.psd' }).click();
    await wizard.getByRole('textbox', { name: 'Patrón' }).fill('*.blend');
    await wizard.getByRole('textbox', { name: 'Patrón' }).press('Enter');
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard.locator('.cmd-preview')).toHaveText([
      'git lfs install --local',
      'git lfs track "*.psd"',
      'git lfs track "*.blend"',
    ]);
    await expect(wizard).toContainText('No se hace commit');
    await wizard.getByRole('button', { name: 'Aplicar' }).click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.configure')).map((c) => c.payload))
      .toEqual([{ repo: REPO, install: true, track: ['*.psd', '*.blend'], untrack: [] }]);
  });

  test('quitar un patrón LFS pasa por el wizard con git lfs untrack', async ({ page }) => {
    await openDeps(page, { lfsStatus: { ...lfsStatus, installed: true } });
    await page.getByRole('button', { name: 'Dejar de gestionar video/**' }).click();
    const wizard = page.getByRole('dialog', { name: 'Configurar Git LFS' });
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard.locator('.cmd-preview')).toHaveText(['git lfs untrack "video/**"']);
    await wizard.getByRole('button', { name: 'Aplicar' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.configure')).map((c) => c.payload.untrack))
      .toEqual([['video/**']]);
  });

  test('el detector de archivos grandes sugiere patrones y abre el wizard', async ({ page }) => {
    await openDeps(page);
    expect(await calls(page, 'vc.lfs.largeFiles')).toHaveLength(0);
    await page.locator('.lfs-large-scan').click();
    await expect(page.locator('.lfs-large-row')).toHaveCount(largeFiles.files.length);
    await expect(page.locator('.lfs-large-row').first()).toContainText('assets/hero.png');
    await page.locator('.lfs-large-track').click();
    const wizard = page.getByRole('dialog', { name: 'Configurar Git LFS' });
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard.locator('.cmd-preview')).toHaveText(['git lfs track "*.zip"', 'git lfs track "*.png"']);
  });
});
