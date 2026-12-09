import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { installTauriMock } from '../helpers/tauri-mock';
import { REPO, lfsStatus, status } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

const OID_A = '4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393';
const OID_B = '9e2f001ab3aa2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393';

/** F-26.12: objetos con OID completo; uno en caché tras un `fetch`. */
const lfsReady = {
  ...lfsStatus,
  installed: true,
  hooksInstalled: true,
  version: 'git-lfs/3.6.1',
  files: [
    { path: 'assets/logo.psd', oid: OID_A, downloaded: true, size: 12_582_912, cached: true },
    { path: 'video/intro.mp4', oid: OID_B, downloaded: false, size: 47_185_920, cached: false },
    { path: 'video/outro.mp4', oid: OID_B.replace('9e2f', '7c1d'), downloaded: false, size: 1024, cached: true },
  ],
};

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
      ).__ARKA_E2E__.calls.filter((call) => call.type === t),
    type,
  );
}

async function openDeps(page: Page, fixtures: Record<string, unknown>) {
  await gotoProjects(page, { fixtures });
  await openMainRepo(page);
  await page.getByRole('tab', { name: 'Dependencias' }).click();
  await expect(page.locator('.deps-view')).toBeVisible();
}

async function expectAccessible(page: Page, scope: string) {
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

test.describe('F-26.12–F-26.16 E2E · Git LFS (#206)', () => {
  test('tabla de objetos con OID, tamaño y estado; pull y fetch por ruta y para todo', async ({ page }) => {
    await openDeps(page, { lfsStatus: lfsReady });

    const rows = page.locator('.lfs-objects .lfs-file');
    await expect(rows).toHaveCount(3);
    const logo = rows.filter({ hasText: 'assets/logo.psd' });
    await expect(logo.locator('.lfs-oid')).toHaveText(OID_A.slice(0, 12));
    await expect(logo.locator('.lfs-oid')).toHaveAttribute('title', OID_A);
    await expect(logo.locator('.lfs-state')).toHaveText('descargado');
    await expect(logo.getByRole('button')).toHaveCount(0);
    const intro = rows.filter({ hasText: 'video/intro.mp4' });
    await expect(intro).toHaveClass(/pointer/);
    await expect(intro.locator('.lfs-state')).toHaveText('puntero');
    await expect(rows.filter({ hasText: 'video/outro.mp4' }).locator('.lfs-state')).toHaveText('en caché');

    await intro.getByRole('button', { name: 'Traer video/intro.mp4 sin aplicarlo' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.fetch')).map((c) => c.payload))
      .toEqual([{ repo: REPO, include: 'video/intro.mp4' }]);
    await intro.getByRole('button', { name: 'Descargar video/intro.mp4' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.pull')).map((c) => c.payload))
      .toEqual([{ repo: REPO, include: 'video/intro.mp4' }]);

    await page.locator('.lfs-fetch').click();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.fetch')).map((c) => c.payload.include ?? null))
      .toEqual(['video/intro.mp4', null]);
    await expect(page.locator('.submodules-view .callout.warn')).toHaveCount(0);
  });

  test('comprobar integridad muestra el resultado y los problemas', async ({ page }) => {
    await openDeps(page, {
      lfsStatus: lfsReady,
      lfsFsck: {
        ok: false,
        issues: [{ scope: 'objects', kind: 'corruptObject', detail: 'video/intro.mp4 (9e2f) is corrupt' }],
        output: '',
      },
    });
    await page.locator('.lfs-fsck').click();
    const result = page.locator('.lfs-fsck-result');
    await expect(result).toHaveClass(/bad/);
    await expect(result).toContainText('1 problema de integridad');
    await expect(result.locator('.lfs-fsck-issues li')).toContainText('objects: corruptObject');
    expect(await calls(page, 'vc.lfs.fsck')).toHaveLength(1);
    await result.getByRole('button', { name: 'Cerrar' }).click();
    await expect(result).toHaveCount(0);
  });

  test('sin los hooks ofrece «Activar Git LFS» con git lfs install --local', async ({ page }) => {
    await openDeps(page, { lfsStatus: { ...lfsReady, hooksInstalled: false } });
    await expect(page.locator('.submodules-view .callout.warn')).toContainText(
      'Git LFS no está activado en este repositorio.',
    );
    await page.locator('.lfs-install-hooks').click();
    const wizard = page.getByRole('dialog', { name: 'Configurar Git LFS' });
    await expect(wizard.getByRole('checkbox', { name: 'Activar Git LFS en este repositorio' })).toBeChecked();
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard.locator('.cmd-preview')).toHaveText(['git lfs install --local']);
  });

  test('sin git-lfs todas las acciones quedan deshabilitadas con enlace para instalarlo', async ({ page }) => {
    await openDeps(page, { lfsStatus: { ...lfsReady, installed: false, hooksInstalled: false, version: null } });
    await expect(page.locator('.submodules-view .callout.warn')).toHaveCount(1);
    for (const action of ['.lfs-pull', '.lfs-fetch', '.lfs-fsck', '.lfs-pull-one', '.lfs-fetch-one']) {
      for (const button of await page.locator(action).all()) await expect(button).toBeDisabled();
    }
    await page.locator('.lfs-install-link').click();
    await expect
      .poll(async () => (await calls(page, 'shell.openExternal')).map((c) => c.payload.url))
      .toEqual(['https://git-lfs.com']);
  });

  test('en Cambios, las rutas de LFS llevan la insignia «LFS»', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        lfsStatus: lfsReady,
        status: {
          ...status,
          unstaged: [...status.unstaged, { path: 'assets/logo.psd', index: 'unmodified', worktree: 'modified' }],
        },
      },
    });
    await openMainRepo(page);
    await page.getByRole('tab', { name: /^Cambios/ }).click();
    const row = page.locator('.file-row', { hasText: 'assets/logo.psd' });
    await expect(row.locator('.lfs-badge')).toHaveText('LFS');
    await expect(page.locator('.file-row', { hasText: 'README.md' }).locator('.lfs-badge')).toHaveCount(0);
  });

  test('el diff de un puntero LFS muestra OID y tamaño antes y después', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    // Con los lados del blob, el visor de F-37 muestra el puntero; el bloque de F-26.12 es solo el
    // respaldo cuando no hay visor, así que no se duplica.
    const lfsBlob = (oid: string, size: number, shortHash: string) => ({
      path: 'assets/logo.psd',
      exists: true,
      size: 131,
      mime: 'image/vnd.adobe.photoshop',
      kind: 'lfsPointer',
      shortHash,
      lfs: { oid: `sha256:${oid}`, size },
    });
    await gotoProjects(page, {
      fixtures: {
        commitFileDiff:
          'diff --git a/assets/logo.psd b/assets/logo.psd\nindex 1111111..2222222 100644\n--- a/assets/logo.psd\n+++ b/assets/logo.psd\n' +
          `@@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:${OID_A}\n-size 1500\n+oid sha256:${OID_B}\n+size 2048\n`,
        blobs: {
          'rev^|assets/logo.psd': lfsBlob(OID_A, 1500, '1111111'),
          'rev|assets/logo.psd': lfsBlob(OID_B, 2048, '2222222'),
        },
      },
    });
    await openMainRepo(page);
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');
    await page.locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' }).first().click();
    const cards = page.locator('.blob-viewer .blob-lfs');
    await expect(cards).toHaveCount(2);
    await expect(cards.nth(0)).toContainText(`sha256:${OID_A.slice(0, 8)}`);
    await expect(cards.nth(0)).toContainText('1.5 KB');
    await expect(cards.nth(1)).toContainText('2 KB');
    await expect(page.locator('.blob-viewer')).toContainText('Puntero de Git LFS');
    await expect(page.locator('.lfs-pointer-diff')).toHaveCount(0);
    await expectAccessible(page, '.blob-viewer');
  });

  test('la sección LFS es accesible en ambos temas', async ({ page }) => {
    // Sin transiciones: al cambiar de tema, axe mediría colores a mitad de la transición.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openDeps(page, { lfsStatus: { ...lfsReady, hooksInstalled: false } });
    await page.locator('.lfs-fsck').click();
    await expect(page.locator('.lfs-fsck-result')).toBeVisible();
    await expectAccessible(page, '.submodules-section:has(#lfs-title)');
  });
});

