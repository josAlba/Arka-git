import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { REPO, ignorePreview, status } from '../helpers/fixtures';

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

const withUntracked = {
  ...status,
  unstaged: [
    ...status.unstaged,
    { path: 'logs/app.log', index: 'untracked', worktree: 'untracked' },
  ],
};

async function openChanges(page: Page, fixtures: Record<string, unknown> = {}) {
  await gotoProjects(page, { fixtures: { status: withUntracked, ...fixtures } });
  await openMainRepo(page);
  await page.getByRole('tab', { name: /^Cambios/ }).click();
}

test.describe('F-27 E2E · Ignorar desde Cambios', () => {
  test('el menú contextual ofrece las cuatro opciones', async ({ page }) => {
    await openChanges(page);
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    const menu = page.getByRole('menu', { name: 'Ignorar logs/app.log' });
    await expect(menu.getByRole('menuitem')).toHaveText([
      'Ignorar este archivo',
      'Ignorar todos los *.log',
      'Ignorar la carpeta',
      'Excluir solo en local',
    ]);
    // En la raíz no hay carpeta que ignorar.
    await page.locator('.ctx-backdrop').click();
    await page
      .locator('.file-row', { hasText: 'README.md' })
      .getByRole('button', { name: 'Ignorar…' })
      .click();
    await expect(
      page.getByRole('menu', { name: 'Ignorar README.md' }).getByRole('menuitem'),
    ).toHaveText(['Ignorar este archivo', 'Ignorar todos los *.md', 'Excluir solo en local']);
  });

  test('previsualiza la línea y el archivo y confirma', async ({ page }) => {
    await openChanges(page);
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar todos los *.log' }).click();

    const wizard = page.getByRole('dialog', { name: 'Ignorar por extensión' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.ignore-file')).toHaveText('.gitignore');
    await expect(wizard.locator('.cmd-preview')).toHaveText(ignorePreview.pattern);
    await wizard.getByRole('button', { name: 'Ignorar', exact: true }).click();
    await expect(wizard).toBeHidden();

    const added = await calls(page, 'vc.ignore.add');
    expect(added.map((c) => c.payload)).toEqual([
      { repo: REPO, path: 'logs/app.log', kind: 'extension', target: 'gitignore', untrack: false },
    ]);
  });

  test('«Excluir solo en local» escribe en .git/info/exclude', async ({ page }) => {
    await openChanges(page, {
      ignorePreview: { ...ignorePreview, pattern: '/logs/app.log', file: '.git/info/exclude' },
    });
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Excluir solo en local' }).click();
    const wizard = page.getByRole('dialog', { name: 'Excluir solo en este clon' });
    await expect(wizard.locator('.ignore-file')).toHaveText('.git/info/exclude');
    await wizard.getByRole('button', { name: 'Ignorar', exact: true }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.ignore.add')).map((c) => c.payload.target))
      .toEqual(['exclude']);
  });

  test('si ya tiene seguimiento ofrece git rm --cached con confirmación', async ({ page }) => {
    await openChanges(page, {
      ignorePreview: {
        ...ignorePreview,
        pattern: '/README.md',
        tracked: true,
        affected: 'README.md',
      },
    });
    await page.locator('.file-row', { hasText: 'README.md' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar este archivo' }).click();
    const wizard = page.getByRole('dialog', { name: 'Ignorar el archivo' });
    await expect(wizard.locator('.callout.warn')).toContainText('Git ya sigue esta ruta');
    await wizard.getByText('Dejar de seguirla (git rm --cached)').click();
    await expect(wizard.locator('.cmd-preview').last()).toHaveText(
      'git rm --cached -r -- README.md',
    );
    await wizard.getByRole('button', { name: 'Ignorar y dejar de seguir' }).click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.ignore.add')).map((c) => c.payload.untrack))
      .toEqual([true]);
  });

  test('una regla ya presente no se puede volver a añadir', async ({ page }) => {
    await openChanges(page, { ignorePreview: { ...ignorePreview, alreadyPresent: true } });
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar todos los *.log' }).click();
    const wizard = page.getByRole('dialog', { name: 'Ignorar por extensión' });
    await expect(wizard.locator('.callout.info')).toContainText('ya está en el archivo');
    await expect(wizard.getByRole('button', { name: 'Ignorar', exact: true })).toBeDisabled();
  });

  test('deja elegir el .gitignore de la carpeta y avisa si ya está ignorado', async ({ page }) => {
    await openChanges(page, {
      ignorePreview: {
        ...ignorePreview,
        ignoredBy: { file: 'logs/.gitignore', line: 2, pattern: '*.log' },
      },
    });
    await page.locator('.file-row', { hasText: 'logs/app.log' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar todos los *.log' }).click();
    const wizard = page.getByRole('dialog', { name: 'Ignorar por extensión' });
    await expect(wizard.locator('.ignore-already-ignored')).toContainText(
      'Ya está ignorado por «*.log» (logs/.gitignore, línea 2).',
    );
    await expect(wizard.locator('.ignore-file')).toHaveText('.gitignore');
    await wizard.getByRole('button', { name: 'Carpeta del archivo' }).click();
    await expect(wizard.locator('.ignore-file')).toHaveText('logs/.gitignore');
    await wizard.getByRole('button', { name: 'Ignorar', exact: true }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.ignore.add')).map((c) => c.payload.target))
      .toEqual(['folder-gitignore']);
  });

  test('un archivo de la raíz no ofrece el .gitignore de carpeta', async ({ page }) => {
    await openChanges(page);
    await page.locator('.file-row', { hasText: 'README.md' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Ignorar este archivo' }).click();
    const wizard = page.getByRole('dialog', { name: 'Ignorar el archivo' });
    await expect(wizard.locator('.ignore-scope')).toHaveCount(0);
    await wizard.getByRole('button', { name: 'Formato de los patrones' }).click();
    await expect
      .poll(async () => (await calls(page, 'shell.openExternal')).map((c) => c.payload.url))
      .toEqual(['https://git-scm.com/docs/gitignore#_pattern_format']);
  });

  test('el editor guarda el texto exacto y previsualiza cada patrón', async ({ page }) => {
    await openChanges(page);
    await page.locator('.rules-edit-btn').click();
    const editor = page.getByRole('dialog', { name: 'Editar .gitignore' });
    const textarea = editor.getByLabel('Contenido del archivo');
    await expect(textarea).toHaveValue('# build\n/target/\n\n*.log\n!keep.log\n');
    await expect(editor.locator('.rules-line.rule-comment')).toHaveText(['1# build']);
    await expect(editor.locator('.rules-line.rule-negation')).toContainText('!keep.log');

    await editor.locator('.rules-preview-btn').click();
    await expect(editor.locator('.rules-line', { hasText: '*.log' }).locator('.rules-matches summary')).toHaveText(
      '2 archivos',
    );

    // Comentarios y líneas en blanco se guardan tal cual.
    const text = '# build\n/target/\n\n# logs\n*.log\n\n';
    await textarea.fill(text);
    await editor.locator('.rules-save').click();
    await expect
      .poll(async () => (await calls(page, 'vc.rules.save')).map((c) => c.payload))
      .toEqual([{ repo: REPO, file: '.gitignore', content: text }]);
  });

  test('el editor crea un .gitattributes que no existe', async ({ page }) => {
    await openChanges(page);
    await page.locator('.rules-edit-btn').click();
    const editor = page.getByRole('dialog', { name: 'Editar .gitignore' });
    await editor.getByRole('button', { name: '.gitattributes' }).click();
    const attrs = page.getByRole('dialog', { name: 'Editar .gitattributes' });
    await expect(attrs.locator('.rules-new')).toContainText('se creará al guardar');
    await attrs.getByLabel('Contenido del archivo').fill('*.psd filter=lfs diff=lfs merge=lfs -text\n');
    await expect(attrs.locator('.rules-line.rule-attr')).toHaveCount(1);
    await attrs.locator('.rules-save').click();
    await expect
      .poll(async () => (await calls(page, 'vc.rules.save')).map((c) => c.payload.file))
      .toEqual(['.gitattributes']);
  });

  test('detecta archivos con seguimiento ya ignorados y los deja de seguir tras confirmar', async ({
    page,
  }) => {
    await openChanges(page);
    await page.locator('.rules-edit-btn').click();
    const editor = page.getByRole('dialog', { name: 'Editar .gitignore' });
    const tracked = editor.locator('.rules-tracked');
    await expect(tracked.locator('.rules-tracked-list li')).toHaveCount(2);
    // Desmarca uno: solo se deja de seguir el otro.
    await tracked.getByText('target/stale.bin').click();
    await tracked.locator('.rules-untrack').click();

    const wizard = page.getByRole('dialog', { name: 'Dejar de seguir archivos' });
    await expect(wizard.locator('.cmd-preview')).toHaveText('git rm --cached -r -- logs/old.log');
    expect(await calls(page, 'vc.ignore.untrack')).toHaveLength(0);
    await wizard.getByRole('button', { name: 'Dejar de seguir', exact: true }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.ignore.untrack')).map((c) => c.payload))
      .toEqual([{ repo: REPO, paths: ['logs/old.log'] }]);
  });
});
