import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, recoverPreview, reflog } from '../helpers/fixtures';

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

async function openReflog(page: Page, fixtures?: Record<string, unknown>) {
  await gotoProjects(page, fixtures ? { fixtures } : undefined);
  await openMainRepo(page);
  await page.getByRole('tab', { name: 'Reflog' }).click();
  await expect(page.locator('.reflog-view')).toBeVisible();
}

test.describe('F-25 E2E · Reflog rediseñado (#228)', () => {
  test('métricas, filtros por operación y búsqueda', async ({ page }) => {
    await openReflog(page);

    const metrics = page.locator('.reflog-metrics .metric-card');
    await expect(metrics).toHaveCount(3);
    await expect(metrics.nth(0)).toContainText(String(reflog.length));
    await expect(page.locator('.reflog-head-hash')).toHaveText(reflog[0].shortHash);

    const rows = page.locator('.reflog-row');
    await expect(rows).toHaveCount(reflog.length);
    await expect(rows.first().locator('.reflog-head-badge')).toHaveText('HEAD actual');
    await expect(rows.first().locator('.reflog-dot')).toHaveClass(/reset/);

    const commits = page.getByRole('button', { name: /^Commits/ });
    await commits.click();
    await expect(commits).toHaveAttribute('aria-pressed', 'true');
    await expect(rows).toHaveCount(1);
    await expect(rows.first()).toContainText('feat(ui): panel de archivos');

    await page.getByRole('button', { name: /^Todos/ }).click();
    await page.getByRole('searchbox', { name: 'Buscar en el reflog' }).fill('develop');
    await expect(rows).toHaveCount(1);
    await expect(rows.first()).toContainText('HEAD@{2}');

    await page.getByRole('searchbox', { name: 'Buscar en el reflog' }).fill('no-existe');
    await expect(rows).toHaveCount(0);
    await expect(page.locator('.reflog-view')).toContainText('Ningún movimiento coincide');
  });

  test('el detalle muestra referencia, operación y caducidad; se navega con flechas', async ({
    page,
  }) => {
    await openReflog(page);

    const detail = page.locator('#reflog-detail');
    // Por defecto se abre el estado anterior.
    await expect(detail.locator('.reflog-detail-ref')).toHaveText('HEAD@{1}');
    await expect(detail).toContainText('feat(ui): panel de archivos');
    await expect(detail.locator('.reflog-detail-expiry')).toBeVisible();
    await expect(page.locator('.reflog-expiry')).toContainText('90 días');
    await expect(page.locator('.reflog-expiry')).toContainText('30 días');

    await page.locator('.reflog-row').nth(1).locator('.reflog-entry').focus();
    await page.keyboard.press('ArrowDown');
    await expect(detail.locator('.reflog-detail-ref')).toHaveText('HEAD@{2}');
    await expect(page.locator('.reflog-row').nth(2).locator('.reflog-entry')).toBeFocused();

    // HEAD actual no se puede «recuperar».
    await page.locator('.reflog-row').first().locator('.reflog-entry').click();
    await expect(detail.locator('.reflog-recover-here')).toBeDisabled();
    await expect(page.locator('.reflog-recover')).toBeDisabled();
  });

  test('«Comparar con HEAD» abre Comparar y «Preguntar» adjunta el commit al asistente', async ({
    page,
  }) => {
    await openReflog(page);
    const detail = page.locator('#reflog-detail');

    await detail.locator('.reflog-ask').click();
    await expect(page.locator('.assistant-panel')).toBeVisible();

    await detail.locator('.reflog-compare').click();
    await expect(page.getByRole('tab', { name: 'Comparar' })).toHaveAttribute('aria-selected', 'true');
    await expect
      .poll(async () => (await calls(page, 'vc.compareRefs')).map((c) => c.payload))
      .toContainEqual(
        expect.objectContaining({ base: historyRows[1].hash, compared: 'HEAD' }),
      );
  });

  test('«Crear rama aquí» propone la rama en ese commit', async ({ page }) => {
    await openReflog(page);
    await page.locator('#reflog-detail .reflog-branch-here').click();
    const dialog = page.getByRole('dialog', { name: 'Nueva rama' });
    await expect(dialog.locator('.cmd-preview')).toContainText(historyRows[1].hash);
  });

  test('«Recuperar estado» enseña qué cambia, crea rama de seguridad y confirma', async ({
    page,
  }) => {
    await openReflog(page);
    await page.locator('.reflog-recover').click();

    const wizard = page.getByRole('dialog', { name: 'Recuperar estado' });
    await expect(wizard).toBeVisible();
    await expect(wizard).toContainText('1 archivo con cambios sin commit');
    await expect(wizard).toContainText('1 commit dejaría de estar en la rama');
    await expect(wizard.locator('.recover-commits.leaving li')).toHaveCount(1);
    await expect(wizard.locator('.recover-files li')).toHaveCount(recoverPreview.files.length);
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    await expect(wizard.getByRole('radio', { name: /Mixed/ })).toHaveAttribute('aria-checked', 'true');
    await expect(wizard.getByRole('checkbox', { name: 'Crear antes una rama de seguridad' })).toBeChecked();
    await expect(wizard.getByRole('textbox', { name: 'Nombre de la rama de seguridad' })).toHaveValue(
      recoverPreview.suggestedBackup,
    );
    await wizard.getByRole('button', { name: 'Revisar' }).click();

    const short = historyRows[1].hash.slice(0, 7);
    const cmds = wizard.locator('.cmd-preview');
    await expect(cmds.nth(0)).toHaveText(`git branch ${recoverPreview.suggestedBackup} HEAD`);
    await expect(cmds.nth(1)).toHaveText(`git reset --mixed ${short}`);
    await wizard.getByRole('button', { name: 'Recuperar estado' }).click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.recoverState')).map((c) => c.payload))
      .toEqual([
        {
          repo: expect.any(String),
          target: historyRows[1].hash,
          kind: 'mixed',
          backupBranch: recoverPreview.suggestedBackup,
        },
      ]);
  });

  test('con reset hard y cambios sin commit hay que confirmar que se descartan', async ({ page }) => {
    await openReflog(page);
    await page.locator('#reflog-detail .reflog-recover-here').click();
    const wizard = page.getByRole('dialog', { name: 'Recuperar estado' });
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('radio', { name: /Hard/ }).click();
    await wizard.getByRole('checkbox', { name: 'Crear antes una rama de seguridad' }).uncheck();
    await expect(wizard.locator('.callout.warn')).toContainText('Sin rama de seguridad');
    await wizard.getByRole('button', { name: 'Revisar' }).click();

    await expect(wizard.locator('.cmd-preview')).toHaveText([
      `git reset --hard ${historyRows[1].hash.slice(0, 7)}`,
    ]);
    const confirm = wizard.getByRole('button', { name: 'Recuperar estado' });
    await expect(confirm).toBeDisabled();
    await wizard.getByRole('checkbox', { name: /se descartará 1 archivo/ }).check();
    await confirm.click();
    await expect
      .poll(async () => (await calls(page, 'vc.recoverState')).map((c) => c.payload))
      .toEqual([
        // Sin rama de seguridad el campo no se envía.
        { repo: expect.any(String), target: historyRows[1].hash, kind: 'hard' },
      ]);
  });

  test('si el estado ya es el actual no se puede confirmar', async ({ page }) => {
    await openReflog(page, { recoverPreview: { ...recoverPreview, sameAsHead: true, leaving: [], files: [] } });
    await page.locator('.reflog-recover').click();
    const wizard = page.getByRole('dialog', { name: 'Recuperar estado' });
    await expect(wizard).toContainText('ya es el actual');
    await expect(wizard.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();
  });
});
