# ADR-0011 · Firma de código y actualizaciones firmadas, activables por secretos

- **Estado**: Aceptado
- **Fecha**: 2026-12-09

## Contexto
#55 pide firmar y notarizar en macOS y firmar en Windows; #56, actualizaciones automáticas con
`tauri-plugin-updater`. Ninguno de los secretos necesarios existe todavía (certificado Developer ID, cuenta de
notarización, certificado Authenticode o Azure Trusted Signing y par de claves del updater) y las releases tienen que
seguir saliendo mientras tanto. Además, la 0.12.0 perdió cuatro veces el job de macOS x64 esperando un segundo runner de
macOS.

## Decisión
1. **Todo se activa por la presencia de su secreto.** `release.yml` comprueba cada secreto y solo entonces importa el
   certificado, añade la configuración de Tauri (`--config`) o exporta las variables. Sin secretos la release es
   idéntica a la 0.12.0: firma ad-hoc en macOS, instaladores de Windows sin firmar y sin `latest.json`. Los secretos
   vacíos se eliminan del entorno antes de `cargo tauri build`, porque Tauri trata una variable vacía como definida.
2. **Updater sin `tauri-action`.** Se mantiene `cargo tauri build` y el renombrado propio de los artefactos
   (`Arka-Git-<v>-<so>-<arch>`), del que dependen `installer-smoke.yml` y la documentación. Con la clave privada,
   `bundle.createUpdaterArtifacts` se activa por `--config` y cada job entrega sus `.sig`; un job final
   (`publish`, el único con permiso de escritura junto al que crea el borrador) comprueba que están todas, genera
   `latest.json` (`scripts/release/updater-manifest.sh`) y lo sube todo al draft release. Se anuncian `{os}-{arch}-{instalador}` y `{os}-{arch}`.
   `requireSignedVersion: true` obliga a que la firma incluya la versión (tauri-cli ≥ 2.13), lo que impide «actualizar»
   a una release antigua con un manifiesto manipulado.
3. **Clave pública vacía = no configurado, comprobado en tiempo de ejecución.** `plugins.updater.pubkey` está vacía en
   `tauri.conf.json` (el plugin exige el campo). No se usa una *feature* de compilación: el dominio
   (`updates::domain::is_configured_pubkey`) descarta claves vacías o de ejemplo y `updates.check` responde
   `notConfigured` sin tocar la red. La clave pública se puede publicar en `tauri.conf.json` o en la variable del
   repositorio `TAURI_UPDATER_PUBKEY`, que el workflow inyecta en la compilación.
4. **Solo `.app`, NSIS y AppImage se actualizan solos.** La app sabe con qué bundle se empaquetó
   (`tauri::utils::platform::bundle_type`); `.deb`/`.rpm` (y las compilaciones de desarrollo) responden `unsupported`
   y la UI remite al gestor de paquetes.
5. **El plugin se usa solo desde Rust.** Puerto `UpdaterGateway` en `arka-core` (sin E/S), adaptador
   `TauriUpdater` en `src-tauri` y mensajes `updates.check` / `updates.install` (streaming de progreso) /
   `updates.restart`. La capability de la ventana no gana permisos `updater:*` ni `process:*`; por eso no se añade
   `tauri-plugin-process`: el reinicio usa `AppHandle::request_restart()`, que además cierra las terminales de forma
   ordenada.
6. **macOS x64 se compila en el mismo runner Apple Silicon que arm64** (`--target x86_64-apple-darwin`, dos
   compilaciones seguidas en un job). Ya se compilaba en cruzado; lo que fallaba era conseguir un **segundo** runner
   de macOS. Con un solo job se necesita un único runner de macOS por release y el x64 no puede quedarse en cola si
   arm64 arranca. Además, la firma y la notarización comparten llavero y credenciales.
7. **La DMG se vuelve a firmar tras limpiarla.** `dmg-clean-metadata.sh` reescribe la DMG e invalida la firma que
   puso Tauri, así que el certificado se importa en un llavero temporal propio (no vía `APPLE_CERTIFICATE` de Tauri,
   que lo borra al terminar) y la DMG se firma, notariza y grapa después (`scripts/release/macos-sign-dmg.sh`).

## Consecuencias
- Activar #55/#56 es crear secretos y, para el updater, publicar la clave pública
  ([guía](../release/firma-y-actualizaciones.md)); no hace falta tocar el workflow.
- El job de macOS dura más (dos compilaciones seguidas y, con secretos, dos notarizaciones): su límite sube a 120 min.
- Si un job falla no se sube nada, tampoco `latest.json`: un manifiesto incompleto dejaría plataformas sin actualizar.
- La primera release con updater solo la podrán instalar automáticamente las versiones que ya incluyan la clave
  pública; quien tenga la 0.12.0 o anterior tendrá que instalarla a mano una vez.
- Perder la clave privada del updater obliga a publicar una versión con clave nueva que todos instalen a mano.

## Alternativas consideradas
- **`tauri-apps/tauri-action`**: genera `latest.json` solo, pero sube los artefactos con sus nombres y obligaría a
  rehacer el renombrado, `installer-smoke.yml` y los enlaces de la documentación.
- **Runner `macos-15-intel`**: compilación nativa, pero sigue necesitando un segundo runner de macOS (la misma
  concurrencia que se agotó) y es la última imagen Intel de GitHub, con retirada anunciada.
- **Binario universal (`universal-apple-darwin`)**: una sola DMG, pero dobla su tamaño para todos y cambia los nombres
  publicados (`mac-arm64` / `mac-x64`).
- **Feature de compilación para el updater**: evitaría registrar el plugin sin clave, pero obligaría a recompilar con
  otra configuración al tener la clave y no permite que la UI explique por qué no hay actualizaciones.
