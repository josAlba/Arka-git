# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [SemVer](https://semver.org/lang/es/).

## [Sin publicar]

## [0.3.0] - 2026-12-04
### Añadido
- **Rediseño visual completo**: sistema de diseño con contraste AA, iconografía SVG (sin emojis), componentes y
  pantallas renovados, estados vacíos con ilustración y microinteracciones.
- **Barra superior estilo GitKraken**: notificaciones, ajustes y perfil; barra lateral con secciones colapsables
  (LOCAL / REMOTE / TAGS) con icono y contador.
- **Menú contextual de commit** (clic derecho): checkout, copiar SHA y ver detalle.
- **Pull con tipo**: fast-forward si es posible, solo fast-forward o rebase.
- **Branch / Stash / Pop** en la barra del repositorio (con soporte en el backend).
- **Wizard de identidad** por pasos (Identidad → Firma → Resumen) y **overlay de carga** al abrir repositorios.

### Corregido
- **macOS**: arrastrar la barra superior mueve la ventana (`data-tauri-drag-region`) en lugar de seleccionar texto.

## [0.2.2] - 2026-11-30
### Corregido
- **macOS:** al abrir la app en Apple Silicon aparecía «está dañada». El binario se publicaba sin firma (el `strip`
  eliminaba la firma ad-hoc del enlazador); ahora Tauri firma la app ad-hoc y la release falla si la firma no es válida.
- El *smoke test* espera a que cada pantalla cargue (hasta 15 s) en lugar de usar una pausa fija.

## [0.2.1] - 2026-11-30
### Corregido
- Linux sin llavero del sistema (Secret Service): la pantalla de ajustes de IA aparecía vacía. Ahora muestra los
  proveedores como «sin configurar» y, al guardar una clave, explica que hace falta GNOME Keyring o KWallet.

## [0.2.0] - 2026-11-30
### Cambiado
- **Arka Git está escrito íntegramente en Rust** ([ADR-0008](docs/adr/0008-migracion-a-rust-tauri-leptos.md)): Tauri 2 en
  lugar de Electron e interfaz en Leptos (WebAssembly) en lugar de React. Instaladores mucho más pequeños y menos memoria.
- Arquitectura por crates (`arka-contract`, `arka-core`, `arka-infra`, `arka-ui`, `arka-app`): el compilador impone las capas.
- Las claves de IA se guardan en el llavero del sistema con `keyring`.
- Nombres de los instaladores: `win-setup-{x64,arm64}.exe`, `mac-{arm64,x64}.dmg`, `linux-{x86_64,aarch64}.AppImage`,
  `linux-{amd64,arm64}.deb` y `.rpm`.

## [0.1.1] - 2026-11-30
### Cambiado
- Nombres de los artefactos de Windows: `win-setup*.exe` (instalador) y `win-portable-x64.exe` (portable). En 0.1.0 el portable x64 sustituyó por error al instalador x64.

### Corregido
- El detalle de un commit de merge mostraba «0 archivos»; ahora muestra los cambios integrados (respecto al primer padre).
- En ventanas estrechas el panel de detalle ya no oculta los mensajes del historial.
- El símbolo «+» se veía como un cuadrado vacío en Linux.
- El diff de archivos nuevos sin seguimiento aparecía vacío.
- El botón «Commit» se salía del panel en ventanas estrechas.

## [0.1.0] - MVP
### Añadido
- Vista de proyectos con tarjetas de estado, recientes y favoritos.
- Asistentes para abrir, inicializar y clonar repositorios.
- Grafo de commits virtualizado con carriles, etiquetas y distinción local/remoto (sin subir, en remoto).
- Filtros de historial: mensaje, autor/email, rama, fechas, ruta y merges.
- Detalle de commit con diff por archivo.
- Mapa de actividad con rachas y autores más activos.
- Staging por archivo, descarte con confirmación y formulario de commit con *amend*.
- Ramas: crear, cambiar y borrar con asistente. Fetch, pull, push y publicar rama.
- Asistente de IA: OpenRouter, Anthropic (Claude) y OpenAI; generación de título y descripción del commit.
- Perfiles de identidad con reglas por carpeta/remoto.
- CI en Windows, macOS y Linux y pipeline de release con instaladores.
- Licencia GPL-3.0-or-later.
