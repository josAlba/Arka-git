# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [SemVer](https://semver.org/lang/es/).

## [Sin publicar]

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
