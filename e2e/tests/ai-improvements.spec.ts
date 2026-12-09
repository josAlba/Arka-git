import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, improvementsReport } from '../helpers/fixtures';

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

const row = (page: Page, index: number) => page.locator(`#graph-row-${historyRows[index].hash}`);
const findings = (page: Page) => page.locator('.improve-finding');

async function expectNoSeriousViolations(page: Page, scope: string) {
  for (const theme of ['dark', 'light']) {
    await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
    const results = await new AxeBuilder({ page })
      .include(scope)
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
      .analyze();
    const serious = results.violations
      .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
      .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
    expect(serious).toEqual([]);
  }
}

/** Abre «Analizar mejoras con IA…» desde el menú contextual de un commit del Historial. */
async function openFromHistory(page: Page) {
  await row(page, 0).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Analizar mejoras con IA…' }).click();
  const dialog = page.getByRole('dialog', {
    name: `Mejoras con IA · ${historyRows[0].hash.slice(0, 7)}`,
  });
  await expect(dialog).toBeVisible();
  return dialog;
}

/** Abre la revisión de la PR #42 y su análisis de mejoras. */
async function openFromReview(page: Page) {
  await page.getByRole('tab', { name: 'GitHub', exact: true }).click();
  await page
    .locator('.gh-pr', { hasText: '#42' })
    .getByRole('button', { name: 'Revisar', exact: true })
    .click();
  await expect(page.locator('.review-file-row')).toHaveCount(3);
  await page.getByRole('button', { name: 'Mejoras con IA' }).click();
  const dialog = page.getByRole('dialog', { name: 'Mejoras con IA · PR #42' });
  await expect(dialog).toBeVisible();
  return dialog;
}

