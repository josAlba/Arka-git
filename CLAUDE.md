# Arka Git — guía para agentes

Cliente git de escritorio muy visual escrito **íntegramente en Rust**: Tauri 2 + Leptos (WASM), con DDD, CQRS, SOLID y TDD
(ver [ADR-0008](docs/adr/0008-migracion-a-rust-tauri-leptos.md)).

## Fuente de verdad
- **Spec-Driven Development**: `docs/sdd/` manda. Empieza por `docs/sdd/README.md`.
- Toda feature tiene ID `F-XX` en `docs/sdd/02-especificacion-funcional.md`; tests e issues lo citan.
- Decisiones técnicas en `docs/adr/`.

## Entorno
- Rust estable (rustup de Homebrew en macOS: `export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"`),
  target `wasm32-unknown-unknown`, `trunk` y `tauri-cli` (`cargo install --locked trunk tauri-cli@^2`).
- En esta máquina el disco interno va justo: usa `CARGO_TARGET_DIR=/Volumes/Externo/arka-git/target`.

## Comandos
```bash
cargo test                                            # núcleo, infraestructura (git real), contrato, app
cargo test -p arka-core                               # TDD del dominio/aplicación
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p arka-ui --target wasm32-unknown-unknown -- -D warnings
cargo fmt --all
cargo tauri dev                                       # app en desarrollo (trunk serve + Tauri)
cargo tauri build                                     # instaladores del SO actual
```

## Mapa del código
- `crates/arka-contract` — mensajes CQRS (`Message` con `TYPE`/`KIND`/`Output`) y DTOs: **único** crate que usa la UI.
- `crates/arka-core` — dominio + aplicación por contexto (`workspace`, `version_control`, `insights`, `identity`,
  `assistant`, `settings`) y `shared` (Bus, Ctx, DomainError, Clock, DocumentStore). Sin E/S.
- `crates/arka-infra` — adaptadores: git/gh CLI, IA por HTTP (`reqwest`), JSON, llavero (`keyring`).
- `crates/arka-ui` — Leptos CSR; `styles.css` es el sistema de diseño.
- `src-tauri` — composition root (`container.rs`), IPC (`ipc.rs`), diálogos (`shell.rs`), modo smoke (`smoke.rs`).

## Reglas
1. TDD: test rojo → verde → refactor. Sin código de producción sin test.
2. `arka-core` no hace E/S ni depende de infraestructura (lo comprueba `crates/arka-core/tests/architecture.rs`).
3. Commands devuelven `()`, un id o el resultado de la operación, nunca un read model
   ([ADR-0014](docs/adr/0014-salida-de-los-commands.md)); queries devuelven DTOs y no mutan. Un handler por mensaje.
4. Procesos externos con `tokio::process::Command` y args en array. Nunca a través de un shell.
5. Claves de IA solo en el llavero del sistema. Nunca en logs ni en la UI.
6. Acciones destructivas en UI = wizard con resumen y confirmación. Mantén las clases CSS que usa el modo smoke.
7. Conventional Commits. Ramas `feature/<issue>-<slug>` desde `develop`; `main` y `develop` protegidas.
8. **No hacer push ni publicar releases sin confirmación explícita del usuario.**

## Agentes del proyecto (`.claude/agents/`)
`domain-architect` · `tdd-implementer` · `git-infrastructure` · `ui-designer` · `ai-integration` · `release-engineer` · `reviewer` · `docs-writer`.
