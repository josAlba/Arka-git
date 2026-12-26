# Contribuir a Arka Git

Gracias por tu interés. Arka sigue **Spec-Driven Development** y **TDD**; estas reglas mantienen el proyecto sano.

## Flujo
1. **Busca o abre una issue.** Si es una funcionalidad nueva, debe existir (o proponerse) su spec `F-XX` en
   [`docs/sdd/02-especificacion-funcional.md`](docs/sdd/02-especificacion-funcional.md) con criterios de aceptación.
2. **Rama** desde `develop`: `feature/<issue>-<slug>` o `fix/<issue>-<slug>`.
3. **TDD**: escribe el test que falla (cita el ID en el nombre: `fn f_04_5_…`), hazlo pasar con el mínimo código y refactoriza.
4. **Commits** con [Conventional Commits](https://www.conventionalcommits.org/): `feat(graph): …`, `fix(ai): …`.
5. **PR a `develop`** usando la plantilla. La CI (Windows, macOS y Linux) debe pasar.

## Reglas de arquitectura (se comprueban en CI)
- El **dominio** (`crates/arka-core/src/*/domain`) es Rust puro: sin E/S, runtimes asíncronos, Tauri ni infraestructura.
- La **aplicación** depende de puertos, nunca de adaptadores. Solo `src-tauri/src/container.rs` instancia
  adaptadores.
- **Commands** devuelven `()`, un id o el resultado de la operación, nunca un read model
  ([ADR-0014](docs/adr/0014-salida-de-los-commands.md)); **queries** devuelven DTOs y no tienen efectos.
- La **UI** (`crates/arka-ui`) solo depende de `arka-contract`.
- Procesos externos con `tokio::process::Command` y argumentos en array. Nunca a través de un shell.
- Acciones destructivas en la UI → asistente con resumen y confirmación.

## Comandos útiles
```bash
cargo test -p arka-core      # TDD del dominio y la aplicación
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p arka-ui --target wasm32-unknown-unknown -- -D warnings
cargo test
cargo tauri dev              # app en desarrollo
```

## Agentes de IA
Si usas Claude Code, el repo incluye agentes en `.claude/agents/` (arquitecto de dominio, implementador TDD,
infraestructura git, UI, IA, releases, revisor y documentación) y un `CLAUDE.md` con las reglas.

## Licencia de las contribuciones
Arka Git se distribuye bajo **GPL-3.0-or-later**. Al enviar una contribución aceptas que se publique bajo esa misma licencia.

## Código de conducta
Al participar aceptas el [Código de conducta](CODE_OF_CONDUCT.md).
