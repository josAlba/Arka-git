import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { historyRows, lostCommits, reflog, resetPreview, undoPlan } from '../helpers/fixtures';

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

test.describe('F-25 E2E · Reflog y deshacer', () => {
  test('la vista Reflog lista las entradas y restaura con wizard', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Reflog');
    const rows = page.locator('.reflog-row');
    await expect(rows).toHaveCount(reflog.length);
    await expect(rows.first()).toContainText('HEAD@{0}');
    await expect(rows.first()).toContainText('reset');
    await expect(rows.nth(1)).toContainText('feat(ui): panel de archivos');

    // #228: las acciones viven en el panel de detalle de la entrada seleccionada.
    await rows.nth(1).locator('.reflog-entry').click();
    const detail = page.locator('#reflog-detail');
    await expect(detail.locator('.reflog-detail-ref')).toHaveText('HEAD@{1}');
    await detail.getByRole('button', { name: 'Restaurar a esta entrada' }).click();
    const wizard = page.getByRole('dialog', { name: 'Restaurar a una entrada del reflog' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.cmd-preview').first()).toContainText(
      `git reset --keep ${historyRows[1].hash.slice(0, 7)}`,
    );
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard).toContainText('reset --keep');
    await wizard.getByRole('button', { name: 'Restaurar', exact: true }).click();
    await expect(wizard).toBeHidden();

    await expect
      .poll(async () => (await calls(page, 'vc.restoreRef')).map((c) => c.payload.target))
      .toEqual([historyRows[1].hash]);
  });

  test('«Deshacer» muestra el resumen, avisa de cambios y confirma', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.locator('.toolbar .undo-tool').click();
    const wizard = page.getByRole('dialog', { name: 'Deshacer la última acción' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.undo-op')).toHaveText('Reset');
    await expect(wizard.locator('.cmd-preview')).toHaveText(undoPlan.command);
    await expect(wizard.locator('.callout.warn')).toContainText('--keep');

    await wizard.getByRole('button', { name: 'Deshacer', exact: true }).click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.undo')).map((c) => c.payload.entryId))
      .toEqual([undoPlan.entry.id]);
  });

  test('si no es seguro, el wizard bloquea la confirmación', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        undoPlan: { ...undoPlan, action: null, command: null, warnings: [], blocked: 'head-moved' },
      },
    });
    await openMainRepo(page);

    await page.locator('.toolbar .undo-tool').click();
    const wizard = page.getByRole('dialog', { name: 'Deshacer la última acción' });
    await expect(wizard.locator('.callout.danger')).toContainText('ha cambiado');
    await expect(wizard.getByRole('button', { name: 'Deshacer', exact: true })).toBeDisabled();
  });

  test('la paleta abre «Deshacer la última acción»', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.keyboard.press('Control+K');
    await page.getByRole('combobox', { name: 'Buscar comandos' }).fill('deshacer');
    await expect(
      page.getByRole('option').filter({ hasText: 'Deshacer la última acción' }),
    ).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('dialog', { name: 'Deshacer la última acción' }),
    ).toBeVisible();
  });
});

