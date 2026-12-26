import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';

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

async function expectNoSeriousViolations(page: Page, scope: string) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_AA).include(scope).analyze();
  const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
  expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
}

/** Abre la revisión de la PR #42 desde la pestaña GitHub. */
async function openPrReview(page: Page): Promise<void> {
  await gotoProjects(page);
  await openMainRepo(page);
  await openRepoTab(page, 'GitHub');
  await page
    .locator('.gh-pr', { hasText: '#42' })
    .getByRole('button', { name: 'Revisar', exact: true })
    .click();
  await expect(page.getByRole('tab', { name: 'Revisión' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.locator('.review-view')).toBeVisible();
  await expect(page.locator('.review-file-row')).toHaveCount(3);
}

const progress = (page: Page) => page.locator('.review-progress-text');
const drafts = (page: Page) => page.locator('.review-drafts .review-comment');

test.describe('F-33 E2E · Revisión de código', () => {
  test('F-33.1/F-33.2 marca archivos como revisados, ve el progreso y filtra', async ({ page }) => {
    await openPrReview(page);
    await expect(page.locator('.review-target')).toContainText('#42');
    await expect(page.locator('.review-target')).toContainText(
      'origin/develop…origin/feature/files-panel',
    );
    await expect
      .poll(async () => (await calls(page, 'review.open')).at(-1)?.payload.target)
      .toEqual({ base: 'origin/develop', head: 'origin/feature/files-panel', pr: 42 });
    await expect(progress(page)).toHaveText('0 / 3 revisados');
    // Un archivo revisado con otro blob vuelve a pendiente y lo indica.
    const guide = page.locator('.review-file-row', { hasText: 'docs/guia.md' });
    await expect(guide.locator('.review-changed')).toHaveText('Cambió desde tu revisión');

    await page.getByRole('checkbox', { name: 'Revisado: src/review.rs' }).check();
    await page.getByRole('checkbox', { name: 'Revisado: src/lib.rs' }).check();
    await expect(progress(page)).toHaveText('2 / 3 revisados');
    await expect(page.getByRole('progressbar', { name: 'Progreso de la revisión' })).toHaveAttribute(
      'aria-valuenow',
      '2',
    );
    await expect
      .poll(async () => (await calls(page, 'review.markFile')).map((c) => [c.payload.path, c.payload.blob, c.payload.reviewed]))
      .toEqual([
        ['src/review.rs', 'a'.repeat(40), true],
        ['src/lib.rs', 'c'.repeat(40), true],
      ]);

    const filters = page.getByRole('group', { name: 'Filtrar archivos' });
    await filters.getByRole('button', { name: 'Pendientes' }).click();
    await expect(page.locator('.review-file-row')).toHaveCount(1);
    await expect(page.locator('.review-file-row')).toContainText('docs/guia.md');
    await filters.getByRole('button', { name: 'Revisados' }).click();
    await expect(page.locator('.review-file-row')).toHaveCount(2);
    await filters.getByRole('button', { name: 'Todos' }).click();
    await expect(page.locator('.review-file-row')).toHaveCount(3);

    // Desmarcar vuelve a restar.
    await page.getByRole('checkbox', { name: 'Revisado: src/lib.rs' }).uncheck();
    await expect(progress(page)).toHaveText('1 / 3 revisados');

    await expectNoSeriousViolations(page, '.review-view');
  });

  test('F-33.3 añade, edita y elimina un comentario en borrador', async ({ page }) => {
    await openPrReview(page);
    await page.locator('.review-file', { hasText: 'src/review.rs' }).click();
    await expect(page.locator('.review-diff .diff')).toContainText('Línea de la comparación');

    await page.getByRole('button', { name: 'Comentar la línea 2' }).click();
    const editor = page.getByRole('textbox', { name: 'Comentario en la línea 2' });
    await editor.fill('Falta validar el nombre');
    await page.getByRole('button', { name: 'Añadir borrador' }).click();

    await expect(drafts(page)).toHaveCount(1);
    await expect(drafts(page).first()).toContainText('src/review.rs:2');
    await expect(drafts(page).first()).toContainText('Falta validar el nombre');
    await expect(page.locator('.review-thread .review-comment.draft')).toContainText(
      'Falta validar el nombre',
    );
    const saved = (await calls(page, 'review.saveDraft')).at(-1)?.payload;
    expect(saved).toEqual(
      expect.objectContaining({
        path: 'src/review.rs',
        line: 2,
        side: 'right',
        body: 'Falta validar el nombre',
        commit: 'f'.repeat(40),
      }),
    );

    // Editar desde el panel abre el editor en su línea.
    await drafts(page).first().getByRole('button', { name: 'Editar' }).click();
    await page.getByRole('textbox', { name: 'Comentario en la línea 2' }).fill('Valida el nombre antes de guardarlo');
    await page.getByRole('button', { name: 'Guardar borrador' }).click();
    await expect(drafts(page).first()).toContainText('Valida el nombre antes de guardarlo');
    expect((await calls(page, 'review.saveDraft')).at(-1)?.payload.id).toBe('d1');

    // Regla 6 (#412): borrar un borrador se confirma antes.
    await drafts(page).first().getByRole('button', { name: 'Eliminar' }).click();
    const confirm = page.getByRole('dialog', { name: '¿Eliminar el borrador?' });
    await confirm.getByRole('button', { name: 'Cancelar' }).click();
    await expect(drafts(page)).toHaveCount(1);
    expect(await calls(page, 'review.deleteDraft')).toHaveLength(0);
    await drafts(page).first().getByRole('button', { name: 'Eliminar' }).click();
    await confirm.getByRole('button', { name: 'Eliminar' }).click();
    await expect(drafts(page)).toHaveCount(0);
  });

  test('F-33.6 las sugerencias de la IA pasan a borrador solo al aceptarlas', async ({ page }) => {
    await openPrReview(page);
    await page.getByRole('button', { name: 'Revisar con IA', exact: true }).click();
    const suggestions = page.locator('.review-suggestion');
    await expect(suggestions).toHaveCount(2);
    await expect(suggestions.first()).toContainText('Aviso');
    await expect(suggestions.first()).toContainText('El resultado no se comprueba');
    await expect(suggestions.first()).toContainText('Propaga el error con ?');
    // Lo que no se envió a la IA queda a la vista.
    await expect(page.locator('.review-ai-note')).toContainText('.env');
    // Nunca se muestra JSON crudo.
    await expect(page.locator('.review-ai-section')).not.toContainText('{');

    await suggestions.first().getByRole('button', { name: 'Aceptar' }).click();
    await expect(drafts(page)).toHaveCount(1);
    await expect(drafts(page).first()).toContainText('El resultado no se comprueba');
    await expect(drafts(page).first()).toContainText('Sugerencia: Propaga el error con ?');
    await expect(suggestions).toHaveCount(1);

    await suggestions.first().getByRole('button', { name: 'Descartar' }).click();
    await expect(suggestions).toHaveCount(0);
    // Nada se ha publicado.
    expect(await calls(page, 'review.publish')).toEqual([]);

    // «Revisar archivo con IA» pide solo el archivo abierto.
    await page.getByRole('button', { name: 'Revisar archivo con IA' }).click();
    await expect
      .poll(async () => (await calls(page, 'review.ai')).at(-1)?.payload.path)
      .toBe('src/review.rs');
  });

  test('F-33.4 el wizard resume y publica la revisión tras confirmar', async ({ page }) => {
    await openPrReview(page);
    const publish = page.getByRole('button', { name: /^Publicar revisión/ });
    await expect(publish).toBeDisabled();

    await page.getByRole('button', { name: 'Comentar la línea 1' }).click();
    await page.getByRole('textbox', { name: 'Comentario en la línea 1' }).fill('Renombra esta cabecera');
    await page.getByRole('button', { name: 'Añadir borrador' }).click();
    await expect(drafts(page)).toHaveCount(1);

    await expect(publish).toHaveText(/Publicar revisión \(1\)/);
    await publish.click();
    const wizard = page.getByRole('dialog', { name: 'Publicar revisión en la PR #42' });
    await expect(wizard).toContainText('Se enviarán 1 comentarios como una única revisión de la PR #42.');
    await expect(wizard).toContainText('src/review.rs:1');
    await wizard.getByRole('textbox', { name: 'Comentario general (opcional)' }).fill('Buen trabajo');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard).toContainText('Vas a publicar 1 comentarios en GitHub (PR #42)');
    await expect(wizard).toContainText('gh api -X POST repos/{owner}/{repo}/pulls/42/reviews --input -');
    expect(await calls(page, 'review.publish')).toEqual([]);
    await expectNoSeriousViolations(page, '.dialog');

    await wizard.getByRole('button', { name: 'Publicar revisión' }).click();
    await expect(wizard).toBeHidden();
    const sent = await calls(page, 'review.publish');
    expect(sent).toHaveLength(1);
    expect(sent[0].payload).toEqual({
      repo: expect.any(String),
      target: { base: 'origin/develop', head: 'origin/feature/files-panel', pr: 42 },
      body: 'Buen trabajo',
    });
    await expect(drafts(page)).toHaveCount(0);
    await expect(page.locator('.toast')).toContainText('Revisión publicada');
  });

  test('F-33.5/F-33.7 comentarios de la PR en línea con su seguimiento', async ({ page }) => {
    await openPrReview(page);
    const published = page.locator('.review-published .review-comment');
    await expect(published).toHaveCount(2);
    await expect(published.nth(0)).toContainText('luis');
    await expect(published.nth(0).locator('.review-fix')).toHaveText('Posiblemente corregido');
    await expect(published.nth(1).locator('.review-fix')).toHaveText('Pendiente');

    // En el diff de src/review.rs aparece el comentario de la línea 1 con su badge.
    const inline = page.locator('.review-thread .review-comment.published');
    await expect(inline).toHaveCount(1);
    await expect(inline).toContainText('Falta validar la entrada');
    await expect(inline.locator('.review-fix.fix-fixed')).toBeVisible();

    // Un clic en la ubicación abre el archivo del comentario.
    await published.nth(1).getByRole('button', { name: 'src/lib.rs:2' }).click();
    await expect(page.locator('.review-diff-head')).toContainText('src/lib.rs');
    await expect(inline).toContainText('¿Hace falta que sea público?');
    await expect(inline.locator('.review-fix.fix-pending')).toHaveText('Pendiente');
  });

  test('F-33.1 «Revisar rama» desde la barra lateral no ofrece publicar', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Remoto' }).click();
    const remoteGroup = page.locator('.sidebar .remote-group', {
      has: page.locator('.remote-name', { hasText: /^origin$/ }),
    });
    await remoteGroup
      .locator('.side-item', { hasText: 'develop' })
      .first()
      .click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Revisar rama' }).click();
    await expect(page.locator('.review-view')).toBeVisible();
    await expect
      .poll(async () => (await calls(page, 'review.open')).at(-1)?.payload.target)
      .toEqual({ base: 'main', head: 'origin/develop' });
    // Con `list` (datalist de ramas) el input expone el rol implícito combobox, no textbox.
    await expect(page.getByRole('combobox', { name: 'Rama revisada' })).toHaveValue('origin/develop');
    await expect(page.getByRole('button', { name: /^Publicar revisión/ })).toHaveCount(0);
    await expect(page.locator('.review-published')).toHaveCount(0);
    expect(await calls(page, 'review.prComments')).toEqual([]);
  });
});
