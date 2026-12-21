import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { fixtures } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> | undefined };

/** OpenRouter activo: el asistente está listo para responder. */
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

async function calls(page: Page): Promise<E2ECall[]> {
  return page.evaluate(
    () => (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls,
  );
}

async function openAssistant(page: Page, extra: Partial<typeof fixtures> = {}) {
  await gotoProjects(page, { fixtures: { ...fixtures, aiSettings: aiReady, ...extra } });
  await openMainRepo(page);
  await page.keyboard.press('Control+I');
  await expect(page.locator('.assistant-panel')).toBeVisible();
}

/** Modo «Investigar» del selector segmentado y envío. */
async function investigate(page: Page, question: string) {
  await page.getByRole('radio', { name: 'Investigar' }).click();
  await page.locator('.assistant-input').fill(question);
  await page.getByRole('button', { name: 'Investigar', exact: true }).click();
}

test('Rediseño · animación al escribir y movimiento reducido', async ({ page }) => {
  await openAssistant(page);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.locator('.assistant-input').pressSequentially('git');
  await expect(page.locator('.typing-spark').first()).toBeVisible();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(page.locator('.typing-spark').first()).toBeHidden();
});

test.describe('F-12 · cambiar el modelo desde el asistente', () => {
  // #392: el selector vive junto al botón de enviar, no en la cabecera.
  test('el selector junto a Enviar cambia el modelo sin ir a Ajustes', async ({ page }) => {
    await openAssistant(page);
    await expect(page.locator('.assistant-head .model-switch-chip')).toHaveCount(0);
    const composer = page.locator('.assistant-composer');
    const chip = composer.locator('.model-switch.compact .model-switch-chip');
    await expect(chip).toHaveText('openrouter/free');
    await expect(chip).toHaveAttribute('title', /OpenRouter · openrouter\/free/);
    await chip.click();
    const pop = composer.getByRole('dialog', { name: 'Cambiar modelo de IA' });
    await pop.getByRole('option', { name: /Claude Opus 5\.5/ }).getByRole('button').click();
    await expect(chip).toHaveText('anthropic/claude-opus-5.5');
    await expect(page.locator('.toast')).toContainText('Modelo cambiado a anthropic/claude-opus-5.5');
    const configure = (await calls(page)).filter((c) => c.type === 'assistant.configure');
    expect(configure.map((c) => c.payload)).toEqual([
      { kind: 'openrouter', model: 'anthropic/claude-opus-5.5', apiKey: null, activate: true },
    ]);
  });
});

test.describe('#224 · indicador vivo mientras el asistente investiga', () => {
  test('muestra el paso actual y el tiempo transcurrido en directo', async ({ page }) => {
    await page.clock.install();
    await openAssistant(page, { agentHold: true });
    await investigate(page, '¿Dónde se define el favicon?');

    const live = page.locator('.assistant-live');
    await expect(live).toBeVisible();
    await expect(live.locator('.assistant-live-label')).toContainText('Buscando');
    await expect(live.locator('.assistant-live-target')).toHaveText('favicon');
    await expect(live.locator('.assistant-live-steps')).toHaveText('1 paso hecho');
    await expect(live.locator('.assistant-live-clock')).toHaveText(/^\d+ s$/);

    // El reloj avanza: «1 min 13 s».
    await page.clock.fastForward(73_000);
    await expect(live.locator('.assistant-live-clock')).toHaveText(/^1 min 1[3-5] s$/);

    // Detener cancela el stream en curso.
    await live.getByRole('button', { name: 'Detener' }).click();
    expect((await calls(page)).some((c) => c.command === 'cancel_stream')).toBe(true);
  });

  test('desaparece al llegar la respuesta del agente', async ({ page }) => {
    await openAssistant(page);
    await investigate(page, '¿Dónde se define el favicon?');
    await expect(page.locator('.assistant-msg').last()).toContainText('crates/arka-ui/index.html');
    await expect(page.locator('.assistant-live')).toHaveCount(0);
    const agent = (await calls(page)).find((c) => c.type === 'assistant.agent');
    expect(agent?.command).toBe('dispatch_stream');
  });
});

test.describe('#225 · resumen de la investigación dentro del mensaje', () => {
  test('se ve plegado con su resumen, se despliega y abre los archivos', async ({ page }) => {
    await openAssistant(page);
    await investigate(page, '¿Dónde se define el favicon?');

    const answer = page.locator('.assistant-msg').last();
    const trace = answer.locator('.assistant-trace');
    const toggle = trace.locator('.assistant-trace-toggle');
    await expect(trace).toBeVisible();
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await expect(trace.locator('.assistant-trace-summary')).toHaveText(
      /5 pasos.*2 archivos leídos.*1 sin resultados.*1 error/,
    );
    await expect(trace.locator('.assistant-step')).toHaveCount(0);

    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(trace.locator('.assistant-step')).toHaveCount(5);
    await expect(trace.locator('.assistant-step-icon.read-file')).toHaveCount(3);
    await expect(trace.locator('.assistant-step-icon.repo-map')).toHaveCount(1);
    const failed = trace.locator('.assistant-step.error');
    await expect(failed).toHaveCount(1);
    await expect(failed.locator('.assistant-step-status')).toHaveText('Error');
    await expect(failed.locator('.assistant-step-target')).toHaveText('.env');
    await expect(trace.locator('.assistant-step.no-results .assistant-step-status')).toHaveText(
      'Sin resultados',
    );

    // Los archivos citados abren la vista Cambios con ese archivo.
    await trace.getByRole('button', { name: 'Abrir README.md en Cambios' }).click();
    await expect(page.locator('.diff-pane .list-header')).toContainText('README.md');

    await toggle.click();
    await expect(trace.locator('.assistant-step')).toHaveCount(0);
  });

  test('la traza se guarda con el mensaje en el historial', async ({ page }) => {
    await openAssistant(page);
    await investigate(page, '¿Dónde se define el favicon?');
    await expect(page.locator('.assistant-trace')).toBeVisible();
    await expect
      .poll(async () => {
        const save = (await calls(page)).filter((c) => c.type === 'assistant.historySave').at(-1);
        const messages = (save?.payload?.messages ?? []) as Array<{ steps?: unknown[] }>;
        return messages.at(-1)?.steps?.length ?? 0;
      })
      .toBe(5);
  });
});

test.describe('#227 · panel del asistente rediseñado', () => {
  test('el estado vacío ofrece sugerencias que preparan la pregunta y el modo', async ({ page }) => {
    await openAssistant(page);
    const empty = page.locator('.assistant-empty');
    await expect(empty).toBeVisible();
    await expect(empty.locator('.assistant-suggestion')).toHaveCount(4);

    await empty.getByRole('button', { name: /Propón un plan para mejorar los tests/ }).click();
    await expect(page.locator('.assistant-input')).toHaveValue('Propón un plan para mejorar los tests');
    await expect(page.getByRole('radio', { name: 'Plan' })).toHaveAttribute('aria-checked', 'true');
    await expect(page.locator('.assistant-input')).toBeFocused();

    // «Resume mis cambios» adjunta los cambios sin commit como chip.
    await empty.getByRole('button', { name: /Resume mis cambios sin commit/ }).click();
    await expect(page.getByRole('radio', { name: 'Contexto' })).toHaveAttribute('aria-checked', 'true');
    await expect(page.locator('.assistant-chips .chip')).toContainText('Cambios sin preparar');
  });

  test('los modos son un selector segmentado accesible con teclado', async ({ page }) => {
    await openAssistant(page);
    const modes = page.getByRole('radiogroup', { name: 'Modo del asistente' });
    await expect(modes.getByRole('radio')).toHaveCount(3);
    const context = modes.getByRole('radio', { name: 'Contexto' });
    await expect(context).toHaveAttribute('aria-checked', 'true');
    await expect(page.locator('.assistant-send')).toHaveAttribute('aria-label', 'Enviar');

    await context.focus();
    await page.keyboard.press('ArrowRight');
    const investigateMode = modes.getByRole('radio', { name: 'Investigar' });
    await expect(investigateMode).toHaveAttribute('aria-checked', 'true');
    await expect(investigateMode).toBeFocused();
    await expect(page.locator('.assistant-send')).toHaveAttribute('aria-label', 'Investigar');
    await page.keyboard.press('ArrowRight');
    await expect(modes.getByRole('radio', { name: 'Plan' })).toHaveAttribute('aria-checked', 'true');
    await expect(page.locator('.assistant-send')).toHaveAttribute('aria-label', 'Crear plan');
    await page.keyboard.press('ArrowRight');
    await expect(context).toHaveAttribute('aria-checked', 'true');

    // Indicador de contexto comprensible (no un «0%» suelto).
    await page.locator('.assistant-input').fill('¿Qué hay en el README?');
    await expect(page.locator('.assistant-context-text')).toHaveText(/^Contexto: \d+ % · [\d.]+k? tokens$/);
    await expect(page.locator('.assistant-context-meter')).toHaveAttribute('title', /de 1\d+ tokens/);
  });

  test('las respuestas se maquetan en Markdown con bloques de código y acciones', async ({ page }) => {
    await openAssistant(page);
    await page.locator('.assistant-input').fill('Hola');
    await page.locator('.assistant-input').press('Enter');
    const reply = page.locator('.assistant-msg').last();
    await expect(reply.locator('.assistant-md strong')).toHaveText('Arka');
    expect((await calls(page)).find((c) => c.type === 'assistant.chat')?.command).toBe('dispatch_stream');

    // Modo Investigar: la respuesta trae un bloque bash que solo se ejecuta con wizard.
    await page.getByRole('radio', { name: 'Investigar' }).click();
    await page.locator('.assistant-input').fill('¿Dónde se define el favicon?');
    await page.locator('.assistant-send').click();
    const answer = page.locator('.assistant-msg').last();
    await expect(answer.locator('.assistant-md-h')).toHaveText('Dónde');
    await expect(answer.locator('.assistant-md li')).toHaveCount(2);
    const code = answer.locator('.assistant-code');
    await expect(code.getByRole('button', { name: 'Copiar' })).toBeVisible();
    await code.getByRole('button', { name: /Ejecutar paso a paso/ }).click();
    await expect(page.getByRole('dialog', { name: 'Ejecutar paso a paso' })).toBeVisible();
  });

  test('el panel no tiene violaciones WCAG 2.1 AA serias en ningún tema', async ({ page }) => {
    // Sin transiciones: al cambiar de tema, axe mediría colores a mitad de la transición.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openAssistant(page);
    await page.getByRole('radio', { name: 'Investigar' }).click();
    await page.locator('.assistant-input').fill('¿Dónde se define el favicon?');
    await page.locator('.assistant-send').click();
    await page.locator('.assistant-trace-toggle').click();
    await expect(page.locator('.assistant-step')).toHaveCount(5);
    for (const theme of ['dark', 'light']) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      const results = await new AxeBuilder({ page })
        .include('.assistant-panel')
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
        .analyze();
      const serious = results.violations
        .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
        .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
      expect(serious).toEqual([]);
    }
  });
});

