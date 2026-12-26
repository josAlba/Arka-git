## Qué cambia

<!-- Resumen breve. -->

## Spec e issue

- Spec: `F-XX.Y` (docs/sdd/02-especificacion-funcional.md)
- Closes #

## Checklist (constitución)

- [ ] Tests escritos antes que el código (TDD) y citan el ID de spec
- [ ] Dominio en Rust puro (sin E/S ni Tauri); aplicación sin infraestructura
- [ ] Commands no devuelven read models; queries sin efectos
- [ ] Acciones destructivas con wizard y confirmación
- [ ] `cargo fmt --all -- --check`, `cargo clippy` (nativo y WASM) y `cargo test` en verde
- [ ] Docs/SDD actualizados si aplica
