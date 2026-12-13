import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { PNG_AFTER, PNG_BEFORE, SVG_ICON, status } from '../helpers/fixtures';
import type { TauriMockOptions } from '../helpers/tauri-mock';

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

const binaryPatch = (old: string, next: string) =>
  `diff --git a/${next} b/${next}\nindex 1111111..2222222 100644\nBinary files ${old} and b/${next} differ\n`;

/** Abre el detalle del primer commit y el diff de un archivo con el parche indicado. */
async function openCommitDiff(page: Page, patch: string): Promise<void> {
  await gotoProjects(page, { fixtures: { commitFileDiff: patch } });
  await openMainRepo(page);
  const graph = page.locator('.graph-scroll');
  await graph.focus();
  await graph.press('ArrowDown');
  await page.locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' }).first().click();
  // #365: el diff se abre en el área central, sobre el grafo.
  await expect(page.locator('.file-stage')).toBeVisible();
}

const viewer = (page: Page) => page.locator('.blob-viewer');

test.describe('F-37 E2E · Visor de imágenes y binarios en el diff', () => {
  test('una imagen modificada muestra antes y después con dimensiones y cortinilla', async ({
    page,
  }) => {
    await openCommitDiff(page, binaryPatch('a/assets/logo.png', 'assets/logo.png'));

    await expect(viewer(page)).toHaveCount(1);
    await expect(viewer(page).locator('.blob-viewer-path')).toHaveText('assets/logo.png');
    const images = viewer(page).locator('img.blob-image');
    await expect(images).toHaveCount(2);
    await expect(images.nth(0)).toHaveAttribute('src', `data:image/png;base64,${PNG_BEFORE}`);
    await expect(images.nth(1)).toHaveAttribute('src', `data:image/png;base64,${PNG_AFTER}`);
    await expect(images.nth(0)).toHaveAttribute('loading', 'lazy');
    // La imagen se decodifica de verdad (no es un binario pintado como texto).
    await expect
      .poll(() => images.nth(1).evaluate((img: HTMLImageElement) => img.naturalWidth))
      .toBe(64);
    await expect(viewer(page).locator('.blob-meta').nth(0)).toContainText('PNG · 48 × 32 · 112 B');
    await expect(viewer(page).locator('.blob-meta').nth(1)).toContainText('PNG · 64 × 32 · 134 B');
    await expect(viewer(page).locator('.blob-meta').nth(1)).toContainText('5d6e7f8');
    // Sin «Sin cambios de texto»: el visor sustituye al aviso.
    await expect(page.locator('.file-stage')).not.toContainText('Sin cambios de texto');

    const sides = await calls(page, 'vc.blob');
    expect(sides.map((c) => (c.payload.side as { kind: string }).kind)).toEqual(['rev', 'rev']);
    expect(String((sides[0].payload.side as { rev: string }).rev)).toMatch(/\^$/);

    // Cortinilla: las dos versiones superpuestas con un control deslizante accesible.
    await viewer(page).getByRole('button', { name: 'Cortinilla' }).click();
    await expect(viewer(page).getByRole('button', { name: 'Cortinilla' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    const range = viewer(page).getByRole('slider', { name: 'Posición de la cortinilla' });
    await expect(range).toHaveValue('50');
    await range.focus();
    await range.press('ArrowRight');
    await expect(range).toHaveValue('51');
    await expect(viewer(page).locator('.blob-curtain-after')).toHaveAttribute(
      'style',
      /inset\(0 0 0 51%\)/,
    );
  });

  test('un SVG añadido se muestra con <img> y placeholder para el lado anterior', async ({
    page,
  }) => {
    await openCommitDiff(
      page,
      'diff --git a/assets/new.svg b/assets/new.svg\nnew file mode 100644\nindex 0000000..2222222\n--- /dev/null\n+++ b/assets/new.svg\n@@ -0,0 +1 @@\n+<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"/>\n',
    );
    await expect(viewer(page).locator('.blob-side.missing')).toContainText(
      'No existía: archivo añadido',
    );
    const img = viewer(page).locator('img.blob-image');
    await expect(img).toHaveCount(1);
    await expect(img).toHaveAttribute('src', `data:image/svg+xml;base64,${SVG_ICON}`);
    // Nunca se inserta el SVG en el DOM.
    await expect(viewer(page).locator('svg circle')).toHaveCount(0);
    // Solo se pide el lado nuevo: el anterior no existe según el parche.
    await expect.poll(async () => (await calls(page, 'vc.blob')).length).toBe(1);
    // El diff de texto del SVG sigue debajo.
    await expect(page.locator('.file-stage .diff')).toContainText('<svg');
  });

  test('una imagen demasiado grande avisa y se abre en el visor del sistema', async ({ page }) => {
    await openCommitDiff(page, binaryPatch('/dev/null', 'assets/huge.png'));
    const warning = viewer(page).locator('.blob-too-large');
    await expect(warning).toContainText('supera el límite de vista previa (10 MB)');
    await expect(viewer(page).locator('img')).toHaveCount(0);
    await warning.getByRole('button', { name: /Abrir la versión «Después»/ }).click();
    await expect
      .poll(async () => (await calls(page, 'shell.openBlob')).map((c) => c.payload.path))
      .toEqual(['assets/huge.png']);
  });

  test('un puntero de Git LFS muestra OID y tamaño en lugar del contenido', async ({ page }) => {
    await openCommitDiff(
      page,
      'diff --git a/media/video.psd b/media/video.psd\nindex 1111111..2222222 100644\n--- a/media/video.psd\n+++ b/media/video.psd\n@@ -1,3 +1,3 @@\n version https://git-lfs.github.com/spec/v1\n-oid sha256:4d7a2146\n+oid sha256:9f86d081\n-size 1048576\n+size 2097152\n',
    );
    const cards = viewer(page).locator('.blob-lfs');
    await expect(cards).toHaveCount(2);
    await expect(cards.nth(0)).toContainText('sha256:4d7a2146');
    await expect(cards.nth(0)).toContainText('1 MB');
    await expect(cards.nth(1)).toContainText('2 MB');
    await expect(viewer(page)).toContainText('Puntero de Git LFS');
  });

  test('en Cambios un binario desconocido muestra tamaño, hash y MIME sin contenido', async ({
    page,
  }) => {
    const options: TauriMockOptions = {
      fixtures: {
        status: {
          ...status,
          unstaged: [
            ...status.unstaged,
            { path: 'assets/model.bin', index: 'unmodified', worktree: 'modified' },
            { path: 'assets/logo.png', index: 'unmodified', worktree: 'modified' },
          ],
        },
        binaryPaths: ['assets/model.bin', 'assets/logo.png'],
      },
    };
    await gotoProjects(page, options);
    await openMainRepo(page);
    await page.getByRole('tab', { name: /^Cambios/ }).click();

    await page.locator('.file-row', { hasText: 'model.bin' }).click();
    const table = viewer(page).locator('.blob-binary-table');
    await expect(table).toContainText('2 KB');
    await expect(table).toContainText('3.5 KB');
    await expect(table).toContainText('(+1.5 KB)');
    await expect(table).toContainText('0f1e2d3');
    await expect(table).toContainText('application/octet-stream');
    await expect(viewer(page)).toContainText('Archivo binario: no se muestra su contenido.');
    await expect(viewer(page).locator('img')).toHaveCount(0);
    const sides = (await calls(page, 'vc.blob')).map((c) => (c.payload.side as { kind: string }).kind);
    expect(sides).toEqual(['index', 'workTree']);

    // Una imagen sin preparar: índice → disco.
    await page.locator('.file-row', { hasText: 'logo.png' }).click();
    await expect(viewer(page).locator('img.blob-image')).toHaveCount(2);
    await expect(viewer(page).locator('.blob-viewer-path')).toHaveText('assets/logo.png');
  });

  test('el visor no tiene infracciones de accesibilidad en tema claro ni oscuro', async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openCommitDiff(page, binaryPatch('a/assets/logo.png', 'assets/logo.png'));
    await expect(viewer(page).locator('img.blob-image')).toHaveCount(2);
    for (const theme of ['dark', 'light']) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      await expectNoSeriousViolations(page, '.blob-viewer');
    }
    await viewer(page).getByRole('button', { name: 'Cortinilla' }).click();
    await expectNoSeriousViolations(page, '.blob-viewer');
  });
});