test('las pestañas conservan borradores y cerrar no elimina el historial', async ({ page }) => {
  await openAssistant(page);
  const input = page.locator('.assistant-input');
  await input.fill('Qué cambios hay');
  await input.press('Enter');
  await expect(page.locator('.assistant-tab')).toHaveCount(1);
  await input.fill('Borrador uno');
  await page.locator('.assistant-new').click();
  await expect(input).toHaveValue('');
  await input.fill('Otra pregunta');
  await input.press('Enter');
  await expect(page.locator('.assistant-tab')).toHaveCount(2);
  await page.locator('.assistant-tab .ellipsis').first().click();
  await expect(input).toHaveValue('Borrador uno');
  await page.locator('.assistant-tab.active .icon-btn').click();
  await expect(page.locator('.assistant-tab')).toHaveCount(1);
  await page.locator('.assistant-history-toggle').click();
  await expect(page.locator('.assistant-history-load')).toHaveCount(2);
  expect((await calls(page)).some(c => c.type === 'assistant.historyDelete')).toBe(false);
});

test('la cabecera conserva los controles y solo despliega los repos que no caben', async ({ page }) => {
  const paths = Array.from({ length: 8 }, (_, i) => '/repos/proyecto-' + i);
  await page.addInitScript(paths => localStorage.setItem('arka.tabs', JSON.stringify(paths)), paths);
  await page.setViewportSize({ width: 1024, height: 640 });
  await openAssistant(page);
  const more = page.locator('.repo-strip-more-btn');
  await more.click();
  const hidden = await page.locator('.repo-strip-list .repo-tab[hidden]').count();
  const items = page.locator('.repo-strip-item-main');
  expect(hidden).toBeGreaterThan(0);
  await expect(items).toHaveCount(hidden);
  const selected = await page.locator('.repo-strip-item').first().getAttribute('title');
  await items.first().click();
  await expect(page.locator('.repo-strip-list .active')).toHaveAttribute('title', selected!);
  for (const width of [1440, 1024, 2400]) {
    await page.setViewportSize({ width, height: 640 });
    for (const selector of ['.titlebar-search', '.topbar-actions', '.statusbar', '.repo .sidebar']) {
      await expect(page.locator(selector).first()).toBeInViewport({ ratio: 0.99 });
    }
  }
  await expect(more).toBeHidden();
});