test.describe('F-41 E2E · Mejoras de código con IA', () => {
  test('F-41.2/F-41.3/F-41.5 estima, analiza un commit y filtra los hallazgos', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    const dialog = await openFromHistory(page);

    // Estimación antes de enviar nada.
    await expect(dialog.locator('.improve-files-count')).toHaveText('2');
    await expect(dialog.locator('.improve-tokens')).toHaveText('≈ 2.5k');
    await expect(dialog.locator('.improve-provider')).toHaveText('OpenRouter · openrouter/free');
    await expect(dialog).toContainText('No se envían (política de secretos, lockfiles o binarios): .env');
    await expect
      .poll(async () => (await calls(page, 'review.improvements.plan')).map((c) => c.payload.target))
      .toEqual([{ kind: 'commit', hash: historyRows[0].hash }]);
    expect(await calls(page, 'review.improvements.analyze')).toHaveLength(0);

    await dialog.getByRole('button', { name: /^Analizar \(≈ 2\.5k tokens\)$/ }).click();
    await expect(findings(page)).toHaveCount(3);
    await expect
      .poll(async () => (await calls(page, 'review.improvements.analyze')).map((c) => c.payload.detectAi))
      .toEqual([true]);
    await expect(dialog.locator('.improve-summary')).toHaveText('3 mejoras en 2 archivos analizados');
    await expect(dialog.locator('.improve-disclaimer')).toContainText('no una prueba');
    await expect(dialog.locator('.improve-group-title')).toHaveText([/Importante/, /Menor/, /Detalle/]);
    // Un commit no tiene borradores de revisión.
    await expect(dialog.getByRole('button', { name: 'A borrador' })).toHaveCount(0);
    // Insignia discreta en el bloque con estimación media.
    const first = findings(page).filter({ hasText: 'El resultado de guardar' });
    await expect(first.locator('.improve-ai-badge')).toHaveText('IA posible');
    await expect(first.locator('.improve-basis')).toHaveText('Evidencia');

    const filters = dialog.getByRole('group', { name: 'Filtros de mejoras' });
    await filters.getByRole('button', { name: 'Importante (1)' }).click();
    await expect(findings(page)).toHaveCount(2);
    await filters.getByRole('button', { name: 'Importante (1)' }).click();
    await filters.getByRole('combobox', { name: 'Categoría' }).selectOption('tests');
    await expect(findings(page)).toHaveCount(1);
    await expect(findings(page)).toContainText('Falta un test del caso vacío');
    await filters.getByRole('combobox', { name: 'Categoría' }).selectOption('');
    await filters.getByRole('button', { name: /Revisar con más cuidado/ }).click();
    await expect(findings(page)).toHaveCount(1);
    await expect(findings(page)).toContainText('El resultado de guardar');
    await filters.getByRole('button', { name: /Revisar con más cuidado/ }).click();

    // Descartar quita el hallazgo y actualiza los recuentos.
    await findings(page)
      .filter({ hasText: 'Nombre poco descriptivo' })
      .getByRole('button', { name: 'Descartar' })
      .click();
    await expect(findings(page)).toHaveCount(2);
    await expect(filters.getByRole('button', { name: 'Menor (0)' })).toBeVisible();
  });

  test('F-41.4/F-33 aplica un diff sugerido con wizard y convierte un hallazgo en borrador', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    const dialog = await openFromReview(page);
    await dialog.getByRole('button', { name: /^Analizar/ }).click();
    await expect(findings(page)).toHaveCount(3);
    await expect
      .poll(async () => (await calls(page, 'review.improvements.analyze')).at(-1)?.payload.target)
      .toEqual({
        kind: 'range',
        base: 'origin/develop',
        head: 'origin/feature/files-panel',
        pr: 42,
      });

    const first = findings(page).filter({ hasText: 'El resultado de guardar' });
    await first.getByRole('button', { name: 'A borrador' }).click();
    await expect
      .poll(async () => (await calls(page, 'review.saveDraft')).map((c) => c.payload))
      .toEqual([
        expect.objectContaining({
          path: 'src/review.rs',
          line: 2,
          side: 'right',
          commit: improvementsReport.headHash,
        }),
      ]);
    await expect(first.getByRole('button', { name: 'A borrador' })).toBeDisabled();

    // Aplicar: vista previa con `git apply --check`, resumen y confirmación explícita.
    await first.getByRole('button', { name: 'Aplicar diff…' }).click();
    await expect(dialog.locator('.improve-diff')).toContainText('save(x)?;');
    await expect(dialog).toContainText('Se puede aplicar limpiamente a: src/review.rs');
    expect(await calls(page, 'review.patch.apply')).toHaveLength(0);
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(dialog.locator('.improve-apply-summary')).toContainText(
      'No se hace commit ni se toca el índice.',
    );
    await dialog.getByRole('button', { name: 'Aplicar al working tree' }).click();
    await expect
      .poll(async () => (await calls(page, 'review.patch.apply')).map((c) => c.payload.patch))
      .toEqual([improvementsReport.findings[0].suggestedDiff]);
    await expect(findings(page)).toHaveCount(3);
    await expect(first.getByRole('button', { name: 'Aplicar diff…' })).toBeDisabled();
  });

  test('F-41.4 un diff que no encaja no se puede aplicar', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        patchCheck: { ok: false, files: ['src/review.rs'], message: 'error: patch does not apply' },
      },
    });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await dialog.getByRole('button', { name: /^Analizar/ }).click();
    await findings(page).first().getByRole('button', { name: 'Aplicar diff…' }).click();
    await expect(dialog.locator('.improve-check-message')).toHaveText('error: patch does not apply');
    await expect(dialog.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();
    await dialog.getByRole('button', { name: 'Cancelar' }).click();
    await expect(findings(page)).toHaveCount(3);
    expect(await calls(page, 'review.patch.apply')).toHaveLength(0);
  });

  test('F-41 diálogo de mejoras sin violaciones WCAG 2.1 AA serias', async ({ page }) => {
    // Sin transiciones: al cambiar de tema, axe mediría colores a mitad de la transición.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page);
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await expect(dialog.locator('.improve-estimate')).toBeVisible();
    await expectNoSeriousViolations(page, '.dialog');
    await dialog.getByRole('button', { name: /^Analizar/ }).click();
    await expect(findings(page)).toHaveCount(3);
    await page.locator('.improve-suggested summary').first().click();
    await expectNoSeriousViolations(page, '.dialog');
    await findings(page).first().getByRole('button', { name: 'Aplicar diff…' }).click();
    await expect(dialog.locator('.improve-diff')).toBeVisible();
    await expectNoSeriousViolations(page, '.dialog');
  });
});
