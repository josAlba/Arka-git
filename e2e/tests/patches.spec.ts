import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, status } from '../helpers/fixtures';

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

async function openExport(page: Page) {
  await page.locator('.graph-row').first().click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Exportar como parche…' }).click();
  const wizard = page.getByRole('dialog', { name: 'Exportar como parche' });
  await expect(wizard).toBeVisible();
  return wizard;
}

async function openImport(page: Page) {
  await page.getByRole('button', { name: 'Acciones de integración' }).click();
  await page.locator('#integrate-menu').getByRole('menuitem', { name: 'Aplicar parche…' }).click();
  const wizard = page.getByRole('dialog', { name: 'Aplicar parche' });
  await expect(wizard).toBeVisible();
  return wizard;
}

async function expectNoSeriousViolations(page: Page, selector: string) {
  for (const theme of ['dark', 'light']) {
    await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
    const results = await new AxeBuilder({ page })
      .include(selector)
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
      .analyze();
    const serious = results.violations
      .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
      .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
    expect(serious).toEqual([]);
  }
}

test.describe('F-36 E2E · Exportar e importar parches', () => {
  test('exporta una rama como serie numerada desde el menú del Historial', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    const wizard = await openExport(page);

    // Paso 1: este commit por defecto; la rama local del commit se propone para «Una rama».
    await expect(wizard.locator('.patch-commit')).toHaveCount(1);
    await wizard.getByRole('radio', { name: /Una rama/ }).click();
    await expect(wizard.getByLabel('Rama', { exact: true })).toHaveValue('develop');
    await expect(wizard.locator('.patch-commit')).toHaveCount(2);
    await expect
      .poll(async () => (await calls(page, 'vc.patchExportPreview')).map((c) => c.payload.range))
      .toContainEqual({ kind: 'range', from: 'main', to: 'develop' });
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    // Paso 2: formato y carpeta (sin carpeta no se puede seguir).
    const next = wizard.getByRole('button', { name: 'Siguiente →' });
    await expect(next).toBeDisabled();
    await wizard.getByRole('radio', { name: /Serie numerada/ }).click();
    await wizard.getByRole('button', { name: 'Elegir carpeta…' }).click();
    await expect(wizard.getByLabel('Carpeta')).toHaveValue('/home/ana/proyectos');
    await expect(wizard.locator('.cmd-preview')).toContainText(
      'git format-patch -o /home/ana/proyectos main..develop',
    );
    await next.click();

    // Paso 3: resumen y confirmación.
    await expect(wizard.locator('.patch-summary')).toContainText('Serie numerada');
    await wizard.getByRole('button', { name: 'Exportar', exact: true }).click();
    await expect(wizard).toBeHidden();
    await expect(page.locator('.toast').last()).toContainText('2 commits exportados');
    const [exported] = await calls(page, 'vc.exportPatches');
    expect(exported.payload).toMatchObject({
      outDir: '/home/ana/proyectos',
      singleFile: false,
      range: { kind: 'range', from: 'main', to: 'develop' },
    });
  });

  test('exporta solo el commit elegido a un .patch con nombre', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    const wizard = await openExport(page);
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Elegir carpeta…' }).click();
    await wizard.getByLabel('Nombre del archivo').fill('mi-cambio');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Exportar', exact: true }).click();
    await expect(page.locator('.toast').last()).toContainText('/home/ana/proyectos/mi-cambio');
    const [exported] = await calls(page, 'vc.exportPatches');
    expect(exported.payload).toMatchObject({
      singleFile: true,
      fileName: 'mi-cambio',
      range: { kind: 'commit', rev: historyRows[0].hash },
    });
  });

  test('importa archivos: vista previa, conflictos posibles y git am en curso', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    const wizard = await openImport(page);
    const next = wizard.getByRole('button', { name: 'Siguiente →' });
    await expect(next).toBeDisabled();
    await wizard.getByRole('button', { name: 'Elegir archivos…' }).click();
    await expect(wizard.locator('.patch-file-picks li')).toHaveCount(2);
    await wizard.getByRole('button', { name: 'Quitar 0002-fix-readme.patch' }).click();
    await expect(wizard.locator('.patch-file-picks li')).toHaveCount(1);
    await next.click();

    // Revisar: commits con autor, archivos y aviso de conflicto de `git apply --check`.
    await expect(wizard.locator('.patch-commit')).toHaveCount(2);
    await expect(wizard.locator('.patch-commit').first()).toContainText('José López');
    await expect(wizard.locator('.patch-file-stats li')).toHaveCount(2);
    await expect(wizard.locator('.callout.warn')).toContainText('README.md');
    await expect(wizard.getByRole('radio', { name: /Crear commits/ })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    await expect(wizard.getByRole('radio', { name: /Solo árbol de trabajo/ })).toBeDisabled();
    await next.click();

    await expect(wizard.locator('.cmd-preview')).toContainText(
      'git am --3way < 0001-feat-saludo.patch',
    );
    await wizard.getByRole('button', { name: 'Aplicar', exact: true }).click();
    await expect(wizard).toBeHidden();
    await expect(page.locator('.toast').last()).toContainText('git am se ha detenido');
    const [applied] = await calls(page, 'vc.applyPatch');
    expect(applied.payload).toMatchObject({
      mode: 'am',
      source: { kind: 'files', paths: ['/home/ana/parches/0001-feat-saludo.patch'] },
    });
  });

  test('el texto pegado se valida antes de habilitar «Aplicar»', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    const wizard = await openImport(page);
    await wizard.getByRole('radio', { name: /Pegar/ }).click();
    await wizard.getByLabel('Texto del parche').fill('esto no es un parche');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard.locator('.callout.danger')).toContainText('no contiene ningún diff');
    await expect(wizard.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();

    await wizard.getByRole('button', { name: 'Atrás' }).click();
    await wizard
      .getByLabel('Texto del parche')
      .fill('diff --git a/src/main.rs b/src/main.rs\n--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1 +1 @@\n-a\n+b\n');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard.locator('.callout.patch-ok')).toBeVisible();
    // Sin cabeceras de correo no hay commits que crear: solo árbol de trabajo.
    await expect(wizard.getByRole('radio', { name: /Crear commits/ })).toBeDisabled();
    await expect(wizard.getByRole('radio', { name: /Solo árbol de trabajo/ })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Aplicar', exact: true }).click();
    await expect(page.locator('.toast').last()).toContainText('Parche aplicado');
    const [applied] = await calls(page, 'vc.applyPatch');
    expect(applied.payload).toMatchObject({ mode: 'apply', source: { kind: 'text' } });
  });

  test('un git am en curso ofrece continuar, abortar y saltar', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        status: {
          ...status,
          operation: 'am',
          conflicted: [{ path: 'README.md', index: 'conflicted', worktree: 'conflicted' }],
        } as unknown as typeof status,
      },
    });
    await openMainRepo(page);
    const banner = page.locator('.operation-banner');
    await expect(banner.locator('.operation-badge')).toHaveText('am');
    await expect(banner.getByRole('button', { name: 'Continuar' })).toBeVisible();
    await expect(banner.getByRole('button', { name: 'Abortar' })).toBeVisible();
    await expect(banner.getByRole('button', { name: 'Saltar' })).toBeVisible();
    await expect(banner.locator('.conflict-list')).toContainText('README.md');
  });

  test('A7 (#412): abortar o saltar el git am pide confirmación con resumen', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        status: {
          ...status,
          operation: 'am',
          conflicted: [{ path: 'README.md', index: 'conflicted', worktree: 'conflicted' }],
        } as unknown as typeof status,
      },
    });
    await openMainRepo(page);
    const banner = page.locator('.operation-banner');

    await banner.getByRole('button', { name: 'Abortar' }).click();
    const abort = page.getByRole('dialog', { name: '¿Abortar el am?' });
    await expect(abort).toBeVisible();
    await expect(abort.locator('.cmd-preview')).toContainText('git am --abort');
    await expect(abort.locator('.summary-list')).toContainText('README.md');
    await abort.getByRole('button', { name: 'Cancelar' }).click();
    await expect(abort).toBeHidden();
    expect(await calls(page, 'vc.operation.abort')).toHaveLength(0);

    await banner.getByRole('button', { name: 'Saltar' }).click();
    const skip = page.getByRole('dialog', { name: '¿Saltar el commit actual del am?' });
    await expect(skip.locator('.cmd-preview')).toContainText('git am --skip');
    await skip.getByRole('button', { name: 'Saltar' }).click();
    await expect.poll(async () => (await calls(page, 'vc.operation.skip')).length).toBe(1);
  });

  test('los wizards no tienen violaciones WCAG 2.1 AA serias en ningún tema', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page);
    await openMainRepo(page);
    const exportWizard = await openExport(page);
    await exportWizard.getByRole('radio', { name: /Un rango/ }).click();
    await expectNoSeriousViolations(page, '.patch-wizard');
    await exportWizard.getByRole('button', { name: 'Cancelar' }).click();

    const importWizard = await openImport(page);
    await importWizard.getByRole('button', { name: 'Elegir archivos…' }).click();
    await importWizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(importWizard.locator('.patch-commit')).toHaveCount(2);
    await expectNoSeriousViolations(page, '.patch-wizard');
  });
});
