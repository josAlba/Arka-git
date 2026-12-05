# E2E de Arka Git (F-54)

Tests de interfaz en Chromium con Playwright y auditoría automática WCAG 2.1 AA con
[axe-core](https://github.com/dequelabs/axe-core). No necesitan backend, red ni datos locales:
el bridge de Tauri (`window.__TAURI__`) se simula antes de que arranque el WASM.

## Requisitos

- Rust con el target `wasm32-unknown-unknown`.
- [Trunk](https://trunkrs.dev/) (`cargo install --locked trunk`).
- Node 22+ y un Chromium de Playwright (`npx playwright install chromium`).

## Ejecutar

```bash
cd e2e
npm ci
npx playwright test
```

Playwright compila y sirve la UI con `scripts/serve.sh` (`trunk serve` en el puerto 1420) y
apaga el servidor al terminar. Para usar un servidor ya abierto, arráncalo a mano y ejecuta
los tests; `reuseExistingServer` lo reutiliza fuera de CI.

```bash
# Terminal 1
cd crates/arka-ui && trunk serve --port 1420
# Terminal 2
cd e2e && npx playwright test
```

## Estructura

| Ruta | Contenido |
|------|-----------|
| `helpers/fixtures.ts` | Datos deterministas del contrato (`system.environment`, `workspace.*`, `vc.*`, `identity.*`, `assistant.*`, `gh.status`). |
| `helpers/tauri-mock.ts` | `page.addInitScript` con `invoke`/`Channel`; responde a `dispatch` y `dispatch_stream` y registra los mensajes en `window.__ARKA_E2E__`. |
| `helpers/app.ts` | Navegación común: cargar Proyectos, abrir el repositorio de pruebas. |
| `tests/projects.spec.ts` | Tarjetas, favoritos, búsqueda y filtros. |
| `tests/repo-graph.spec.ts` | Grafo, detalle de commit y pestañas de vista. |
| `tests/command-palette.spec.ts` | `Ctrl/Cmd+K`, búsqueda, `Enter`, `Esc` y foco. |
| `tests/keyboard.spec.ts` | Skip link, foco atrapado/devuelto, guardia de escritura y `prefers-reduced-motion`. |
| `tests/a11y.spec.ts` | Escaneo axe de Proyectos, grafo, wizard y paleta. |

## Criterio de accesibilidad

Los escaneos exigen **cero violaciones `critical` o `serious`** con las etiquetas
`wcag2a`, `wcag2aa`, `wcag21a` y `wcag21aa`. No hay reglas desactivadas: cualquier hallazgo
nuevo debe corregirse en la UI. Los resultados completos (incluidas las violaciones
`moderate`/`minor`) se adjuntan al informe de Playwright.

## Simulación del bridge

`helpers/tauri-mock.ts` reproduce el contrato CQRS:

- `invoke("dispatch", { kind, messageType, payload })` → `M::Output`.
- `invoke("dispatch_stream", { ..., onChunk })` → entrega un fragmento y el resultado.
- `invoke("cancel_stream")` → no-op.
- `Channel` con `onmessage` para terminales y streaming.

Los mensajes no cubiertos devuelven `null` y se anotan en `window.__ARKA_E2E__.unknown`;
así una pantalla nueva falla de forma visible (estado vacío) en lugar de tocar el backend.