test('en ventanas estrechas los controles no se pisan y el logo está centrado', async ({ page }) => {
  await openAssistant(page);
  await page.locator('.assistant-input').fill('Explica el primer commit');
  await page.locator('.assistant-input').press('Enter');
  for (const width of [1024, 861, 760, 600, 480]) {
    await page.setViewportSize({ width, height: 640 });
    for (const selector of ['.toolbar', '.assistant-head', '.titlebar']) {
      const row = page.locator(selector).first();
      await expect.poll(() => row.evaluate(el => {
        const rects = Array.from(el.children, child => child.getBoundingClientRect())
          .filter(r => r.width && r.height);
        return el.scrollWidth <= el.clientWidth + 1 && rects.every((a, i) =>
          rects.slice(i + 1).every(b => a.right <= b.left + 1 || b.right <= a.left + 1 ||
            a.bottom <= b.top + 1 || b.bottom <= a.top + 1));
      })).toBe(true);
    }
    await expect(page.locator('.panels-group')).toBeInViewport({ ratio: 0.99 });
  }
  await page.locator('.home-tab').click();
  const center = (selector: string) => page.locator(selector).first().evaluate(el => {
    const rect = el.getBoundingClientRect();
    return rect.x + rect.width / 2;
  });
  await expect.poll(async () => Math.abs(await center('.home-brand-logo') -
    await center('.home-nav-item svg'))).toBeLessThan(1);
});

