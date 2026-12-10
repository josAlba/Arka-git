import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { REPO, historyRows, lfsStatus, status, submoduleRemote, submodules } from '../helpers/fixtures';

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

/** #229: las acciones secundarias de cada submódulo viven en su menú «Más acciones». */
async function rowMenuItem(page: Page, path: string, item: string) {
  const row = page.locator(`.submodule-row[aria-label="${path}"]`);
  await row.getByRole('button', { name: 'Más acciones' }).click();
  return row.getByRole('menuitem', { name: item });
}

test.describe('F-26 E2E · Submódulos y Git LFS', () => {
  test('lista los submódulos con su estado y lanza update, sync y abrir', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    const rows = page.locator('.submodule-row');
    await expect(rows).toHaveCount(submodules.length);
    await expect(rows.first()).toContainText('vendor/lib');
    await expect(rows.first()).toContainText('https://github.com/arka/lib.git');
    // #278: con commits nuevos en su rama remota ya no dice «Al día».
    await expect(rows.first().locator('.submodule-state')).toHaveText('Por actualizar');
    await expect(rows.nth(1).locator('.submodule-state')).toHaveText('Sin inicializar');
    // Un submódulo sin inicializar no se puede abrir como repositorio.
    await expect(
      rows.nth(1).getByRole('button', { name: 'Abrir el submódulo como repositorio' }),
    ).toBeDisabled();

    await page.locator('.submodules-update').click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.update')).map((c) => c.payload.path ?? null))
      .toEqual([null]);

    await (await rowMenuItem(page, 'docs/theme', 'Sincronizar la URL desde .gitmodules')).click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.sync')).map((c) => c.payload.path))
      .toEqual(['docs/theme']);

    await rows.first().getByRole('button', { name: 'Abrir el submódulo como repositorio' }).click();
    await expect(page.locator('.titlebar-tabs')).toContainText('lib');
  });

  test('avisa si falta git-lfs y muestra los punteros', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await expect(page.locator('.submodules-view .callout.warn')).toContainText('Falta git-lfs');
    await expect(page.locator('.lfs-pattern')).toHaveText(lfsStatus.patterns);
    await expect(page.locator('.lfs-file')).toHaveCount(lfsStatus.files.length);
    await expect(page.locator('.lfs-file.pointer')).toContainText('video/intro.mp4');
    // Sin la herramienta no se ofrece descargar.
    await expect(page.locator('.lfs-pull')).toBeDisabled();
  });

  test('con git-lfs instalado, «Descargar archivos» lanza git lfs pull', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { lfsStatus: { ...lfsStatus, installed: true, hooksInstalled: true, version: 'git-lfs/3.6.1' } },
    });
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await expect(page.locator('.submodules-view .callout.warn')).toHaveCount(0);
    await page.locator('.lfs-pull').click();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.pull')).map((c) => c.payload.repo))
      .toEqual([REPO]);
  });

  test('en Cambios, un submódulo modificado se muestra como submódulo', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        status: {
          ...status,
          unstaged: [
            ...status.unstaged,
            { path: 'vendor/lib', index: 'unmodified', worktree: 'modified' },
          ],
          submodules: [
            { path: 'vendor/lib', commitChanged: false, modified: true, untracked: false },
          ],
        },
      },
    });
    await openMainRepo(page);

    await openRepoTab(page, /^Cambios/);
    const row = page.locator('.file-row.submodule');
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('vendor/lib');
    await expect(row.locator('.submodule-badge')).toHaveText('submódulo');
    await expect(row.locator('.submodule-badge')).toHaveAttribute(
      'title',
      'El submódulo tiene cambios sin guardar',
    );
    await expect(page.locator('.file-row', { hasText: 'README.md' })).not.toHaveClass(/submodule/);
  });

  test('muestra la rama configurada, ahead/behind y los submódulos anidados', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    const lib = page.locator('.submodule-row[aria-label="vendor/lib"]');
    await expect(lib.locator('.submodule-branch')).toContainText('main');
    // #278: sin ceros y sin repetir el ↓ que ya cuenta «Ver 2 commits nuevos».
    await expect(lib.locator('.submodule-tracking')).toHaveCount(0);
    await expect(lib.getByRole('button', { name: 'Ver 2 commits nuevos' })).toBeVisible();
    await expect(lib.locator('.submodule-nested')).toHaveCount(0);
    const nested = page.locator('.submodule-row[aria-label="vendor/lib/deps/core"]');
    await expect(nested.locator('.submodule-nested')).toHaveText('anidado');
  });

  test('añade un submódulo con asistente: valida la ruta y no hace commit', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await page.locator('.submodules-add').click();
    const dialog = page.getByRole('dialog', { name: 'Añadir un submódulo' });
    await dialog.getByLabel('URL del repositorio').fill('https://github.com/arka/src.git');
    // La ruta se propone a partir de la URL.
    await expect(dialog.getByLabel('Ruta en este repositorio')).toHaveValue('src');
    await dialog.getByRole('button', { name: 'Revisar' }).click();
    await expect(dialog).toContainText('Ya hay algo en esa ruta');
    await expect(dialog.getByRole('button', { name: 'Añadir submódulo' })).toBeDisabled();

    await dialog.getByRole('button', { name: 'Atrás' }).click();
    await dialog.getByLabel('Ruta en este repositorio').fill('vendor/src');
    await dialog.getByLabel('Rama (opcional)').fill('main');
    await dialog.getByRole('button', { name: 'Revisar' }).click();
    await expect(dialog.locator('.cmd-preview')).toContainText(
      'git submodule add -b main -- https://github.com/arka/src.git vendor/src',
    );
    await expect(dialog).toContainText('No se hace commit');
    await dialog.getByRole('button', { name: 'Añadir submódulo' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.add')).map((c) => c.payload))
      .toEqual([{ repo: REPO, url: 'https://github.com/arka/src.git', path: 'vendor/src', branch: 'main' }]);
    await expect(dialog).toHaveCount(0);
  });

  test('quitar un submódulo exige escribir su ruta y deja elegir qué se conserva', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await (await rowMenuItem(page, 'vendor/lib', 'Quitar el submódulo…')).click();
    const dialog = page.getByRole('dialog', { name: 'Quitar un submódulo' });
    await expect(dialog).toContainText('git submodule deinit -f -- vendor/lib');
    await dialog.getByText('Conservar los archivos en disco').click();
    await expect(dialog).toContainText('git rm --cached -- vendor/lib');
    await expect(dialog).not.toContainText('git submodule deinit');
    await dialog.getByRole('button', { name: 'Revisar' }).click();

    const confirm = dialog.getByRole('button', { name: 'Quitar submódulo' });
    await expect(confirm).toBeDisabled();
    await dialog.getByLabel('Ruta del submódulo').fill('vendor/li');
    await expect(confirm).toBeDisabled();
    await dialog.getByLabel('Ruta del submódulo').fill('vendor/lib');
    await confirm.click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.remove')).map((c) => c.payload))
      .toEqual([
        { repo: REPO, path: 'vendor/lib', keepFiles: true, keepGitmodules: false, confirm: 'vendor/lib' },
      ]);
  });

  test('actualizar al remoto enseña el rango de commits antes de mover el puntero', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await (await rowMenuItem(page, 'vendor/lib', 'Actualizar al remoto…')).click();
    const dialog = page.getByRole('dialog', { name: 'Actualizar vendor/lib al remoto' });
    await expect(dialog).toContainText(
      `De ${historyRows[1].hash.slice(0, 7)} a ${historyRows[0].hash.slice(0, 7)} (origin/main)`,
    );
    await expect(dialog.locator('.submodule-range li')).toHaveCount(submoduleRemote.commits.length);
    await dialog.getByRole('button', { name: 'Actualizar al remoto' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.updateRemote')).map((c) => c.payload))
      .toEqual([{ repo: REPO, path: 'vendor/lib' }]);
  });

  test('sin commits nuevos en el remoto no se ofrece actualizar', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { submoduleRemote: { ...submoduleRemote, to: submoduleRemote.from, commits: [] } },
    });
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await (await rowMenuItem(page, 'vendor/lib', 'Actualizar al remoto…')).click();
    const dialog = page.getByRole('dialog', { name: 'Actualizar vendor/lib al remoto' });
    await expect(dialog).toContainText('ya está en el último commit');
    await expect(dialog.getByRole('button', { name: 'Actualizar al remoto' })).toBeDisabled();
  });

  test('abre el submódulo en la terminal integrada', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await openRepoTab(page, 'Dependencias');
    await (await rowMenuItem(page, 'vendor/lib', 'Abrir en la terminal')).click();
    await expect(page.locator('#terminal-panel')).toHaveClass(/open/);
    await expect(page.locator('.terminal-tab').filter({ hasText: 'vendor/lib' })).toHaveCount(1);
  });

  test('en Cambios, la insignia del submódulo lleva a la pestaña Dependencias', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        status: {
          ...status,
          unstaged: [
            ...status.unstaged,
            { path: 'vendor/lib', index: 'unmodified', worktree: 'modified' },
          ],
          submodules: [
            { path: 'vendor/lib', commitChanged: true, modified: false, untracked: false },
          ],
        },
      },
    });
    await openMainRepo(page);

    await openRepoTab(page, /^Cambios/);
    await page.locator('.file-row.submodule .submodule-link').click();
    await expect(page.getByRole('tab', { name: 'Dependencias' })).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.submodule-row')).toHaveCount(submodules.length);
  });

  test('un cambio de puntero en el diff de un commit enlaza al submódulo', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        commitFileDiff:
          'diff --git a/vendor/lib b/vendor/lib\nindex 1111111..2222222 160000\n--- a/vendor/lib\n+++ b/vendor/lib\n@@ -1 +1 @@\n-Subproject commit aaaaaaa1111111111111111111111111111111111\n+Subproject commit bbbbbbb2222222222222222222222222222222222\n',
      },
    });
    await openMainRepo(page);

    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');
    await page.locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' }).first().click();
    const pointer = page.locator('.submodule-pointer');
    await expect(pointer).toContainText('Cambio de puntero de submódulo: aaaaaaa → bbbbbbb');
    await pointer.getByRole('button', { name: 'Ver en Dependencias' }).click();
    await expect(page.getByRole('tab', { name: 'Dependencias' })).toHaveAttribute('aria-selected', 'true');
  });
});
