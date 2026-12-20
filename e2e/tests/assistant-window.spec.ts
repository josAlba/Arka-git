import { expect, test, type Page } from '@playwright/test';

import { repoPath } from '../helpers/app';
import { fixtures } from '../helpers/fixtures';
import { installTauriMock } from '../helpers/tauri-mock';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

const calls = (page: Page) =>
  page.evaluate(
    () =>
      (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls,
  );

const aiReady = {
  activeProvider: 'openrouter',
  providers: [
    {
      kind: 'openrouter',
      label: 'OpenRouter',
      recommended: true,
      defaultModel: 'openrouter/free',
      keyUrl: 'https://openrouter.example/keys',
      keyPrefix: 'sk-or-',
      description: 'OpenRouter',
      configured: true,
      model: 'openrouter/free',
    },
  ],
  language: 'es',
  conventionalCommits: true,
};

const isoDaysAgo = (days: number) => {
  const d = new Date();
  d.setHours(10, 0, 0, 0);
  d.setDate(d.getDate() - days);
  return d.toISOString();
};

const conversation = (id: string, title: string, daysAgo: number, archived = false) => ({
  id,
  repo: repoPath(),
  title,
  createdAt: isoDaysAgo(daysAgo),
  updatedAt: isoDaysAgo(daysAgo),
  messages: [
    { role: 'user', content: title },
    { role: 'assistant', content: 'Respuesta guardada' },
  ],
  attachments: [],
  archived,
});

test.describe('#392 · ventana del asistente con columna de conversaciones', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 820 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await installTauriMock(page, {
      fixtures: {
        ...fixtures,
        aiSettings: aiReady,
        chatFindings: [
          {
            kind: 'bug',
            title: 'Cierre duplicado',
            detail: 'Se cierra dos veces.',
            file: 'src/a.rs',
            line: 10,
          },
        ],
        chatReply: 'Respuesta en ventana.',
        chatHistory: [
          conversation('hoy', 'Hoy conv', 0),
          conversation('semana', 'Semana conv', 3),
          conversation('vieja', 'Vieja conv', 30),
          conversation('archivada', 'Archivada conv', 2, true),
        ],
      },
    });
    await page.goto('/?assistant=' + encodeURIComponent(repoPath()));
    await expect(page.locator('.detached-assistant .assistant-panel')).toBeVisible();
  });

  test('la ventana separa la cabecera y el historial de la conversación', async ({ page }) => {
    const head = await page.locator('.assistant-head').boundingBox();
    const sidebar = await page.locator('.assistant-sidebar').boundingBox();
    const main = await page.locator('.assistant-main').boundingBox();
    expect(sidebar!.y).toBeGreaterThan(head!.y + head!.height);
    expect(main!.x).toBeGreaterThan(sidebar!.x + sidebar!.width);
  });

  test('la apertura animada respeta la preferencia de movimiento reducido', async ({ page }) => {
    await page.setViewportSize({ width: 520, height: 780 });
    const sidebar = page.locator('.assistant-sidebar');
    const toggle = page.locator('.assistant-history-toggle');
    await expect(sidebar).toBeHidden();
    await expect(sidebar).toHaveCSS('transition-duration', '0s');
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await toggle.click();
    await expect(sidebar).toBeVisible();
    await expect(sidebar).not.toHaveCSS('transition-duration', '0s');
    await page.locator('.assistant-scrim').click({ position: { x: 470, y: 80 } });
    await expect(sidebar).toBeHidden();
  });

  test('el historial deja libre el chat al estrechar y se cierra al elegir una conversación', async ({ page }) => {
    const sidebar = page.locator('.assistant-sidebar');
    const toggle = page.locator('.assistant-history-toggle');
    await expect(sidebar).toBeVisible();
    for (const [width, height] of [[520, 780], [360, 420]]) {
      await page.setViewportSize({ width, height });
      await expect(sidebar).toBeHidden();
      await page.locator('.assistant-input').click();
      await toggle.click();
      await expect(toggle).toHaveAttribute('aria-expanded', 'true');
      await sidebar.locator('.assistant-history-load').first().click();
      await expect(sidebar).toBeHidden();
      await page.locator('.assistant-input').fill('git');
      await toggle.click();
      await page.keyboard.press('Escape');
      await expect(sidebar).toBeHidden();
      await expect(page.locator('.assistant-input')).toHaveValue('git');
    }
    await page.setViewportSize({ width: 1280, height: 820 });
    await expect(sidebar).toBeVisible();
  });

  test('agrupa por fecha, resalta la activa, renombra, archiva y borra con confirmación', async ({ page }) => {
    const sidebar = page.locator('.assistant-sidebar');
    await expect(sidebar).toBeVisible();
    await expect(sidebar.getByRole('button', { name: 'Nueva conversación' })).toBeVisible();
    await expect(sidebar.locator('.assistant-group-head')).toHaveText([
      'Hoy',
      'Últimos 7 días',
      'Anteriores',
    ]);
    const archivedToggle = sidebar.locator('.assistant-archived-toggle');
    await expect(archivedToggle).toContainText('Archivadas (1)');
    expect(await archivedToggle.evaluate((el) => {
      const panel = el.closest('.assistant-sidebar')!;
      return Math.abs(el.getBoundingClientRect().bottom - panel.getBoundingClientRect().bottom) < 2;
    })).toBe(true);

    // Cargar una conversación la marca como activa.
    await sidebar.locator('.assistant-history-load', { hasText: 'Semana conv' }).click();
    await expect.poll(async () =>
      (await calls(page)).some((c) => c.type === 'assistant.historyGet' && c.payload.id === 'semana'),
    ).toBe(true);
    const activeItem = sidebar.locator('.assistant-history-item.active');
    await expect(activeItem).toContainText('Semana conv');

    // Menú «…» → renombrar.
    await activeItem.locator('.assistant-item-menu-btn').click();
    await activeItem.getByRole('menuitem', { name: 'Renombrar' }).click();
    const renameInput = activeItem.locator('.assistant-rename-input');
    await expect(renameInput).toHaveValue('Semana conv');
    await renameInput.fill('Semana renombrada');
    await renameInput.press('Enter');
    await expect.poll(async () =>
      (await calls(page)).find((c) => c.type === 'assistant.historyRename')?.payload,
    ).toEqual({ repo: repoPath(), id: 'semana', title: 'Semana renombrada' });
    await expect(sidebar.locator('.assistant-history-load', { hasText: 'Semana renombrada' })).toBeVisible();

    // Archivar la quita de la lista activa y suma al contador.
    const item = sidebar.locator('.assistant-history-item', { hasText: 'Semana renombrada' });
    await item.locator('.assistant-item-menu-btn').click();
    await item.getByRole('menuitem', { name: 'Archivar' }).click();
    await expect.poll(async () =>
      (await calls(page)).find((c) => c.type === 'assistant.historyArchive')?.payload,
    ).toEqual({ repo: repoPath(), id: 'semana', archived: true });
    await expect(sidebar.locator('.assistant-history-load', { hasText: 'Semana renombrada' })).toHaveCount(0);
    await expect(archivedToggle).toContainText('Archivadas (2)');

    // Ver archivadas y borrar una pide confirmación.
    await archivedToggle.click();
    await expect(sidebar.locator('.assistant-group-head')).toHaveText('Archivadas');
    const archivedItem = sidebar.locator('.assistant-history-item', { hasText: 'Archivada conv' });
    await archivedItem.locator('.assistant-item-menu-btn').click();
    await archivedItem.getByRole('menuitem', { name: 'Quitar' }).click();
    const dialog = page.getByRole('dialog', { name: '¿Borrar la conversación?' });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText('Archivada conv');
    await dialog.locator('.confirm-danger').click();
    await expect.poll(async () =>
      (await calls(page)).some((c) => c.type === 'assistant.historyDelete' && c.payload.id === 'archivada'),
    ).toBe(true);
    await expect(sidebar.locator('.assistant-history-load', { hasText: 'Archivada conv' })).toHaveCount(0);
  });

  test('la cabecera de la ventana tiene pantalla completa, no separar, y la respuesta con hallazgos va en dos columnas', async ({ page }) => {
    const head = page.locator('.assistant-head');
    await expect(head.locator('.assistant-detach')).toHaveCount(0);
    const fullscreen = head.locator('.assistant-fullscreen');
    await expect(fullscreen).toHaveAttribute('aria-label', 'Pantalla completa');
    await fullscreen.click();
    await expect.poll(async () =>
      (await calls(page)).find((c) => c.type === 'shell.assistantFullscreen')?.payload,
    ).toEqual({ repo: repoPath(), fullscreen: true });
    await expect(fullscreen).toHaveAttribute('aria-label', 'Salir de pantalla completa');
    await fullscreen.click();
    await expect.poll(async () =>
      (await calls(page)).filter((c) => c.type === 'shell.assistantFullscreen').length,
    ).toBe(2);

    // Con hallazgos, la conversación y el resumen se reparten en dos columnas.
    await page.locator('.assistant-input').fill('Explica esto');
    await page.locator('.assistant-input').press('Enter');
    await expect(page.locator('.assistant-findings')).toBeVisible();
    await expect(page.locator('.assistant-findings .finding-group.finding-bug')).toContainText('Bugs');
    const boxes = await page.evaluate(() => {
      const rect = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
      return {
        sidebar: rect('.assistant-sidebar'),
        main: rect('.assistant-main'),
        findings: rect('.assistant-findings'),
      };
    });
    expect(boxes.sidebar.right).toBeLessThanOrEqual(boxes.main.left + 1);
    expect(boxes.main.right).toBeLessThanOrEqual(boxes.findings.left + 1);
    expect(boxes.findings.width).toBeGreaterThan(200);

    // Redimensionar con teclado y recordar el ancho.
    const resize = page.locator('.assistant-findings-resize');
    const before = Number(await resize.getAttribute('aria-valuenow'));
    await resize.focus();
    await page.keyboard.press('ArrowLeft');
    await expect.poll(async () => Number(await resize.getAttribute('aria-valuenow'))).toBeGreaterThan(before);
    expect(await page.evaluate(() => localStorage.getItem('arka.assistant.findingsWidth'))).not.toBeNull();
  });
});