test('los controles de cambios pendientes caben al cerrar el asistente', async ({ page }) => {
  await openAssistant(page);
  await page.keyboard.press('Control+I');
  if (!(await page.locator('aside.wip-panel').isVisible())) await page.locator('.wip-row').click();
  await page.setViewportSize({ width: 480, height: 640 });
  await expect.poll(() => page.locator('.sidebar .sec-label').evaluateAll(labels =>
    labels.every(el => el.scrollWidth <= el.clientWidth + 1))).toBe(true);
  await expect(page.locator('.wip-panel:visible')).toBeVisible();
  for (const selector of ['.wip-head-row', '.wip-section-head', '.wip-section-actions']) {
    await expect.poll(() => page.locator('.wip-panel:visible ' + selector)
      .evaluateAll(rows => rows.every(el => el.scrollWidth <= el.clientWidth + 1))).toBe(true);
  }
});

test.describe('#392 · Explicar con IA abre el asistente y envía la petición', () => {
  test('adjunta el commit, muestra la petición legible y admite preguntas de seguimiento', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page, { fixtures: { ...fixtures, aiSettings: aiReady } });
    await openMainRepo(page);
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');
    await expect(page.locator('.commit-ai-trigger')).toBeVisible();
    await page.locator('.commit-ai-trigger').click();
    await expect(page.locator('.assistant-panel')).toBeVisible();

    const ask = page.locator('.assistant-msg.user .assistant-text').first();
    await expect(ask).toHaveText(/^Explica el commit \x60[0-9a-f]{7,}\x60$/);
    await expect.poll(async () =>
      (await calls(page)).filter((c) => c.type === 'assistant.chat').length,
    ).toBe(1);
    const chat = (await calls(page)).find((c) => c.type === 'assistant.chat')!;
    const payload = chat.payload as {
      intent?: { type: string; hash: string };
      attachments: Array<{ kind: string; ref?: string }>;
      messages: Array<{ role: string; content: string }>;
    };
    expect(payload.intent?.type).toBe('explainCommit');
    const hash = payload.intent!.hash;
    expect(hash.length).toBeGreaterThanOrEqual(7);
    await expect(ask).toHaveText('Explica el commit \x60' + hash.slice(0, 7) + '\x60');
    expect(payload.attachments).toContainEqual({ kind: 'commit', ref: hash });
    expect(payload.messages.at(-1)?.content).toContain('Explica el commit');
    expect(payload.messages.at(-1)?.content).not.toContain('You are Arka');
    await expect(page.locator('.assistant-chips .chip')).toContainText('Commit ' + hash.slice(0, 7));
    await expect(page.locator('.assistant-msg').last()).toContainText('Arka');

    // Pregunta de seguimiento sobre el mismo commit.
    await page.locator('.assistant-input').fill('¿Qué riesgo tiene?');
    await page.locator('.assistant-input').press('Enter');
    await expect.poll(async () =>
      (await calls(page)).filter((c) => c.type === 'assistant.chat').length,
    ).toBe(2);
    const second = (await calls(page)).filter((c) => c.type === 'assistant.chat').at(-1)!;
    const secondPayload = second.payload as {
      intent?: unknown;
      messages: Array<{ content: string }>;
    };
    expect(secondPayload.intent).toBeUndefined();
    expect(secondPayload.messages).toHaveLength(3);
    expect(secondPayload.messages.at(-1)?.content).toBe('¿Qué riesgo tiene?');
    await expect(page.locator('.assistant-msg')).toHaveCount(4);
  });
});

