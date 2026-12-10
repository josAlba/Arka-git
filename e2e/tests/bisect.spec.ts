import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { bisectActive, historyRows } from '../helpers/fixtures';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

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

const panel = (page: Page) => page.locator('.bisect-panel');
const good = historyRows[6];

/** Abre el wizard desde el menú contextual del commit bueno en el Historial. */
async function openWizard(page: Page): Promise<void> {
  await gotoProjects(page);
  await openMainRepo(page);
  await page.locator(`.graph-row[data-hash="${good.hash}"]`).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Buscar regresión desde aquí (bisect)…' }).click();
  await expect(page.getByRole('dialog', { name: 'Bisect guiado' })).toBeVisible();
}

test.describe('F-35 E2E · Bisect guiado', () => {
  test('F-35.1–F-35.4 empieza desde el Historial, marca, salta y encuentra el culpable', async ({
    page,
  }) => {
    await openWizard(page);
    const dialog = page.getByRole('dialog', { name: 'Bisect guiado' });
    await expect(dialog.locator('#bisect-good')).toHaveValue(good.hash);
    await expect(dialog.locator('#bisect-bad')).toHaveValue('HEAD');
    await expect(dialog.locator('.bisect-estimate')).toHaveText('5 commits por revisar · pasos: ≈ 3');
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(dialog.locator('.cmd-preview')).toHaveText(
      `git bisect start ${historyRows[0].hash.slice(0, 7)} ${good.hash.slice(0, 7)}`,
    );
    await dialog.getByRole('button', { name: 'Empezar bisect' }).click();
    await expect(dialog).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.bisectStart')).map((c) => c.payload))
      .toEqual([expect.objectContaining({ good: good.hash, bad: 'HEAD' })]);

    // Panel con candidato, cambios, rango pendiente y decisiones.
    await expect(panel(page)).toBeVisible();
    await expect(panel(page).locator('.bisect-candidate')).toContainText(historyRows[3].summary);
    await expect(panel(page).locator('.bisect-candidate')).toContainText('5 pendientes · pasos: ≈ 3');
    await expect(panel(page).locator('#bisect-panel-title')).toHaveText(
      'Buscando la regresión · paso 0 de ≈ 3',
    );
    await expect(panel(page).locator('.bisect-files li').first()).toBeVisible();
    await expect(panel(page).getByRole('list', { name: 'Commits aún sin decidir' }).locator('li')).toHaveCount(5);
    await expect(panel(page).locator('.bisect-log li')).toHaveCount(2);

    // Saltar no cuenta como bueno ni malo y reduce el rango.
    await panel(page).getByRole('button', { name: 'Saltar' }).click();
    await expect(panel(page).getByRole('list', { name: 'Commits aún sin decidir' }).locator('li')).toHaveCount(4);
    await expect(panel(page).locator('.bisect-log li').last()).toContainText('Saltar');

    await panel(page).getByRole('button', { name: 'Malo' }).click();
    await expect(panel(page).locator('.bisect-log li')).toHaveCount(4);
    await panel(page).getByRole('button', { name: 'Bueno' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.bisectMark')).map((c) => c.payload.verdict))
      .toEqual(['skip', 'bad', 'good']);

    // Resultado: primer commit malo con sus acciones.
    const culprit = panel(page).locator('.bisect-culprit');
    await expect(culprit).toContainText(historyRows[2].summary);
    await expect(panel(page).locator('#bisect-panel-title')).toHaveText(
      `Culpable encontrado: ${historyRows[2].hash.slice(0, 7)}`,
    );
    for (const name of ['Ver detalle', 'Crear rama', 'Terminar y revertir…', 'Abrir en el asistente']) {
      await expect(culprit.getByRole('button', { name })).toBeVisible();
    }
    await culprit.getByRole('button', { name: 'Ver detalle' }).click();
    await expect(page.locator('.graph-row.selected')).toContainText(historyRows[2].summary);

    await panel(page).getByRole('button', { name: 'Terminar bisect' }).click();
    await expect(panel(page)).toBeHidden();
    await expect.poll(async () => (await calls(page, 'vc.bisectReset')).length).toBe(1);
  });

  test('F-35.1 el wizard no deja empezar si el bueno no es ancestro del malo', async ({ page }) => {
    await openWizard(page);
    const dialog = page.getByRole('dialog', { name: 'Bisect guiado' });
    await dialog.locator('#bisect-good').fill('HEAD');
    await expect(dialog.locator('.callout.danger')).toHaveText(
      'El commit bueno debe ser un ancestro del malo.',
    );
    await expect(dialog.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();
  });

  test('F-35.5/F-35.6 un bisect a medias se detecta al abrir y se aborta con confirmación', async ({
    page,
  }) => {
    await gotoProjects(page, { fixtures: { bisectState: bisectActive } });
    await openMainRepo(page);
    await expect(panel(page)).toBeVisible();
    await expect(panel(page).locator('.bisect-candidate')).toContainText(historyRows[3].summary);

    // El panel sigue visible al cambiar de pestaña.
    await page.getByRole('tab', { name: 'Cambios' }).click();
    await expect(panel(page)).toBeVisible();

    await panel(page).getByRole('button', { name: 'Abortar bisect' }).click();
    const confirm = page.getByRole('dialog', { name: '¿Abortar el bisect?' });
    await expect(confirm).toContainText('Volverás a «develop»');
    await expect(confirm).toContainText('Se descartarán las 2 decisiones registradas.');
    await confirm.getByRole('button', { name: 'Abortar bisect' }).click();
    await expect(panel(page)).toBeHidden();
    await expect.poll(async () => (await calls(page, 'vc.bisectReset')).length).toBe(1);
  });

  test('F-35 accesibilidad del panel y del wizard en tema oscuro y claro', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { bisectState: bisectActive } });
    await openMainRepo(page);
    await expect(panel(page).locator('.bisect-files li').first()).toBeVisible();
    for (const theme of ['dark', 'light']) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      const results = await new AxeBuilder({ page })
        .withTags(WCAG_AA)
        .include('.bisect-panel')
        .analyze();
      const serious = results.violations
        .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
        .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
      expect(serious).toEqual([]);
    }
  });
});