test.describe('F-25.3–F-25.6 E2E · diff, commits perdidos, aviso y limpieza (#199)', () => {
  test('cada entrada muestra su diff respecto a HEAD y copia el hash', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openRepoTab(page, 'Reflog');
    await page.locator('.reflog-row').nth(1).locator('.reflog-entry').click();
    const row = page.locator('#reflog-detail');

    await row.getByRole('button', { name: 'Ver cambios respecto a HEAD' }).click();
    const dialog = page.getByRole('dialog', { name: 'De HEAD a HEAD@{1}' });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('.diff')).toContainText('Línea recuperada del reflog');
    await expect
      .poll(async () => (await calls(page, 'vc.refDiff')).map((c) => c.payload))
      .toEqual([{ repo: expect.any(String), target: historyRows[1].hash, ownChanges: false }]);
    await dialog.getByRole('button', { name: 'Cerrar' }).click();
    await expect(dialog).toBeHidden();

    await row.getByRole('button', { name: 'Copiar hash' }).click();
    await expect(page.locator('.toast')).toContainText(historyRows[1].hash);
  });

  test('los commits perdidos se inspeccionan y se recuperan con una rama', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openRepoTab(page, 'Reflog');

    // fsck no se lanza hasta pedirlo.
    expect(await calls(page, 'vc.lostCommits')).toHaveLength(0);
    await page.getByRole('button', { name: 'Buscar commits perdidos' }).click();
    const lost = page.locator('.reflog-lost-row');
    await expect(lost).toHaveCount(lostCommits.length);
    await expect(lost.first()).toContainText('wip: experimento perdido');

    await lost.first().getByRole('button', { name: 'Inspeccionar el commit' }).click();
    const inspect = page.getByRole('dialog', { name: 'Cambios del commit f00dbab' });
    await expect(inspect).toBeVisible();
    await expect
      .poll(async () => (await calls(page, 'vc.refDiff')).map((c) => c.payload.ownChanges))
      .toEqual([true]);
    await inspect.getByRole('button', { name: 'Cerrar' }).click();

    await lost.first().getByRole('button', { name: 'Recuperar creando una rama' }).click();
    const dialog = page.getByRole('dialog', { name: 'Nueva rama' });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('.cmd-preview')).toContainText(`git branch <nombre> ${lostCommits[0].hash}`);
    await dialog.locator('input.input').fill('rescate');
    await dialog.getByRole('button', { name: 'Crear rama' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.createBranch')).map((c) => c.payload))
      .toEqual([
        { repo: expect.any(String), name: 'rescate', from: lostCommits[0].hash, checkout: false },
      ]);
  });

  test('tras un reset --hard se ofrece deshacer desde Reflog', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.getByRole('button', { name: 'Integrar' }).first().click();
    await page.getByRole('menuitem', { name: 'Reset…' }).click();
    const wizard = page.getByRole('dialog', { name: /Reset/ });
    await expect(wizard.locator('.reset-target')).toContainText(resetPreview.targetSummary);
    await expect(wizard.locator('.reset-effects')).toHaveCount(1);
    await wizard.getByRole('radio', { name: /Hard/ }).click();
    await expect(wizard.locator('.reset-effects thead th.selected')).toHaveText('Hard');
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard).toContainText(`${resetPreview.shortTarget} · ${resetPreview.targetSummary}`);
    await expect(wizard.locator('.recover-commits.leaving li')).toHaveCount(1);
    await expect(wizard.locator('.reset-lost li')).toHaveText(resetPreview.uncommitted);
    await expect(wizard).toContainText('Podrás deshacerlo desde Reflog');
    await wizard.getByRole('textbox', { name: 'Confirmación del reset hard' }).fill('develop');
    await wizard.getByRole('button', { name: 'Descartar cambios y hacer reset' }).click();
    await expect(wizard).toBeHidden();

    const toast = page.locator('.toast', { hasText: 'Puedes deshacerlo desde Reflog' });
    await expect(toast).toBeVisible();
    await toast.getByRole('button', { name: 'Abrir Reflog' }).click();
    await expect(page.getByRole('tab', { name: 'Reflog' })).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.reflog-view')).toBeVisible();
  });

  test('la limpieza del reflog solo se hace desde Ajustes con confirmación escrita', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await page.getByRole('button', { name: 'Ajustes' }).click();
    await page.getByRole('button', { name: 'Avanzado' }).click();
    await page.getByRole('combobox', { name: 'Entradas a borrar' }).selectOption('30');
    await page.getByRole('button', { name: 'Limpiar el reflog…' }).click();

    const wizard = page.getByRole('dialog', { name: 'Limpiar el reflog' });
    await expect(wizard.locator('.cmd-preview')).toHaveText(
      'git reflog expire --expire=30.days.ago --expire-unreachable=30.days.ago --all',
    );
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    const confirm = wizard.getByRole('button', { name: 'Limpiar el reflog' });
    await expect(confirm).toBeDisabled();
    await wizard.getByRole('textbox', { name: 'Nombre del repositorio' }).fill('otro');
    await expect(confirm).toBeDisabled();
    await wizard.getByRole('textbox', { name: 'Nombre del repositorio' }).fill('arka-git');
    await confirm.click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.reflog.expire')).map((c) => c.payload))
      .toEqual([{ repo: expect.any(String), days: 30, confirm: 'arka-git' }]);
  });
});