test.describe('F-26.15 E2E · Clonar sin objetos LFS (#206)', () => {
  test('desactivar «Descargar objetos LFS» envía skipLfs y lo refleja el comando', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await installTauriMock(page, { fixtures: { cloneStepMs: 50 } });
    await page.goto('/');
    await expect(page.locator('.home')).toBeVisible();
    await page.locator('.dash-new').click();
    await page.getByRole('menuitem', { name: 'Clonar' }).click();
    const dialog = page.getByRole('dialog', { name: 'Clonar un repositorio' });
    await dialog.getByRole('radio', { name: /GitLab/ }).click();
    await dialog.getByRole('button', { name: 'Siguiente →' }).click();
    await dialog.getByLabel('Buscar repositorio').fill('infra');
    await dialog.locator('.clone-repo', { hasText: 'ana-e2e/infra' }).click();
    await dialog.locator('details summary').click();
    const toggle = dialog.getByLabel('Descargar objetos LFS');
    await expect(toggle).toBeChecked();
    await toggle.uncheck();
    await expect(dialog.locator('.clone-lfs-hint')).toContainText('GIT_LFS_SKIP_SMUDGE=1');
    await expect(dialog.locator('.cmd-preview')).toContainText('GIT_LFS_SKIP_SMUDGE=1 git clone');
    await expectAccessible(page, '[role="dialog"]');
    await dialog.getByRole('button', { name: 'Elegir…' }).click();
    await dialog.getByRole('button', { name: 'Clonar', exact: true }).click();
    await expect.poll(async () => (await calls(page, 'workspace.clone')).length).toBe(1);
    expect((await calls(page, 'workspace.clone'))[0].payload).toMatchObject({ skipLfs: true });
  });
});
