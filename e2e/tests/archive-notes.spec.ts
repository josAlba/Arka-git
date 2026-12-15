import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { REPO, commitNotes, historyRows } from '../helpers/fixtures';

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

async function openNotes(page: Page) {
  await openRepoTab(page, 'Notas');
  await expect(page.locator('.notes-view')).toBeVisible();
  await expect(page.locator('.note-row')).toHaveCount(commitNotes.length);
}

test.describe('F-38 E2E · Archivar y notas de commit', () => {
  test('«Archivar…» de una rama de la barra lateral con formato, prefijo y exclusiones', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page
      .locator('.sidebar .side-item', { hasText: 'main' })
      .first()
      .click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Archivar…' }).click();
    const wizard = page.getByRole('dialog', { name: 'Archivar main' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.archive-name')).toHaveValue('arka-git-main.zip');
    // Sin carpeta de destino no se puede continuar.
    await expect(wizard.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();

    await wizard.getByRole('radio', { name: /tar\.gz/ }).click();
    await expect(wizard.locator('.archive-name')).toHaveValue('arka-git-main.tar.gz');
    await wizard.getByRole('button', { name: 'Elegir carpeta…' }).click();
    await expect(wizard.locator('.archive-destination input')).toHaveValue('/home/ana/proyectos');
    await wizard.locator('.archive-prefix').fill('arka');
    await wizard.locator('.archive-excludes').fill('target/\n*.log');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    await expect(wizard.locator('.archive-output')).toHaveText(
      '/home/ana/proyectos/arka-git-main.tar.gz',
    );
    await expect(wizard.locator('.cmd-preview')).toHaveText(
      "git archive --format=tar.gz --prefix=arka/ -o /home/ana/proyectos/arka-git-main.tar.gz main -- . ':(exclude)target/' ':(exclude)*.log'",
    );
    await expect(wizard).toContainText('no incluye la carpeta .git');
    await wizard.getByRole('button', { name: 'Archivar', exact: true }).click();

    await expect(wizard.locator('.archive-size')).toHaveText('Tamaño: 1.5 MB');
    await expect(wizard.getByRole('button', { name: 'Mostrar en la carpeta' })).toBeVisible();
    const sent = (await calls(page, 'vc.archive')).at(-1)?.payload;
    expect(sent).toEqual(
      expect.objectContaining({
        repo: REPO,
        reference: 'main',
        format: 'tar-gz',
        prefix: 'arka',
        directory: '/home/ana/proyectos',
        fileName: 'arka-git-main.tar.gz',
        excludes: ['target/', '*.log'],
        overwrite: false,
      }),
    );
    await wizard.getByRole('button', { name: 'Cerrar' }).click();
    await expect(wizard).toHaveCount(0);
  });

  test('si el archivo existe ofrece sobrescribir; también desde tags y commits', async ({
    page,
  }) => {
    await gotoProjects(page, {
      reject: {
        'vc.archive': { code: 'archive.exists', message: 'Ya existe' },
      },
    });
    await openMainRepo(page);

    // Menú contextual del tag.
    await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Tags' }).click();
    await page.locator('.sidebar .side-item.tag', { hasText: 'v0.5.0' }).click({ button: 'right' });
    await page
      .getByRole('menu', { name: 'Acciones del tag v0.5.0' })
      .getByRole('menuitem', { name: 'Archivar…' })
      .click();
    const wizard = page.getByRole('dialog', { name: 'Archivar v0.5.0' });
    await wizard.getByRole('button', { name: 'Elegir carpeta…' }).click();
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Archivar', exact: true }).click();
    await expect(wizard.locator('.archive-exists')).toContainText('Ya existe un archivo');
    await expect(wizard.getByRole('button', { name: 'Archivar', exact: true })).toBeDisabled();
    await wizard.getByText('Sobrescribir el archivo existente').click();
    await expect(wizard.getByRole('button', { name: 'Archivar', exact: true })).toBeEnabled();
    await wizard.press('Escape');

    // Menú contextual de un commit del Historial.
    await row(page, 1).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Archivar este commit…' }).click();
    await expect(
      page.getByRole('dialog', { name: `Archivar ${historyRows[1].hash.slice(0, 7)}` }),
    ).toBeVisible();
  });

  test('el detalle del commit muestra la nota y permite editarla y eliminarla', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await row(page, 0).click();
    const section = page.locator('.detail .commit-note');
    await expect(section.locator('.commit-note-badge')).toHaveText('Con nota');
    await expect(section.locator('.commit-note-body')).toContainText('Revisado por QA');

    await section.getByRole('button', { name: 'Editar nota' }).click();
    const editor = page.getByRole('dialog', { name: /Editar la nota de a1b2c3d/ });
    await editor.locator('.note-text').fill('Desplegado en staging');
    await editor.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(editor.locator('.cmd-preview')).toHaveText('git notes add -f -F - a1b2c3d');
    await expect(editor).toContainText('no crea un commit nuevo');
    await expect(editor).toContainText('no se suben al publicar la rama');
    await editor.getByRole('button', { name: 'Guardar nota' }).click();
    await expect(editor).toHaveCount(0);
    expect((await calls(page, 'vc.notes.set')).at(-1)?.payload).toEqual(
      expect.objectContaining({ hash: historyRows[0].hash, text: 'Desplegado en staging' }),
    );

    // Un commit sin nota ofrece «Añadir nota».
    await row(page, 1).click();
    await expect(section.locator('.commit-note-empty')).toHaveText('Este commit no tiene nota.');
    await expect(section.getByRole('button', { name: 'Añadir nota' })).toBeVisible();

    // Eliminar con confirmación.
    await row(page, 0).click();
    await section.getByRole('button', { name: 'Eliminar nota' }).click();
    const remove = page.getByRole('dialog', { name: /Eliminar la nota de a1b2c3d/ });
    await expect(remove.locator('.note-preview')).toContainText('Revisado por QA');
    await remove.getByRole('button', { name: 'Eliminar nota' }).click();
    await expect(remove).toHaveCount(0);
    expect((await calls(page, 'vc.notes.remove')).at(-1)?.payload).toEqual(
      expect.objectContaining({ hash: historyRows[0].hash }),
    );
  });

  test('pestaña «Notas»: buscar, abrir en el historial y publicar con confirmación', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openNotes(page);

    await expect(page.locator('.notes-push-warning')).toContainText(
      'Las notas no se publican automáticamente',
    );
    await page.getByRole('searchbox', { name: 'Buscar notas' }).fill('producción');
    await expect(page.locator('.note-row')).toHaveCount(1);
    await expect(page.locator('.notes-count')).toHaveText('1 de 2');
    await page.getByRole('searchbox', { name: 'Buscar notas' }).fill('nada-de-nada');
    await expect(page.locator('.notes-no-match')).toBeVisible();
    await page.getByRole('searchbox', { name: 'Buscar notas' }).fill('');

    await page.getByRole('button', { name: 'Publicar notas' }).click();
    const wizard = page.getByRole('dialog', { name: 'Publicar notas' });
    await expect(wizard.getByRole('radio', { name: 'origin' })).toHaveAttribute(
      'aria-checked',
      'true',
    );
    await expect(wizard.locator('.cmd-preview')).toHaveText(
      "git push origin 'refs/notes/*:refs/notes/*'",
    );
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Publicar', exact: true }).click();
    await expect(wizard).toHaveCount(0);
    expect((await calls(page, 'vc.notes.push')).at(-1)?.payload).toEqual(
      expect.objectContaining({ repo: REPO, remote: 'origin' }),
    );
    // Publicar notas no hace el push normal.
    expect(await calls(page, 'vc.push')).toHaveLength(0);

    await page
      .locator('.note-row', { hasText: 'Desplegado en producción' })
      .locator('.note-row-hash')
      .click();
    await expect(page.getByRole('tab', { name: 'Historial' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(page.locator('.detail')).toContainText(historyRows[2].summary);
  });

  test('vista «Notas» y wizard de archivar sin violaciones WCAG 2.1 AA serias', async ({
    page,
  }) => {
    // Sin transiciones: al cambiar de tema, axe mediría colores a mitad de la transición.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page);
    await openMainRepo(page);
    await openNotes(page);
    await expectNoSeriousViolations(page, '.notes-view');

    await page.getByRole('tab', { name: 'Historial' }).click();
    await row(page, 0).click();
    await expectNoSeriousViolations(page, '.detail .commit-note');
    await row(page, 0).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Archivar este commit…' }).click();
    await expect(page.locator('.archive-wizard')).toBeVisible();
    await expectNoSeriousViolations(page, '.dialog');
  });
});
