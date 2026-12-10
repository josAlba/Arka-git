import path from 'node:path';

import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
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

/** OpenRouter activo (y Anthropic con clave) para que el selector de modelo tenga dónde elegir. */
function aiReady() {
  const provider = (kind: string, label: string, model: string) => ({
    kind,
    label,
    recommended: kind === 'openrouter',
    defaultModel: model,
    keyUrl: `https://${kind}.example/keys`,
    keyPrefix: 'sk-',
    description: label,
    configured: true,
    model,
  });
  return {
    activeProvider: 'openrouter',
    providers: [
      provider('openrouter', 'OpenRouter', 'openrouter/free'),
      provider('anthropic', 'Anthropic', 'claude-opus-5-5'),
    ],
    language: 'es',
    conventionalCommits: true,
  };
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
  await openRepoTab(page, /^GitHub/);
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
    await gotoProjects(page, { fixtures: { aiSettings: aiReady() } });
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
    await expect(dialog.locator('.improve-summary')).toHaveText('3 mejoras · archivos analizados: 2');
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

  test('F-41.3 muestra los pasos del análisis, el consumo de tokens y se puede cancelar', async ({ page }) => {
    await gotoProjects(page, { fixtures: { aiSettings: aiReady(), improveHold: true } });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await dialog.getByRole('button', { name: /^Analizar/ }).click();

    const steps = dialog.locator('.improve-run-step');
    await expect(steps).toHaveCount(4);
    await expect(steps.nth(0)).toHaveClass(/done/);
    await expect(steps.nth(0)).toContainText('2 archivos · ≈ 2.5k tokens de entrada');
    await expect(steps.nth(1)).toHaveClass(/done/);
    await expect(steps.nth(1)).toContainText('OpenRouter está respondiendo');
    await expect(steps.nth(2)).toHaveClass(/active/);
    await expect(steps.nth(2)).toContainText('3 mejoras detectadas · revisando src/ui/panel.rs');
    await expect(steps.nth(3)).toHaveClass(/pending/);
    await expect(dialog.locator('.improve-usage-input')).toHaveText('≈ 2.5k');
    await expect(dialog.locator('.improve-usage-output')).not.toHaveText('≈ 0');
    await expect(dialog.locator('.improve-usage-elapsed')).toHaveText(/\d+ s/);
    // 1.600 caracteres de razonamiento ≈ 400 tokens.
    await expect(dialog.locator('.improve-usage-thinking')).toHaveText('≈ 400');

    await dialog.getByRole('button', { name: 'Cancelar análisis' }).click();
  });

  test('F-41.3 mientras el modelo solo razona lo dice en vez de parecer parado', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { aiSettings: aiReady(), improveHold: true, improveChunks: [{ kind: 'thinking', chars: 2000 }] },
    });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await dialog.getByRole('button', { name: /^Analizar/ }).click();

    const waiting = dialog.locator('.improve-run-step').nth(1);
    await expect(waiting).toHaveClass(/active/);
    await expect(waiting).toContainText('OpenRouter está razonando');
    await expect(waiting).toContainText('≈ 500 tokens de razonamiento');
    await expect(dialog.locator('.improve-usage-thinking')).toHaveText('≈ 500');
    // Razonar es trabajar: no aparece el aviso de «tarda en empezar».
    await expect(dialog.locator('.improve-run-slow')).toHaveCount(0);
  });

  /**
   * Capturas del análisis en curso para docs/images:
   *   SCREENSHOTS=1 npx playwright test tests/ai-improvements.spec.ts -g capturas
   */
  test('capturas del análisis en curso', async ({ page }) => {
    test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');
    const out = path.resolve(process.cwd(), '../docs/images');
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { aiSettings: aiReady(), improveHold: true, improveStepMs: 250 } });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await dialog.getByRole('button', { name: /^Analizar/ }).click();
    await expect(dialog.locator('.improve-run-step').nth(2)).toContainText('3 mejoras detectadas');
    await page.waitForTimeout(1200);
    for (const theme of ['dark', 'light'] as const) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      await page.waitForTimeout(200);
      await dialog.screenshot({ path: `${out}/mejoras-progreso${theme === 'light' ? '-claro' : ''}.png` });
    }
  });

  test('capturas del selector de modelo', async ({ page }) => {
    test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');
    const out = path.resolve(process.cwd(), '../docs/images');
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { aiSettings: aiReady() } });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await dialog.locator('.model-switch-chip').click();
    await expect(dialog.getByRole('option')).toHaveCount(2);
    for (const theme of ['dark', 'light'] as const) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      await page.waitForTimeout(200);
      // El popover sobresale del diálogo: se captura la unión de ambos.
      const d = (await dialog.boundingBox())!;
      const p = (await dialog.locator('.model-switch-pop').boundingBox())!;
      const x = Math.min(d.x, p.x);
      const y = Math.min(d.y, p.y);
      await page.screenshot({
        path: `${out}/selector-modelo${theme === 'light' ? '-claro' : ''}.png`,
        clip: {
          x,
          y,
          width: Math.max(d.x + d.width, p.x + p.width) - x,
          height: Math.max(d.y + d.height, p.y + p.height) - y,
        },
      });
    }
  });

  test('F-12/F-41.2 cambia el modelo desde el propio modal y recalcula la estimación', async ({ page }) => {
    await gotoProjects(page, { fixtures: { aiSettings: aiReady() } });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    const chip = dialog.locator('.model-switch-chip');
    await expect(chip).toHaveText('OpenRouter · openrouter/free');

    await chip.click();
    const pop = dialog.getByRole('dialog', { name: 'Cambiar modelo de IA' });
    await expect(pop.getByRole('option')).toHaveCount(2);
    // El actual va primero, marcado; los gratuitos llevan insignia.
    await expect(pop.getByRole('option').first()).toHaveAttribute('aria-selected', 'true');
    await expect(pop.getByRole('option').first()).toContainText('Gratis');
    await pop.getByRole('searchbox').fill('opus');
    await expect(pop.getByRole('option')).toHaveCount(1);
    await pop.getByRole('option').getByRole('button').click();

    await expect(pop).toHaveCount(0);
    await expect(chip).toHaveText('OpenRouter · anthropic/claude-opus-5.5');
    await expect
      .poll(async () => (await calls(page, 'assistant.configure')).map((c) => c.payload))
      .toEqual([{ kind: 'openrouter', model: 'anthropic/claude-opus-5.5', apiKey: null, activate: true }]);
    // La estimación se repite con el modelo nuevo.
    await expect.poll(async () => (await calls(page, 'review.improvements.plan')).length).toBe(2);
    await expect(dialog.locator('.improve-tokens')).toHaveText('≈ 2.5k');
  });

  test('F-12 un id escrito a mano se puede usar aunque no esté en la lista', async ({ page }) => {
    await gotoProjects(page, { fixtures: { aiSettings: aiReady() } });
    await openMainRepo(page);
    const dialog = await openFromHistory(page);
    await dialog.locator('.model-switch-chip').click();
    const pop = dialog.getByRole('dialog', { name: 'Cambiar modelo de IA' });
    await pop.getByRole('searchbox').fill('qwen/qwen3-coder:free');
    await expect(pop.getByRole('option')).toHaveCount(0);
    await pop.getByRole('button', { name: 'Usar «qwen/qwen3-coder:free»' }).click();
    await expect(dialog.locator('.model-switch-chip')).toHaveText('OpenRouter · qwen/qwen3-coder:free');
    // Escape cierra sin cerrar el modal.
    await dialog.locator('.model-switch-chip').click();
    await page.keyboard.press('Escape');
    await expect(pop).toHaveCount(0);
    await expect(dialog).toBeVisible();
  });

  test('F-41.4/F-33 aplica un diff sugerido con wizard y convierte un hallazgo en borrador', async ({
    page,
  }) => {
    await gotoProjects(page, { fixtures: { aiSettings: aiReady() } });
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
        aiSettings: aiReady(),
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
    await gotoProjects(page, { fixtures: { aiSettings: aiReady() } });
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
