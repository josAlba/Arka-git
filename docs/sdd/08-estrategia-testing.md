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
| Smoke | App real: navega, comprueba el DOM y captura pantallas | modo `ARKA_SMOKE_DIR` | `src-tauri/src/smoke.rs`, workflow *Installer smoke test* |

## Reglas
- Dominio y aplicación: sin mocks de librerías; se usan **fakes** que implementan los puertos.
- Ningún test unitario lanza procesos ni toca red. Los de integración usan `mkdtemp` y se limpian.
- Nombres: `describe('F-16.2 Crear worktree')` → `it('falla si la rama ya está en otro worktree')`.
- Cobertura objetivo: dominio + aplicación ≥ 90 % (medible con `cargo llvm-cov`).
- Tests deterministas: reloj inyectado (`Clock`), nunca la hora del sistema en el dominio.

## Comandos
```bash
cargo test                                   # núcleo, infraestructura (git real) y app
cargo test -p arka-core                      # modo TDD del dominio
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```