test.describe('#392 · panel de hallazgos y acciones de respuesta', () => {
  const findings = [
    {
      kind: 'bug' as const,
      title: 'Fuga de caché',
      detail: 'No se libera la entrada.',
      file: 'src/cache.rs',
      line: 42,
    },
    {
      kind: 'strength' as const,
      title: 'Buen test',
      detail: 'Cubre el caso límite.',
    },
  ];

  test('muestra categorías con icono y contador, oculta vacías y cierra/expande/redimensiona', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openAssistant(page, { chatFindings: findings, chatReply: 'He revisado el commit.' });
    await page.locator('.assistant-input').fill('Hola');
    await page.locator('.assistant-input').press('Enter');
    const panel = page.locator('.assistant-findings');
    await expect(panel).toBeVisible();
    await expect(panel.locator('.finding-group')).toHaveCount(2);
    await expect(panel.locator('.finding-group.finding-bug .finding-group-head')).toContainText('Bugs');
    await expect(panel.locator('.finding-group.finding-bug .finding-group-head')).toContainText('1');
    await expect(panel.locator('.finding-group.finding-strength .finding-group-head')).toContainText('Puntos fuertes');
    await expect(panel.locator('.finding-group.finding-risk')).toHaveCount(0);
    await expect(panel.locator('.finding-group.finding-suggestion')).toHaveCount(0);
    await expect(panel.locator('.finding-group.finding-bug .finding-icon svg')).toHaveCount(1);

    await panel.locator('.finding-group.finding-bug .finding-title').click();
    await expect(panel.locator('.finding-group.finding-bug .finding-detail')).toContainText('No se libera la entrada.');
    await expect(panel.locator('.finding-group.finding-bug .finding-open')).toHaveAttribute(
      'aria-label',
      /src\/cache\.rs:42/,
    );

    await panel.getByRole('button', { name: 'Cerrar hallazgos' }).click();
    await expect(page.locator('.assistant-findings')).toHaveCount(0);
    const reopen = page.locator('.assistant-findings-reopen');
    await expect(reopen).toContainText('Hallazgos (2)');
    await reopen.click();
    await expect(page.locator('.assistant-findings')).toBeVisible();

    await page.locator('.assistant-findings-head').getByRole('button', { name: 'Expandir hallazgos' }).click();
    await expect(page.locator('.assistant-body')).toHaveClass(/findings-expanded/);
    await page.locator('.assistant-findings-head').getByRole('button', { name: 'Volver al tamaño anterior' }).click();
    await expect(page.locator('.assistant-body')).not.toHaveClass(/findings-expanded/);

    const meta = page.locator('.assistant-msg-actions .assistant-msg-meta').last();
    await expect(meta).toContainText('openrouter/free');
    await expect(meta).toContainText('≈');
    await expect(meta).toContainText('$0.00');
    await expect(meta).toContainText('entrada');
  });

  test('cada respuesta tiene copiar, rebobinar y rehacer con modelo, tokens y coste', async ({ page }) => {
    await openAssistant(page);
    const input = page.locator('.assistant-input');
    await input.fill('Hola');
    await input.press('Enter');
    await expect(page.locator('.assistant-msg')).toHaveCount(2);
    const first = page.locator('.assistant-msg:not(.user)').first();
    await expect(first.getByRole('button', { name: 'Copiar respuesta' })).toBeVisible();
    await expect(first.getByRole('button', { name: 'Volver a este punto' })).toBeVisible();
    await expect(first.getByRole('button', { name: 'Rehacer la respuesta' })).toBeVisible();
    await expect(first.locator('.assistant-msg-meta')).toContainText('openrouter/free');
    await expect(first.locator('.assistant-msg-meta')).toContainText('entrada');
    await expect(first.locator('.assistant-msg-meta')).toContainText('$');

    await input.fill('Otra pregunta');
    await input.press('Enter');
    await expect(page.locator('.assistant-msg')).toHaveCount(4);

    await first.getByRole('button', { name: 'Volver a este punto' }).click();
    await expect(page.locator('.assistant-msg')).toHaveCount(2);

    await page.locator('.assistant-msg:not(.user)').first()
      .getByRole('button', { name: 'Rehacer la respuesta' }).click();
    await expect.poll(async () =>
      (await calls(page)).filter((c) => c.type === 'assistant.chat').length,
    ).toBe(3);
    const last = (await calls(page)).filter((c) => c.type === 'assistant.chat').at(-1)!;
    const payload = last.payload as { messages: Array<{ content: string }> };
    expect(payload.messages).toHaveLength(1);
    expect(payload.messages[0]?.content).toBe('Hola');
  });

  test('el Markdown de la respuesta admite tablas, separadores y saltos <br> sin HTML', async ({ page }) => {
    await openAssistant(page, {
      chatReply:
        '| Col | Val |\n|---|---|\n| **Bugs** | rojo |\n\n---\n\nuno<br>dos <b>literal</b>',
    });
    await page.locator('.assistant-input').fill('Hola');
    await page.locator('.assistant-input').press('Enter');
    const reply = page.locator('.assistant-msg:not(.user)').last();
    await expect(reply.locator('.assistant-md table')).toHaveCount(1);
    await expect(reply.locator('.assistant-md table th')).toHaveText(['Col', 'Val']);
    await expect(reply.locator('.assistant-md table strong')).toHaveText('Bugs');
    await expect(reply.locator('.assistant-md hr.md-rule')).toHaveCount(1);
    await expect(reply.locator('.assistant-md br')).toHaveCount(1);
    await expect(reply.locator('.assistant-md')).toContainText('<b>literal</b>');
  });

  test('el compositor muestra modelo con capacidades, contexto con edad y ayuda de menciones', async ({ page }) => {
    await openAssistant(page);
    await expect(page.locator('.assistant-input')).toHaveAttribute('placeholder', 'Escribe tu petición…');
    const composer = page.locator('.assistant-composer');
    await expect(composer.locator('.model-switch.compact .model-switch-chip')).toBeVisible();
    await expect(composer.locator('.assistant-capability')).toHaveCount(0);
    await composer.locator('.model-switch.compact .model-switch-chip').click();
    await composer.getByRole('dialog', { name: 'Cambiar modelo de IA' })
      .getByRole('option', { name: /Claude Opus 5\.5/ }).getByRole('button').click();
    await expect(composer.locator('.assistant-capability')).toContainText('Visión');
    await expect(composer.locator('.assistant-context-age')).toContainText(/Memoria · (hoy|hace \d+ d)/);
    const hint = page.locator('.assistant-mode-hint');
    await expect(hint.locator('.assistant-mentions')).toContainText('@');
    await expect(hint.locator('.assistant-mentions')).toContainText('/');
    await expect(hint.locator('.assistant-disclaimer')).toContainText('equivocarse');
  });
});

test('historial opaco y controles alineados con transparencia activa', async ({ page }) => {
  await openAssistant(page);
  await page.evaluate(() => document.documentElement.dataset.glass = 'true');
  const memory = page.locator('.assistant-context-age');
  await expect(memory).toBeVisible();
  const centers = await page.locator('.assistant-actions :is(.model-switch-chip, .assistant-context-age)').evaluateAll(
    nodes => nodes.map(node => {
      const box = node.getBoundingClientRect();
      return box.y + box.height / 2;
    }),
  );
  expect.soft(Math.abs(centers[0] - centers[1])).toBeLessThan(1);
  await expect.soft(page.locator('.assistant-composer')).toHaveCSS('background-image', 'none', { timeout: 500 });
  await page.locator('.assistant-history-toggle').click();
  const history = page.locator('.assistant-history');
  await expect(history).toBeVisible();
  await expect(history).toHaveCSS('background-color', /^rgb\(/, { timeout: 500 });
});
