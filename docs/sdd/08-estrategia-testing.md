# 08 · Estrategia de testing (TDD)

## Ciclo
1. **Red** — escribe el test a partir del criterio de aceptación (`F-XX.Y`). Ejecuta y comprueba que falla por la razón correcta.
2. **Green** — el mínimo código que lo hace pasar.
3. **Refactor** — limpia con los tests en verde. Commit.

## Pirámide
| Nivel | Qué | Herramienta | Dónde |
|-------|-----|-------------|-------|
| Unitario dominio | VOs, agregados, servicios (`layout_graph`, `build_activity_calendar`…) | `cargo test` | `crates/arka-core/src/**/domain` |
| Unitario aplicación | Handlers con puertos *fake* in-memory | `cargo test` | `crates/arka-core/src/**/application` |
| Parsers | Salida real de git capturada en fixtures | `cargo test` | `crates/arka-infra/src/git` |
| Contract tests | Cada proveedor de IA cumple `AiCompletionPort` (servidor HTTP falso) | `cargo test` | `crates/arka-infra/src/ai` |
| Integración | Adaptadores git contra repos reales temporales | `cargo test` + git | `crates/arka-infra/tests` |
| Arquitectura | Dependencias de crates y ausencia de E/S en el núcleo | `cargo test` | `crates/arka-core/tests/architecture.rs` |
| UI (lógica pura) | Parser de diff, formatos | `cargo test -p arka-ui` | `crates/arka-ui/src` |
| E2E UI | Flujos reales en Chromium con el bridge Tauri simulado y escaneo axe | `npx playwright test` | `e2e/` |
| Smoke | App real: navega, comprueba el DOM y captura pantallas | modo `ARKA_SMOKE_DIR` | `src-tauri/src/smoke.rs`, workflow *Installer smoke test* |

## Reglas
- Dominio y aplicación: sin mocks de librerías; se usan **fakes** que implementan los puertos.
- Ningún test unitario lanza procesos ni toca red. Los de integración usan carpetas temporales y se limpian.
- Nombres: `fn f_16_2_falla_si_la_rama_ya_esta_en_otro_worktree`.
- Cobertura objetivo: dominio + aplicación ≥ 90 % (medible con `cargo llvm-cov`).
- Tests deterministas: reloj inyectado (`Clock`), nunca la hora del sistema en el dominio.

## Comandos
```bash
cargo test                                   # núcleo, infraestructura (git real) y app
cargo test -p arka-core                      # modo TDD del dominio
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cd e2e && npm ci && npx playwright test      # E2E + axe (WCAG 2.1 AA) en Chromium
```

## E2E de interfaz (`e2e/`)

- Playwright arranca `trunk serve` en el puerto 1420 (`e2e/scripts/serve.sh`) y ejecuta la UI como WASM real.
- `e2e/helpers/tauri-mock.ts` simula `window.__TAURI__` (`dispatch`, `dispatch_stream` y `Channel`) con
  fixtures del contrato: nada de git, disco ni red.
- Los tests de `a11y.spec.ts` exigen **cero violaciones `critical`/`serious`** para WCAG 2.1 AA en Proyectos,
  grafo, wizard y paleta. Sin reglas desactivadas: un hallazgo nuevo se corrige en la UI.
- El workflow `.github/workflows/e2e.yml` instala Rust+wasm, Trunk, Node y Chromium, reparte los tests en tres jobs
  (`--shard`) y publica el informe si alguno falla.
