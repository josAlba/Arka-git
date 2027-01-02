# 02 · Especificación funcional

Cada feature tiene un ID `F-XX`, historias de usuario y criterios de aceptación en Gherkin.
Los tests citan el ID (`fn f_04_2_…`; en los E2E, en el título). Prioridad: **P0** (MVP v0.1), **P1** (v0.x), **P2** (v1.x).

---

## F-01 · Gestión de repositorios (Workspace) — P0

**Historia**: Como usuario quiero crear, inicializar, clonar y abrir repositorios desde una pantalla de inicio clara,
para empezar a trabajar sin usar la terminal.

### F-01.1 Abrir repositorio local
```gherkin
Escenario: Abrir una carpeta que es un repositorio git
  Dado que selecciono una carpeta que contiene un repositorio git
  Cuando confirmo "Abrir"
  Entonces el repositorio se abre en una pestaña
  Y se añade a "Recientes" con la fecha de último acceso

Escenario: Abrir una carpeta que no es un repositorio
  Dado que selecciono una carpeta sin repositorio git
  Cuando confirmo "Abrir"
  Entonces veo el mensaje "Esta carpeta no es un repositorio git"
  Y se me ofrece "Inicializar aquí" como siguiente paso
```

### F-01.2 Inicializar repositorio (wizard 3 pasos)
1. **Ubicación** — carpeta destino y nombre (validación: carpeta escribible, nombre válido).
2. **Opciones** — rama inicial (`main` por defecto), `.gitignore` por plantilla (Node, Python, Java, Go, Rust, …), licencia (MIT, Apache-2.0, GPL-3.0, ninguna), README inicial.
3. **Resumen** — lista de lo que se va a crear + botón "Crear repositorio".
```gherkin
Escenario: Crear repositorio con README y .gitignore
  Dado que completo el wizard con rama "main", plantilla "Node" y README
  Cuando pulso "Crear repositorio"
  Entonces se ejecuta "git init -b main"
  Y se crean README.md y .gitignore
  Y se hace un commit inicial "chore: initial commit"
  Y el repositorio se abre automáticamente
```

### F-01.3 Crear repositorio también en GitHub (opcional, requiere `gh`)
Paso adicional del wizard F-01.2: "¿Publicar en GitHub?" → owner (usuario u organización), nombre, visibilidad
(pública/privada), descripción. Ejecuta `gh repo create <owner>/<name> --source . --push --<visibility>`.
```gherkin
Escenario: gh no está autenticado
  Dado que gh no tiene sesión iniciada
  Cuando llego al paso "Publicar en GitHub"
  Entonces veo una guía para ejecutar el login y un botón "Comprobar de nuevo"
```

### F-01.4 Clonar repositorio (wizard 3 pasos)
1. **Origen** — pestañas: *URL* (HTTPS/SSH, validación de formato) · *Mis repos de GitHub* (lista vía `gh repo list`, buscable).
2. **Destino** — carpeta padre + nombre de carpeta (prellenado desde la URL); opciones: rama concreta, profundidad (shallow), submódulos.
3. **Progreso** — barra de progreso con fases de git (*Counting*, *Receiving*, *Resolving*), cancelable.
```gherkin
Escenario: URL inválida
  Dado que escribo "esto-no-es-una-url" en el campo URL
  Entonces el botón "Siguiente" está deshabilitado
  Y veo "Introduce una URL https://… o git@…:…"
```

### F-01.5 Recientes y favoritos
- Lista de recientes (máx. 20) con nombre, ruta, rama actual y fecha; marcar favoritos; quitar de la lista.
- Si la ruta ya no existe se muestra como "No encontrado" con opción "Localizar…" o "Quitar".

### F-01.6 Pestañas de repositorios
- Varios repositorios abiertos a la vez en pestañas; se restauran al reiniciar.
- **Estado en la pestaña (#361)**: cada pestaña es una píldora con un punto de estado (`tab_status.rs`), por orden
  de prioridad: rojo = conflictos u operación a medias, ámbar con halo = commits para traer, índigo = commits por
  publicar, anillo ámbar = cambios sin commit, verde = limpio y al día. Su texto va en el tooltip y para lectores.
  La pestaña activa actualiza el punto con su estado. Las de segundo plano lo refrescan cada 5 min con
  `git status` (local, sin red), así que «para traer» refleja el último fetch de ese repositorio. El aspa solo se ve
  en la activa o al pasar el ratón, y el botón central del ratón cierra la pestaña.
- **Botón «+» (#361)**: al final de las pestañas abre el modal **Añadir repositorio** (también con `Ctrl/Cmd+T` y
  desde la paleta). Ofrece abrir carpeta, clonar, crear, escanear una carpeta y conectar por SSH, cada opción con
  su icono de color, y debajo hasta 5 recientes que no estén abiertos. Cada opción sigue en su wizard paso a paso
  (F-01.1, F-01.2, F-01.4, F-19, F-24) sin pasar por Inicio. Inicio usa el mismo flujo global (`AddRepoFlow`).
- **Muchas pestañas (#396)**: la barra muestra solo las pestañas de repositorio que caben enteras (nunca cortadas
  ni empujando el buscador o los iconos de la derecha fuera de la ventana). Si sobran, junto al «+» aparece un botón
  **›** con el número de ocultas que despliega hacia abajo un listado con el resto, con la misma píldora (punto de
  estado, nombre y aspa para cerrar) y el activo resaltado. La pestaña activa siempre está a la vista: si estaba en
  el listado, ocupa el sitio de la última visible (`tab_strip::fit_repo_tabs`). El listado se recorre con flechas,
  Inicio y Fin, y Escape lo cierra.
- Diferido: reordenar pestañas arrastrando, color o monograma por repositorio y menú contextual de la pestaña.
```gherkin
Escenario: Clonar desde el botón +
  Dado la app con al menos un repositorio abierto
  Cuando pulso "+" junto a las pestañas y elijo "Clonar"
  Entonces se abre el wizard de clonar en el paso "Origen"
```

---

## F-02 · Grafo de commits — P0

### F-02.1 Visualización
- Grafo con carriles (lanes) coloreados por rama, nodos de commit, merges con curvas.
- Columnas: rama/tag · grafo · mensaje · autor (avatar por iniciales/Gravatar) · fecha relativa · hash corto.
  Desde #173 las etiquetas de ramas, tags y worktrees ocupan su propia columna «Rama / Tag» a la izquierda del
  grafo (primera etiqueta + `+N`, con la lista completa en el `title`), unida a su nodo por una guía del color
  del carril. El commit seleccionado lleva un anillo en su nodo.
- Columnas configurables (#157): cabecera fija, separadores arrastrables/teclado, doble clic restaura el ancho y
  selector para ocultar grafo/autor/fecha/hash/refs/badges, elegir autor solo avatar y fecha relativa/absoluta.
  Los anchos y la visibilidad se persisten en Ajustes. La estructura de la cabecera solo cambia al mostrar u
  ocultar columnas: arrastrar un separador no lo vuelve a crear, y la cabecera compensa el ancho de la barra de
  scroll para quedar alineada con las filas (#173).
- Paneles laterales (#173): la barra lateral de ramas y el panel de detalle se redimensionan arrastrando su borde
  (flechas, Inicio/Fin y doble clic para restablecer) y se muestran u ocultan con un botón (barra lateral en la
  barra de herramientas; «Panel» en el Historial). Ancho y visibilidad se recuerdan en el equipo.
- Con Gravatar activo, el avatar del autor también aparece dentro del nodo del commit (#162), conservando el anillo
  del carril, el merge, el borde discontinuo de «sin subir» y la opacidad de «solo remoto»; si falta o falla, queda
  el círculo de color.
- Virtualización: solo se renderizan las filas visibles. Carga paginada (500 commits por página).
- Fila especial "Cambios sin commit (N)" en la cabeza cuando hay working tree sucio. Es seleccionable,
  muestra el desglose (sin preparar / preparados / en conflicto), se actualiza al stage/unstage/commitear y
  abre el panel de cambios pendientes sin salir del historial. Si el repo se limpia, la fila desaparece y
  se conserva el commit seleccionado.
- **Curvas y carriles (#374)**: cada cambio de carril es un codo de radio fijo (≈ ½ carril, escala con el
  tamaño del grafo y nunca pasa de un cuarto de fila): vertical → arco → tramo horizontal → arco → vertical. El
  ángulo no depende de la distancia entre carriles; si están más cerca que dos radios, el radio se reduce. Los
  merges giran en la fila del commit de merge y las ramas en la fila del padre, así que la unión queda siempre en
  la fila del nodo. La geometría es pura (`graph_geometry.rs`) y la comparten el Historial y el modo Topológico
  del grafo inmersivo. Trazos con extremos y uniones redondeados. Carriles compactos: si una rama baja hacia un
  padre que ya tiene carril, las dos líneas se unen en la fila del commit (gana el carril de índice menor) en vez
  de bajar en paralelo; el padre nuevo de un merge ocupa el carril libre más cercano al nodo. Los commits de merge
  se pintan como anillo hueco y los normales macizos; las líneas alcanzan 3:1 sobre los fondos en los dos temas.

  ```gherkin
  Escenario: Cambio de carril suave
    Dado un commit cuya rama se une a otra a 4 carriles de distancia
    Entonces la línea dibuja dos arcos de radio fijo y un tramo horizontal en la fila del nodo
    Y no hay una diagonal que cruce varias filas

  Escenario: Muchas ramas desde un mismo commit
    Dado 8 ramas creadas desde el mismo commit y fusionadas después
    Entonces el grafo reutiliza carriles libres y no usa más de 3 carriles
    Y la línea principal sigue en el carril 0
  ```
- **Columna del grafo acotada (#381)**: el ancho automático de la columna no pasa de 200 px aunque haya muchas
  ramas abiertas; el separador de la cabecera la ensancha hasta mostrar todo. Lo que no cabe se recorta (también
  los avatares) y se desplaza en horizontal dentro de la columna: gesto horizontal del trackpad, Shift + rueda o un
  deslizador accesible en la cabecera (`.graph-pan`, solo visible si hay desbordamiento). La columna sigue al
  commit seleccionado. Mensaje, autor, fecha y hash conservan su sitio. Lógica pura en `graph_scale.rs`.

  ```gherkin
  Escenario: Muchas ramas abiertas a la vez
    Dado un historial con 30 carriles activos
    Entonces la columna del grafo mide como mucho 200 px y el mensaje sigue visible
    Y al seleccionar un commit del último carril la columna se desplaza hasta él
  ```

### F-02.4 Local vs. remoto (qué está subido)
- Cada etiqueta de rama en el grafo indica dónde existe: **💻 local**, **☁️ remoto** o **💻☁️ ambos** (fusionadas
  en un único chip cuando apuntan al mismo commit; separadas si divergen).
- Commits **locales sin subir** (alcanzables desde la rama local pero no desde su upstream) se marcan con nodo hueco y
  badge "↑ sin subir"; commits **remotos sin bajar** se muestran atenuados con badge "↓ en remoto".
- Cabecera de la vista: `main  ↑2 ↓1 respecto a origin/main` con botones Push/Pull contextuales.
- Panel lateral: secciones "Local" y "Remoto" (por remoto), con ↑/↓ por rama y ramas locales sin upstream marcadas "solo local".
- Toggle "Mostrar ramas remotas" en el grafo.
```gherkin
Escenario: Commits sin subir
  Dado que "main" está 2 commits por delante de "origin/main"
  Entonces esos 2 commits muestran "↑ sin subir"
  Y la etiqueta muestra "💻 main" y "☁️ origin/main" en commits distintos
```

### F-02.2 Filtros y búsqueda
Barra de filtros combinables (AND):
| Filtro | Comportamiento |
|--------|----------------|
| Texto en mensaje | `--grep` (case-insensitive) |
| Autor / email | `--author` (coincide con nombre o email) |
| Rama | Mostrar solo commits alcanzables desde ramas seleccionadas (multi-select) |
| Rango de fechas | `--since` / `--until` con selector de calendario |
| Ruta de archivo | commits que tocan una ruta (`-- <path>`) |
| Hash | salto directo a commit |
| Solo merges / sin merges | `--merges` / `--no-merges` |
```gherkin
Escenario: Filtrar por email de autor
  Dado un repositorio con commits de "ana@x.com" y "luis@y.com"
  Cuando filtro por autor "ana@x.com"
  Entonces el grafo solo muestra commits de ana@x.com
  Y un chip "Autor: ana@x.com" permite quitar el filtro
```
- Al hacer clic en una celda del mapa de actividad (F-03) se aplica el filtro de ese día.
- Los filtros se reflejan como *chips* eliminables; "Limpiar filtros" los quita todos.
- La barra se oculta por defecto para dejar más espacio al grafo. El botón «Filtros» la muestra u oculta
  (`aria-expanded`/`aria-controls`) y recuerda el estado por repositorio durante la sesión.
- Con la barra cerrada y filtros activos se muestra un resumen compacto con su número y los mismos
  chips eliminables, para que quitar un criterio no exija abrir el panel.

### F-02.3 Detalle de commit
Panel lateral: mensaje completo, autor/committer, fechas, padres (navegables), archivos cambiados con estado (A/M/D/R/C/T/U)
y +/−, árbol de carpetas colapsable con filtro por ruta, y diff por archivo. En commits merge se puede elegir
**vs padre 1 / vs padre 2**: la lista de archivos y el diff se recalculan contra el padre elegido. El panel se
comparte con la vista Cambios (mismo árbol y estados) y es plegable cuando no hay ancho suficiente. Si está
plegado, un clic explícito en un commit o `Enter` lo reabre; las flechas solo mueven la selección (#154). Acciones
contextuales (menú y botones): ver diff, copiar ruta, checkout, crear rama aquí, crear tag aquí, cherry-pick,
revert, reset a este commit, copiar hash, explicar con IA.

- **Resumen de cambios estilo GitHub (#428):** las líneas añadidas se muestran en verde y negrita
  (`--ok`), las eliminadas en rojo y negrita (`--danger`) y a su derecha una barra decorativa
  (`aria-hidden`) de 5 cuadros redondeados con verde, rojo y neutro. Con
  `total = añadidas + eliminadas`: si `total > 5`, verdes = `floor(5 × añadidas / total)`,
  rojos = `floor(5 × eliminadas / total)` y grises = `5 − verdes − rojos`; si `total ≤ 5`, un cuadro
  por línea cambiada y el resto grises. El recuento de archivos del panel usa i18n (`es`/`en`).

```gherkin
Escenario: Resumen de un commit con cambios
  Dado un commit con 3296 líneas añadidas y 361 eliminadas
  Cuando lo selecciono en el Historial
  Entonces el panel derecho muestra "+3296" en verde y "−361" en rojo, en negrita
  Y a su derecha 4 cuadros verdes y 1 gris

Escenario: Commit pequeño
  Dado un commit con 2 líneas añadidas y 1 eliminada
  Entonces la barra muestra 2 cuadros verdes, 1 rojo y 2 grises

Escenario: Commit sin líneas cambiadas
  Dado un commit que solo renombra o cambia binarios
  Entonces los 5 cuadros son grises
```

**Visor de archivo en el área central (#365)**: el diff de un archivo del commit se abre en el área central, en
lugar del grafo y no en un modal. El grafo sigue montado debajo, con su scroll y su selección. El panel derecho
sigue visible con el archivo resaltado. La cabecera del visor tiene «← Historial» (`Esc`), la ruta, la posición
«n / total», **Unificado / Dividido** (`S`), archivo anterior/siguiente (`[` / `]`, en orden alfabético de ruta)
y «Abrir en herramienta externa» (F-39.6). Imágenes y binarios usan el visor de F-37. El visor se cierra al
cambiar de commit, al elegir la fila WIP o al cerrar el panel.
```gherkin
Escenario: Abrir un archivo de un commit
  Dado un commit seleccionado en el Historial
  Cuando pulso un archivo en el panel derecho
  Entonces el área central muestra su diff en lugar del grafo
  Cuando pulso "]"
  Entonces se muestra el siguiente archivo del commit
  Cuando pulso Esc
  Entonces vuelve el grafo con la misma selección y scroll
```

**Revisión a pantalla completa**: a la izquierda de «Abrir en herramienta externa», el visor del Historial y el diff
de Cambios tienen un botón de pantalla completa que abre un modal de revisión: diff en grande a la izquierda y una
columna derecha con todos los archivos modificados.
- Desde un commit, el modal tiene dos vistas. **Commit** muestra el mensaje, el autor y los archivos del commit, con
  **Unificado / Dividido** (`S`), archivo anterior/siguiente (`[` / `]`) y **Marcar como visto** (`V`), que pasa al
  siguiente archivo sin ver. El progreso «n / total vistos» se recuerda por commit mientras el Historial siga abierto.
  **Cambios pendientes** es la vista Cambios completa (F-04): preparar por archivo o por líneas, descartar con
  confirmación, conflictos y formulario de commit.
- Desde Cambios se amplía la propia vista, sin perder el mensaje a medio escribir ni las líneas seleccionadas.
- En los cambios pendientes siempre hay un archivo abierto mientras quede alguno: al preparar, descartar o commitear
  el que se ve, se abre el siguiente (conflictos, sin preparar y preparados, en ese orden).
- `Esc` cierra el modal. Con el foco en un campo solo sale del campo, y con un diálogo encima cierra ese diálogo.
```gherkin
Escenario: Revisar un commit a pantalla completa
  Dado un archivo de un commit abierto en el visor del Historial
  Cuando pulso "Revisar a pantalla completa"
  Entonces se abre un modal con su diff y, a la derecha, todos los archivos del commit
  Cuando marco el archivo como visto
  Entonces el progreso aumenta y se abre el siguiente archivo sin ver

Escenario: Hacer commit desde la revisión
  Dado el modal de revisión abierto y un archivo preparado
  Cuando elijo "Cambios pendientes", escribo un resumen y pulso Commit
  Entonces se crea el commit y el modal sigue abierto
```

### F-02.6 Arrastrar ramas en el grafo
Como en los clientes de escritorio, la etiqueta de una rama de la columna «Rama / Tag» se puede arrastrar y soltar
sobre otra fila del Historial.
- **Gesto:** se arrastra la rama local de la fila (o la remota si no hay local) tras moverse 4 px; una copia de la
  etiqueta sigue al puntero, la fila destino se resalta y un `+` indica que soltar ahí tiene acciones. Soltar sobre
  la propia rama o fuera de una fila no hace nada; el clic que sigue al soltar no abre el commit de origen.
- **Menú al soltar** (origen `S`, destino `T`): `Fast-forward de T a S`, `Merge de S en T`, `Rebase de S sobre T` y
  `Reset de S a este commit`. Sobre un commit sin rama solo rebase y reset. Una rama remota solo se integra.
- **Rama actual:** git integra en la rama en checkout, así que fast-forward/merge requieren estar en `T` y
  rebase/reset estar en `S`; el resto aparece deshabilitado con «Haz checkout de X primero».
- **Confirmación:** cada opción abre el wizard correspondiente (merge con estrategia `--ff-only` o `--no-ff`,
  rebase interactivo con la base precargada, reset) con resumen y confirmación; nada se ejecuta al soltar.
- **WIP:** el nodo de «Cambios sin commit» se pinta en la x exacta del carril de HEAD y su línea discontinua
  continúa hasta el nodo de HEAD aunque quede por debajo del tramo visible.

### F-02.7 Acciones de rama, descarte y tamaño del grafo
- **Cambiar a la rama:** el menú contextual de un commit del Historial empieza con «Cambiar a la rama X» por cada
  rama local de esa fila que no es la actual y por cada remota sin local (al cambiar se crea la local que la
  sigue). «Cambiar a este commit» sigue dejando HEAD separado.
- **Barra lateral:** el menú contextual de una rama ofrece «Cambiar a esta rama» (si no es la actual) y, en las
  locales que no son la actual, «Borrar rama…» en rojo, que abre el wizard de borrado con confirmación.
- **Sin selección de texto:** el grafo, las filas de rama de la barra lateral y los menús contextuales no
  seleccionan texto al pulsar con el botón derecho ni al arrastrar una rama.
- **Descartar cambios:** el menú de la fila «Cambios sin commit» incluye «Descartar cambios…» en rojo. Abre una
  confirmación con la lista de archivos y los comandos (`git reset` de lo preparado, `git checkout` y `git clean`
  de lo nuevo). Los archivos en conflicto no se tocan; si solo hay conflictos, no se puede confirmar.
- **Tamaño del grafo:** el menú Columnas tiene «Tamaño del grafo» con − / + del 60 % al 160 % en pasos de 20
  (`graphColumns.graphScale`, 100 por defecto). Escala la separación entre carriles, los nodos, el anillo de
  selección y los avatares; la altura de fila no cambia y ningún nodo se sale de su fila.

### F-02.8 Selección múltiple de commits (#367)
- **Gestos:** `Shift+clic` selecciona el rango desde el ancla (el último commit elegido sin Shift) y
  `Ctrl/Cmd+clic` suma o quita un commit suelto (`Shift` manda sobre `Ctrl/Cmd`). Con el teclado, `Shift+↑/↓`
  amplía o reduce el rango moviendo el foco y `Esc` vuelve a un único commit (el del foco). Un clic normal, o
  elegir un commit desde la barra lateral o la paleta, sustituye la selección.
- **Aspecto y accesibilidad:** las filas elegidas se resaltan (`.multi-selected`) y llevan `aria-selected="true"`;
  la lista es `aria-multiselectable`. Un contador vivo (`role="status"`) anuncia «N commits seleccionados».
- **Panel derecho:** con dos o más commits muestra «N commits seleccionados», la lista y las acciones
  (Squash…, Fixup…, Eliminar (drop)…, Cherry-pick del conjunto…, Revert del conjunto…). El clic derecho dentro de
  la selección conserva la selección y abre un menú con las mismas acciones.
- **Validación (pura, `graph_selection`):** squash y fixup piden al menos dos commits; squash, fixup y drop piden
  commits **contiguos de la rama actual**, sin merges en la selección ni entre ella y HEAD, y sin el commit raíz;
  drop no puede descartar todos los commits reescritos (para eso, reset). Cherry-pick rechaza merges y commits que
  ya están en la rama actual; revert rechaza merges. Una acción no válida aparece deshabilitada con el motivo
  visible (y como descripción accesible).
- Las acciones abren su wizard (F-06); nada se ejecuta desde el menú.

### F-02.5 Grafo inmersivo estilo metro (#173)
Vista de exploración en un modal, sin sustituir el Historial.
- **Entrada:** botón «Expandir grafo» en el Historial, atajo `G` con el Historial visible y comando de la paleta
  «Abrir grafo inmersivo». Modal `90vw × 90vh` (`role="dialog"`, `aria-modal`, foco dentro y retorno al
  botón de origen; el scroll del Historial se conserva porque el Historial no se desmonta).
- **Solo grafo:** líneas (ramas) de color estable, estaciones (commits) con avatar o iniciales, transbordos
  (merges o commits con varias ramas, doble anillo), terminales con badge `M1`, `M2`…, tags (rombo), HEAD
  («estás aquí», anillo discontinuo) y commits sin subir (borde discontinuo). Junto a la estación solo va la rama
  y el mensaje corto, en una rail a la derecha con guía (o pegadas al punto con densidad «Compacta»).
- **Disposición:** `Metro` (octilineal a 0°/45°/90° con esquinas redondeadas, por defecto) o `Topológico` (curvas).
- **Interacción:** hover ilumina la ruta y muestra la tarjeta; clic la fija (mensaje completo, autor, email,
  fechas, hash copiable, líneas, transbordo, padres navegables y archivos con `+/−`; acciones abrir detalle, seguir
  ruta y checkout). La tarjeta nunca tapa la estación: derecha, izquierda o debajo; por debajo de 760 px es un
  bottom sheet. `Esc` suelta la tarjeta y un segundo `Esc` cierra.
- **Cámara:** zoom con la rueda centrado en el cursor (0,2×–4×), `+`/`−` sobre el centro, arrastre con inercia,
  doble clic en estación para acercar y en el fondo para ajustar, `0` ajusta, `F` pantalla completa. Minimapa con
  el rectángulo visible, arrastrable y operable con flechas. Al abrir se encuadra el commit seleccionado o el
  grafo completo; zoom y paneo no se guardan.
- **Niveles de detalle:** a zoom bajo solo ramas; a zoom medio avatares y mensajes; a zoom alto, autor y hash.
- **Filtros que atenúan:** texto (mensaje, hash, ramas), autor/email, merges y rápidos (`Solo mi rama`,
  `Sin subir`, `Solo remotos`, `Con worktree`, `Con tag`) más «aislar línea» (clic en una vía o en la leyenda).
  Enfoque `Contexto` / `Atenuado` (por defecto) / `Ocultar`. Chips eliminables, contador y «Limpiar filtros».
  `Ctrl/Cmd+F` busca; `Enter`/`Shift+Enter` saltan entre coincidencias. Filtrar no mueve la cámara ni pierde la
  selección; la ruta del commit fijado se resalta aunque no coincida.
- **Teclado y lectores:** flechas recorren estaciones conectadas (`↓` primer padre, `→` rama integrada, `↑`/`←`
  hijo), `Enter` fija, `Tab` cambia de línea, `Inicio`/`Fin` van a los extremos de la ruta. El lienzo es un
  `listbox` con `aria-activedescendant` sobre una lista accesible de las estaciones visibles; los filtros y la
  estación fijada se anuncian por `aria-live`.
- **Persistencia:** `AppSettingsDto.graph_focus` (`layout`, `focus`, `labels`, `avatars`, `minimap`) con
  `#[serde(default)]`.
- **Rendimiento:** SVG con una transformación en el grupo del mundo (nítido a cualquier zoom); solo se pintan los
  bloques de 48 filas visibles (+1 de margen) y las páginas siguientes se piden al acercarse al final.
- **Animaciones:** apertura desde el botón, vías que se dibujan en cascada y estaciones que aparecen (≤ 500 ms),
  transiciones de filtro de 220 ms, tarjeta en 120 ms, vuelo de cámara de 360 ms y pulso de 1,6 s solo en la
  estación fijada. Con `prefers-reduced-motion: reduce` no hay animaciones y la cámara salta sin vuelo.
```gherkin
Escenario: Filtrar sin perder contexto
  Dado un grafo con commits de "ana@x.com" y "luis@y.com"
  Cuando filtro por autor "ana@x.com" en el grafo inmersivo
  Entonces las estaciones de ana se ven a color pleno y con halo
  Y las de luis quedan atenuadas, sin desaparecer
  Cuando cambio el enfoque a "Ocultar"
  Entonces solo quedan visibles las coincidencias

Escenario: Fijar la información con clic
  Dado el grafo inmersivo abierto
  Cuando hago clic en una estación
  Entonces la tarjeta queda fijada con mensaje, autor, fecha, hash y líneas
  Cuando pulso Esc
  Entonces la tarjeta se suelta sin cerrar el modal
```

---

## F-03 · Mapa de actividad (cuadraditos) — P0
- Calendario de 53 semanas × 7 días; intensidad en 5 niveles (0, 1–25 %, 25–50 %, 50–75 %, >75 % del máximo en cuartiles).
- Selector: año / últimos 12 meses; filtro por autor(es) y rama.
- Tooltip: "N commits el 12 mar 2026".
- Estadísticas: total commits, racha actual, racha más larga, día más activo, top autores.
```gherkin
Escenario: Calcular niveles de intensidad
  Dado un repositorio con 0, 1, 4 y 10 commits en distintos días
  Cuando se calcula el mapa
  Entonces los días con 0 commits tienen nivel 0
  Y el día con 10 commits tiene nivel 4
```

---

## F-04 · Working tree, staging y commit — P0
- **F-04.1** Lista de archivos *Unstaged* / *Staged* con estado (nuevo, modificado, borrado, renombrado, conflicto).
  El nombre de cada archivo es un botón: `Tab` llega a él, `Intro`/`Espacio` lo elige y `↑`/`↓`, `Inicio` y `Fin`
  recorren la lista. Con más de 500 archivos se pintan por tramos («Mostrar más»); las acciones «todo» afectan a todos.
- **F-04.2** Stage/unstage por archivo, por todos, y **por hunk o líneas** (patch parcial con `git apply --cached`).
  Las líneas que no están en UTF-8 no admiten selección parcial (`vc.diff-not-utf8`): se prepara el archivo completo.
- **F-04.3** Descartar cambios (archivo/hunk) → confirmación con previsualización del diff que se perderá.
- **F-04.4** Formulario de commit: resumen (contador 50/72), descripción, *amend*, firma (`-S` si configurada),
  co-autores, plantilla Conventional Commits (tipo/scope selector). Botón **"✨ Generar con IA"**.
  El mensaje a medio escribir y *amend* se conservan por ruta (repositorio o worktree) durante la sesión al cambiar de
  vista o de pestaña; se vacían al hacer el commit.
- **F-04.5** Validación: no se puede commitear sin staged (salvo amend) ni con resumen vacío.
  El botón Commit deshabilitado muestra debajo el motivo (conflictos, nada preparado o resumen vacío).
- **F-04.6** Un único formulario (`CommitForm`, #277) en la vista Cambios y al pie del panel WIP del Historial.
  Desde #362 es una tarjeta compacta: aviso de hooks (F-29.4), resumen con el botón ✦ de IA dentro del campo,
  descripción opcional, pie con «n archivos», contador «n/72», modelo y un botón circular de commit (su nombre
  accesible y su `title` dicen la acción y la rama: «Commit (3) · main»). Debajo, las casillas **Corregir último**
  (*amend*), **Publicar tras el commit** y **Saltar hooks**, y la identidad.
- **F-04.7** (#362) **Saltar hooks** añade `--no-verify` al commit (el contrato `Commit` lleva `no_verify`, por
  defecto `false`) y se desmarca tras cada commit. **Publicar tras el commit** se recuerda por pestaña durante la sesión
  y publica con las mismas reglas que el botón «Publicar» de la barra. Tras un *amend* no publica solo, porque
  subirlo exigiría forzar el push, que tiene su propio wizard.
  **Push tras commit** publica el worktree del commit aunque al terminar haya otro a la vista. Si hay una operación de
  red en curso espera a que acabe (2 minutos como mucho) y, si no puede, avisa de que no se ha publicado.
- **F-04.8** (#362) Panel WIP limpio: cabecera de una línea («Cambios pendientes · n cambios» y la rama), secciones
  con el título en versalitas, una línea fina y acciones de texto a la derecha (**Preparar todo** en verde,
  **Descartar todo** en rojo, **Quitar todo**), y los botones +/− de cada fila atenuados hasta pasar el ratón.
```gherkin
Escenario: Commit con resumen vacío
  Dado que tengo archivos en staged
  Y el resumen está vacío
  Entonces el botón "Commit" está deshabilitado y se indica "Escribe un resumen"

Escenario: Saltar hooks
  Dado un hook pre-commit que falla
  Y marco "Saltar hooks"
  Cuando hago commit
  Entonces el commit se crea sin ejecutar el hook

Escenario: Push tras commit
  Dado marcada la casilla "Publicar tras el commit"
  Cuando hago commit (sin corregir el último)
  Entonces se publica la rama con las mismas reglas que el botón "Publicar"
```

## F-05 · Ramas — P0
- Panel lateral: locales, remotas, tags, stashes, con ahead/behind (↑2 ↓1).
- **Árbol por prefijo (#382):** las ramas locales se agrupan en carpetas plegables por prefijo (`claude/a`,
  `claude/b` → carpeta `claude`, anidadas por cada `/`), con el número de ramas de cada carpeta. Una carpeta con
  una sola rama no se crea (la rama se ve con su nombre completo). Primero las carpetas y después las ramas
  sueltas, por nombre. Cada rama lleva un punto con el color de su carril en el grafo (respaldo estable por nombre
  si aún no se ha cargado). Lógica pura en `branch_tree.rs`.
- **Remotas en árbol (#390):** bajo cada remoto (también los que ya no están configurados) sus ramas se agrupan en
  carpetas igual que las locales; el prefijo se calcula sin el remoto (`origin/codex/x` → carpeta `codex`). El
  plegado es independiente por remoto y respecto a las locales (`fold_key`). El nombre accesible y el `title` de
  cada fila llevan la rama completa. Las remotas conservan clic, doble clic (checkout), menú contextual, arrastrar
  y soltar, filtrar el grafo e icono de «tiene rama local».
- **Buscador (#384):** campo fijo arriba de la barra lateral (lupa, ✕ para limpiar, `role="searchbox"`) que filtra
  al escribir ramas locales y remotas, tags, stashes y worktrees, sin distinguir mayúsculas ni acentos, por
  coincidencia parcial del nombre completo (`feature/commit-search` sale con `commit` y con `feat/com`: cada trozo
  separado por `/`, en orden, en un segmento). La coincidencia se resalta (`mark.search-hit`). Las secciones y
  carpetas sin coincidencias se ocultan; las demás se despliegan solas con el contador filtrado. Al limpiar vuelve el
  plegado anterior (no se modifica mientras se busca). Sin resultados: «Ningún resultado para «…»». El total se
  anuncia en una región `role="status"`. Teclado: `Mod+Shift+B` (o `/` con la barra enfocada) enfoca el buscador;
  `↑`/`↓` recorren los resultados, `Enter` hace checkout de la rama (o abre el elemento) y `Esc` limpia y devuelve el
  foco al buscador. Lógica pura en `sidebar_search.rs`.
- La barra lateral se pliega con la ✕ de su cabecera y se vuelve a abrir desde el carril de iconos o el botón de
  panel de la barra de herramientas.
- Un clic en una rama local o remota selecciona su commit `head` en el grafo completo (sin filtrarlo), abre el
  panel derecho y desplaza el grafo hasta él, cargando más historial si hace falta (#156); el botón de diana
  filtra el historial por esa rama y el doble clic sigue haciendo checkout.
- **Crear en un worktree nuevo (#370):** el diálogo **Crear rama** (barra, menú contextual de un commit, paleta y
  barra lateral) tiene la casilla «Crear en un worktree nuevo», desmarcada por defecto y con la última elección
  recordada por repositorio. Al marcarla muestra la carpeta sugerida (base de F-16.7, editable, con su espacio libre),
  el color que recibirá el worktree (F-16.6) y «Abrir al terminar» (cambia a la sub-pestaña nueva). El resumen dice
  «Crea la rama `x` desde `y` y un worktree en `…`»; el worktree principal no cambia de rama. Con la carpeta ocupada
  no se puede confirmar y se explica el motivo (F-16.5).
- **Selección múltiple y borrado en lote (#407):** en las ramas locales de la barra lateral, una casilla o
  Ctrl/Cmd+clic alterna la selección y Mayús+clic extiende el tramo visible; la casilla de una carpeta selecciona
  todas sus ramas (con estado intermedio si solo hay algunas). Con selección aparecen el contador y «Eliminar
  seleccionadas (n)»; el menú contextual de la carpeta (clic derecho) ofrece «Seleccionar ramas de la carpeta» y
  «Eliminar todas las ramas de la carpeta». El borrado abre un wizard con resumen por rama (rama actual y ramas
  extraídas en worktrees se omiten con aviso, las no fusionadas se marcan con opción explícita de forzar y aviso de
  pérdida, y se indican los commits sin subir), confirmación con `git branch -d|-D <ramas>` y resultado por rama:
  si una falla, se informa sin abortar las demás. El resumen muestra el SHA completo del último commit (tip) de
  cada rama para poder recuperarla manualmente; el borrado en lote queda en el diario de operaciones y «Deshacer»
  intenta recrear cada rama borrada en su hash anterior (las omitidas o fallidas no se tocan); si alguna recreación
  falla, se intenta el resto y se informa el motivo por rama, dejando la entrada pendiente para reintentar. La vista
  previa es `vc.branchDeletePreview` y el borrado en lote `vc.deleteBranches` (devuelve `OperationOutcomeDto` con
  `branchResults`); lógica pura en `branch_delete.rs` (dominio) y `branch_selection.rs` (UI).
- Crear (desde HEAD / commit / rama), renombrar, borrar (wizard con aviso si no está mergeada), checkout,
  establecer upstream, comparar dos ramas (vista «Comparar», ver F-30).
- Checkout con cambios locales → wizard: "Hacer stash y cambiar", "Llevar cambios", "Cancelar".
- **Arrastrar una rama sobre otra (#369):** en la barra lateral, una rama local o remota se arrastra sobre otra rama
  (local o remota) o sobre la etiqueta de rama local de una fila del Historial. Al soltar aparece un menú con origen
  `S` y destino `T` explícitos: «Fusionar S en T…», «Hacer rebase de S sobre T…», «Rebase interactivo de S sobre T…»,
  «Crear PR de S a T…» (con `gh` instalado y autenticado) y «Comparar S con T» (F-30). Cada acción abre su wizard
  existente ya rellenado (merge con origen y destino, rebase con la base elegida —el interactivo empieza en el plan—,
  PR con base y head) o la vista Comparar; **nunca se ejecuta nada al soltar**.
  - **Validez (pura, `branch_pair`):** la misma rama no admite nada; una remota no es destino de merge ni de rebase;
    una remota no se puede mover (rebase); el rebase mueve la rama en checkout, así que si `S` no es la actual
    aparece deshabilitado con «Cambia a S primero»; crear PR necesita forja conectada. Las acciones no válidas se
    muestran deshabilitadas con el motivo.
  - **Durante el arrastre:** el destino válido se resalta (`.drop-target`); en uno no válido (la misma rama) la fila
    se marca `.drop-invalid` y no se puede soltar. Una región `role="status"` anuncia el origen, el destino y el
    motivo si no es válido.
  - **Alternativa con teclado:** el menú contextual de la rama (clic derecho, tecla Menú o `Shift+F10`, con el foco
    en su primera opción y `Esc` para cerrar) ofrece «Fusionar en…» y «Rebase sobre…», que abren un selector de
    rama con los destinos no válidos deshabilitados y su motivo; al confirmar se abre el mismo wizard.

```gherkin
Escenario: Rebase arrastrando en la barra lateral
  Dado las ramas locales "feature/x" (actual) y "develop"
  Cuando arrastro "feature/x" sobre "develop"
  Entonces aparece un menú con "Hacer rebase de feature/x sobre develop"
  Cuando lo elijo
  Entonces se abre el wizard de rebase con la base "develop" ya seleccionada

Escenario: Misma acción con teclado
  Dado el foco en la rama "feature/x"
  Cuando abro su menú contextual, elijo "Rebase sobre…" y "develop"
  Entonces se abre el mismo wizard
```

## F-06 · Integración de ramas — P1
- **Merge** (wizard): origen → destino → estrategia (ff, no-ff, squash) → previsualización (commits que entran, archivos en conflicto previstos con `git merge-tree`) → ejecutar.
- **Rebase** (wizard) incluido **interactivo visual**: lista arrastrable de commits con acción pick/reword/squash/fixup/drop.
  Como `git rebase`, aplana la historia: los merges no aparecen en la lista ni se reaplican (en un plan →
  `rebase.merge-commit`, sin tocar nada) y los commits que ya están en la base se omiten. «Saltar» descarta solo el
  commit detenido; si era el que recibía un squash/fixup, el siguiente se aplica como pick. Si un hook u otro fallo
  detiene un paso se muestra su error y «Continuar» lo reintenta.
- **Desde las ramas** (#369, F-05): arrastrar una rama sobre otra o «Fusionar en… / Rebase sobre…» abre el
  wizard de merge o de rebase con origen y destino ya elegidos; el de merge sigue mostrando la previsualización y
  los conflictos previstos con `git merge-tree` antes de confirmar.
- **Cherry-pick** (uno o varios commits), **revert**.
- **Squash / fixup / drop desde el grafo** (#367, selección de F-02.8): genera el plan del rebase interactivo sobre
  el padre del commit más antiguo y lo aplica con `vc.rebase` (squash = el más antiguo con el mensaje combinado,
  reword, y el resto fixup; fixup conserva el mensaje del más antiguo; drop los elimina; los commits de encima se
  vuelven a aplicar con pick). Se valida contra `vc.rebasePreview`: si el historial cambió, no se ejecuta.
  - **Resumen** (regla 6): commits que se combinan o desaparecen, rama afectada, commits que se vuelven a aplicar,
    aviso de **force push con lease** si alguno ya está publicado, mensaje combinado editable (squash), comando
    equivalente `git rebase -i <base>` y «Podrás deshacerlo desde Reflog».
  - **Progreso:** cada paso del plan con su estado (pendiente, en curso, hecho, conflicto, error). El rebase anuncia
    `rebase-step i/n <hash>` en su progreso. «Cancelar» detiene el proceso y hace `rebase --abort`. Con un conflicto
    el wizard enlaza con la resolución (F-07) y ofrece «Abortar rebase».
  - Al terminar, el grafo se recarga y queda seleccionado el commit resultante.
  - Cherry-pick y revert del conjunto reutilizan su wizard con los commits en orden de aplicación (cherry-pick del
    más antiguo al más nuevo; revert del más nuevo al más antiguo).

```gherkin
Escenario: Squash de tres commits desde el grafo
  Dado una rama con 3 commits contiguos sin publicar
  Cuando los selecciono con Shift+clic y elijo "Squash…"
  Entonces veo un resumen con los 3 commits que se combinan y el mensaje resultante editable
  Cuando confirmo
  Entonces veo el progreso y al terminar el grafo muestra 1 commit en su lugar

Escenario: Selección no válida
  Dado dos commits no contiguos seleccionados
  Entonces "Squash…" está deshabilitado y explica que deben ser contiguos
```
- **Reset** (wizard): soft / mixed / hard explicado con diagrama de qué pasa con HEAD, índice y working tree.
  «Ver antes de hacer» (#279), con la query `vc.resetPreview` (`ResetPreviewDto`, no muta nada):
  - **Paso 1 · Destino y tipo**: bajo el campo, el destino resuelto (hash corto y asunto). Si la referencia no
    existe se muestra el error y no se puede seguir. Debajo, los tres tipos y **una sola tabla de efectos**
    (HEAD / índice / árbol de trabajo × Soft / Mixed / Hard) con la columna del tipo elegido resaltada.
  - **Paso 2 · Resumen**: «Mixed a `a1b2c3d · asunto`», el diagrama del tipo elegido, el comando y las
    consecuencias: **commits que salen de la rama** (`git log` entre HEAD y el destino, 50 como máximo, con qué pasa
    con sus cambios según el tipo), los que **entran** si el destino no es un ancestro y, solo con `--hard`, los
    **cambios sin commit que se pierden** (sin contar archivos nuevos sin seguimiento ni ignorados). Siempre se
    avisa «Podrás deshacerlo desde Reflog» con el hash actual de HEAD. Con hard hay que escribir la rama actual.
  - Con una operación en curso (merge, rebase…) el resumen lo avisa y no deja confirmar. Si el destino ya es HEAD
    se indica que no sale ningún commit.
  - «Atrás» del pie de los wizards lleva el icono `chevron-left` (sin flecha de texto).

```gherkin
Escenario: Ver qué se pierde antes de un reset --hard
  Dado un repositorio con un commit encima de HEAD~1 y un archivo modificado sin commit
  Cuando abro «Reset…» con destino HEAD~1, elijo Hard y pulso «Revisar»
  Entonces el resumen muestra el hash corto y el asunto de HEAD~1
  Y lista 1 commit que sale de la rama y el archivo modificado como cambio que se pierde
  Y avisa de que podré deshacerlo desde Reflog
```

## F-07 · Conflictos — P0
- **F-07.1** Banner "Merge/rebase en curso: N archivos en conflicto" con acciones Continuar / Abortar / Saltar (rebase).
- **F-07.2** Editor de 3 paneles (ours · resultado · theirs) por bloque de conflicto: "Aceptar nuestro", "Aceptar suyo",
  "Ambos (nuestro primero / suyo primero)", edición manual del resultado. Navegación siguiente/anterior conflicto.
  Las resoluciones sin guardar se conservan aunque se refresque el estado (stage de otro archivo, fetch, foco); solo
  se vacían al elegir otro archivo o si cambia el contenido del que se edita.
- **F-07.3** **Resolver con IA** (si hay proveedor configurado): por bloque o archivo completo. La IA recibe base,
  ours, theirs y el mensaje de los commits implicados; devuelve propuesta + explicación. La propuesta se muestra como
  diff sobre el resultado y el usuario la **acepta, edita o descarta** — nunca se aplica sola. Una respuesta
  cortada por el límite de tokens no es una propuesta: se informa del error (`ai.truncated`).
- **F-07.4** "Resolver todo con IA": recorre todos los archivos en conflicto, deja cada propuesta pendiente de revisión
  y muestra un resumen con nivel de confianza; nada se marca como resuelto sin confirmación por archivo.
- **F-07.5** Marcar resuelto (`git add`) solo cuando no quedan marcadores `<<<<<<<`/`>>>>>>>`. Un título subrayado
  con `=======` (Markdown, reStructuredText) no cuenta como marcador si no hay ningún otro. Si dentro de un bloque hay
  más de un separador posible, no se ofrece «Aceptar nuestro/suyo» para él: se edita a mano, para no perder texto.
- **F-07.6** **Conflict Wizard** (#368): recorrido guiado que se abre desde el banner («Resolver conflictos…») y
  solo cuando, en la misma ruta, se pasa de 0 archivos en conflicto a alguno (al fallar un merge, rebase,
  cherry-pick, pull o stash pop); abrir un repositorio que ya estaba en conflicto o cambiar de worktree no lo abre.
  Pasos:
  1. **Resumen**: operación, rama, lados «nuestro» (`HEAD`) y «suyo» (rama o commit que entra) explicados en
     lenguaje claro según la operación —en un rebase están invertidos: «nuestro» es la base nueva y «suyo» tu
     commit—, «commit N/M» en rebases/am, asunto del commit que se aplica, nº de archivos y bloques, y opciones
     (resolver, abortar y, en rebase/am, saltar el commit).
  2. **Archivos**: lista con progreso (resueltos / total) y el editor de F-07.2 con la IA de F-07.3 (la propuesta
     nunca se aplica sola). Atajos con el foco en el editor y fuera de campos de texto: `O` nuestro, `T` suyo,
     `B` ambos (nuestro primero), `⇧B` ambos (suyo primero), `N`/`J` siguiente bloque y `P`/`K` anterior.
  3. **Revisión**: diff de `HEAD` al resultado de cada archivo (`git diff HEAD -- <ruta>`) y «Marcar como resuelto»;
     un archivo con marcadores no se puede marcar (F-07.5) y se vuelve a editar.
  4. **Continuar**: resumen y «Continuar merge/rebase/cherry-pick/revert/am» (`vc.operation.continue`). Si el
     siguiente commit del rebase vuelve a chocar, el wizard vuelve al resumen con el nuevo «commit N/M». Sin
     operación (stash pop) el botón es «Terminar».

  Se puede **abortar** en cualquier paso con un resumen de lo que se descarta (rama a la que se vuelve y archivos
  marcados/pendientes). Contrato: query `vc.conflictSession` (`{ repo }` → `ConflictSessionDto`: operación, rama,
  `ours`, `theirs`, `commitSummary`, `step {current,total}`, `sidesSwapped`, `canSkip`, archivos con nº de bloques
  y `hasMarkers`) y `vc.conflictResultDiff` (`{ repo, path }` → diff unificado). El paso se lee del plan de rebase
  de Arka (`.git/arka-rebase.json`) o de `rebase-merge/msgnum`+`end` / `rebase-apply/next`+`last`; la rama que
  entra en un merge, de `MERGE_MSG`. No duplica lógica de git: marcar, continuar, saltar y abortar reutilizan
  F-07.5 y F-07.1.
```gherkin
Escenario: La IA propone una resolución
  Dado un archivo con un bloque en conflicto y un proveedor de IA configurado
  Cuando pulso "Resolver con IA" en ese bloque
  Entonces veo la propuesta como diff y su explicación
  Y el bloque no cambia hasta que pulso "Aceptar propuesta"

Escenario: No se puede marcar resuelto con marcadores
  Dado un archivo que aún contiene "<<<<<<<"
  Entonces "Marcar como resuelto" está deshabilitado

Escenario: Resolver un merge con conflictos paso a paso (F-07.6)
  Dado un merge detenido con 2 archivos en conflicto
  Cuando abro "Resolver conflictos…"
  Entonces veo el resumen con 2 archivos pendientes
  Cuando resuelvo y marco ambos archivos
  Entonces el paso final ofrece "Continuar merge" y al confirmarlo se crea el commit de merge

Escenario: Rebase con varios commits en conflicto (F-07.6)
  Dado un rebase detenido en el commit 3 de 7
  Entonces el wizard indica "commit 3/7" y explica qué es "nuestro" y "suyo" en un rebase
```

## F-08 · Remotos y sincronización — P0
- Fetch (todos / uno, prune), pull (merge o rebase), push (con upstream, tags), **force push con lease** solo vía wizard.
  Si el lease falla porque el remoto cambió, el wizard vuelve a la revisión con la lista de commits actualizada y
  borra la confirmación escrita: nunca se reintenta sobre commits que nadie ha visto.
- Gestionar remotos: añadir, renombrar, cambiar URL, borrar.
- Añadir un remoto desde GitHub (#159): si `gh` está instalado y autenticado, el paso **Datos** ofrece
  **Manual** o **Elegir de GitHub**. El picker reutiliza **Mis repos** (búsqueda, propietario usuario/organización,
  visibilidad, lenguaje y fecha) y al elegir autocompleta nombre (`origin` si es el primero; si no, el nombre del
  repositorio), URL de fetch (`clone_url`) y de push (la misma). Los campos siguen editables y pasan por
  `ValidateRemote`. Se avisa y se bloquea el alta si el nombre o la URL normalizada (sin `.git`, sin barra final,
  host case-insensitive) ya existen; si `gh` falta, no hay sesión o falla la lista, se muestra un aviso compacto con
  reintento y el modo manual sigue disponible.
- Indicador de progreso y errores comprensibles (auth, rechazado por no fast-forward → sugerir pull).
- **F-08.1** **Fetch automático** del repositorio abierto: cada N minutos (Ajustes → General, «Traer automáticamente»:
  Desactivado, 1, 5, 10, 15, 30 o 60 min; **5 por defecto**; el dominio acepta 0–120 y `0` lo desactiva; los ajustes
  guardados antes de existir el campo lo reciben con 5) se ejecuta `git fetch --all --prune` sobre la pestaña activa.
  - Es **desatendido**: nunca pide credenciales (`GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `GIT_ASKPASS`
    vacío, `SSH_ASKPASS_REQUIRE=never`), tiene tiempo límite (120 s) y sigue usando las credenciales de las cuentas
    conectadas (F-23.2). El fetch manual conserva su comportamiento (el gestor de credenciales puede preguntar).
  - No se lanza si ya hay un fetch/pull/push en curso en ese repositorio, si la ventana está oculta
    (`document.hidden`) o si el repositorio no tiene remotos. Mientras corre, Traer/Actualizar/Publicar quedan deshabilitados.
  - El plazo cuenta desde el último intento (manual o automático, con o sin éxito) o, si no lo hay, desde que se abrió
    el repositorio o se cambió el ajuste. El temporizador se rearma al cambiar el ajuste y se limpia al cerrar la
    pestaña o cambiar a otra.
  - Al terminar con éxito se compara la huella de ramas remotas y tags de antes y después del fetch. Solo si cambió
    (alguna referencia avanzó, se creó o se podó; o no se pudo leer alguna de las dos) se recargan estado
    (ahead/behind), ramas remotas e Historial con el refresco habitual; si es la misma, la vista no se recarga.
    Lo mismo vale para el botón **Traer** (fetch manual), que en ese caso avisa «Cambios traídos: no hay novedades en el remoto».
  - La barra del repositorio muestra un indicador discreto («Traído hace 2 minutos», «Comprobando remotos…» con el
    icono de Traer girando) y, si hay commits por traer, un aviso «↓3 en origin/main». Un fallo **no** abre modales
    ni toasts: el indicador pasa a aviso y el tooltip muestra el error. Si la ventana no tiene el foco y las
    notificaciones están activas (F-28), el **primer** fallo seguido se avisa por el sistema; mientras siga fallando
    no se insiste, y tras un éxito vuelve a avisarse.
  - Fuera de alcance: el fetch automático de los repositorios de Proyectos/Inicio que no están abiertos (siguen con
    «Traer todos» manual y el refresco local de F-19.5, que no hace red).
```gherkin
Escenario: Fetch automático cada 5 minutos
  Dado un repositorio abierto con remotos y el ajuste "Traer automáticamente" en 5 min
  Cuando pasan 5 minutos con la ventana visible y sin otra operación de red
  Entonces se ejecuta un fetch desatendido de todos los remotos con prune
  Y la barra muestra cuándo fue el último fetch y "↓N en <upstream>" si hay commits por traer

Escenario: Fetch automático desactivado
  Dado el ajuste "Traer automáticamente" en "Desactivado"
  Cuando pasan 5 minutos
  Entonces no se ejecuta ningún fetch
```

## F-09 · Stash — P1
- Crear (mensaje, incluir untracked), listar, ver diff, aplicar, pop, borrar.
- **F-09.1** Aviso de cambios que git no pudo guardar en el stash: tras crear el stash, si siguen quedando cambios
  (p. ej. repositorios o worktrees anidados que `git stash -u` ignora), se muestra un aviso con las 3 primeras rutas y
  «(+N)» si hay más. Si no se incluyen untracked, los archivos untracked no cuentan como restos: es lo esperado.
- **F-09.2** **Stashes en el grafo (#364)**: `StashDto.base` es el commit sobre el que se creó (primer padre del
  commit del stash, leído con `%P` en `git stash list`). Cada stash se pinta como una etiqueta violeta discontinua
  `stash@{n}` al principio del mensaje de la fila de su base, solo si esa fila está cargada (no se fuerza la
  paginación). Al pulsarla se selecciona el stash: la fila base queda resaltada y el panel derecho muestra una barra
  con **Aplicar**, **Aplicar y borrar** (pop) y **Borrar**. Pop y Borrar pasan por el wizard de confirmación de
  siempre, que busca el índice vigente por commit. Debajo van los archivos del stash, con el mismo detalle y visor
  central que un commit. Un clic en un stash de la barra lateral lo revela en el Historial, cargando páginas como
  al revelar una rama.
```gherkin
Escenario: Seleccionar un stash desde el grafo
  Dado un stash creado sobre el commit "abc123"
  Cuando abro el Historial
  Entonces la fila "abc123" muestra la etiqueta "stash@{0}"
  Cuando la pulso
  Entonces el panel derecho muestra sus archivos y las acciones "Aplicar", "Aplicar y borrar" y "Borrar"
```

## F-10 · Tags — P1
- Crear ligero/anotado, borrar local/remoto, push de tags.

## F-11 · Historial de archivo y blame — P1
- Historial de un archivo (`--follow`) y blame con autor/fecha por línea.
- **F-11.1 Vista central «Historial del archivo»** (#372): se abre en el área central (como el visor de archivo
  de #365) desde el visor del archivo, el diff de Cambios, el menú contextual del árbol de archivos, la paleta
  («Historial de `ruta`») y el panel lateral F-11, que pasa a abrir esta vista. La cabecera muestra «Historial», la
  ruta y la rama/ref desde la que se lee el historial. Arriba va una **línea de vida** a todo el ancho: eje de meses y
  años proporcional entre el primer y el último commit, un punto por commit con avatar (Gravatar opt-in o iniciales y
  color del autor), agrupación con contador de los commits muy próximos, tooltip con autor, fecha, hash corto y
  asunto, e indicador del commit seleccionado. A la izquierda, la lista paginada de commits (`skip`/`limit`) con
  avatar, autor, fecha, hash corto, asunto y estado del archivo (A/M/D/R); los renombrados muestran la ruta anterior
  con «Renombrado desde…» y los commits previos conservan su ruta de entonces. A la derecha, el diff del archivo en
  el commit seleccionado reutilizando `DiffView` (unificado/dividido y visor binario F-37), con «Abrir en herramienta
  externa» y «Ver commit en el Historial». La selección está sincronizada entre lista, línea de vida y teclado:
  `←`/`→` y `[`/`]` recorren los commits, `Inicio`/`Fin` van a los extremos y `Esc` cierra; al llegar al final se
  carga la página siguiente. La línea de vida es un `listbox` navegable que anuncia el commit seleccionado y cumple
  contraste AA en tema claro y oscuro.
```gherkin
Escenario: Abrir el historial desde el visor de un archivo
  Dado el visor central abierto en "include/swift/AST/Evaluator.h"
  Cuando pulso el botón "Historial del archivo"
  Entonces veo la línea de vida con un punto por cada commit que tocó el archivo
  Y la lista de esos commits con el más reciente seleccionado y su diff a la derecha

Escenario: Navegar por la línea de vida
  Dado el historial de un archivo con commits en 2018 y 2023
  Cuando pulso el punto de diciembre de 2020
  Entonces se selecciona ese commit en la lista y se muestra su diff

Escenario: Archivo renombrado
  Dado un archivo que se renombró en un commit anterior
  Entonces la lista muestra los commits de antes del renombrado con su ruta anterior
```

## F-12 · Asistente IA — P0 (OpenRouter, chat, commits, conflictos), P1 (resto)
Ver [06](06-integracion-ia.md).
- **F-12.1** Configurar proveedor (wizard): proveedor → clave API → modelo (lista dinámica) → probar conexión.
- **F-12.2** Generar **título y descripción** del commit a partir del diff staged: rellena los campos *Resumen* (≤ 72,
  Conventional Commits opcional) y *Descripción* (qué y por qué, viñetas) del formulario, en streaming; ambos quedan
  editables y se puede "Regenerar" o "Solo título". Idioma configurable (es/en). Con modelos razonadores
  (p. ej. `openrouter/free`) se deja margen de tokens al razonamiento y se pide esfuerzo bajo, para que siempre
  quede respuesta.
```gherkin
Escenario: Generar título y descripción
  Dado que tengo cambios en staged y un proveedor configurado
  Cuando pulso "✨ Generar con IA"
  Entonces el campo Resumen se rellena con "feat(auth): añade login con GitHub"
  Y el campo Descripción se rellena con el detalle de los cambios
  Y no se hace commit hasta que pulso "Commit"
```
- **F-12.3** Explicar commit/diff en lenguaje llano. Desde el detalle del commit, «Explicar con IA» abre el
  asistente (F-12.7), adjunta el commit y envía la petición. La respuesta separa la prosa de los **hallazgos
  estructurados**: bugs, posibles fallos, puntos fuertes y sugerencias, cada uno con título, detalle y
  archivo:línea opcionales. El modelo los emite en un bloque `arka-findings` que se valida y se quita del texto
  visible (y si el bloque está mal formado o incompleto se muestra la respuesta normal sin JSON crudo). Las
  categorías vacías no aparecen, y cada sección lleva icono, color y contador (Bugs rojo, Posibles fallos amarillo,
  Puntos fuertes verde, Sugerencias azul; el color nunca es la única señal). Al pulsar un hallazgo se ve su detalle
  y, si tiene archivo:línea, se puede abrir en Cambios. Los hallazgos ocupan una columna derecha que solo aparece
  cuando hay datos, se puede cerrar, expandir a todo el ancho y redimensionar, y recuerda su ancho. Se pliega
  debajo de la conversación en paneles estrechos. Cada respuesta tiene copiar, volver a este punto y rehacer, y
  muestra el modelo, los tokens **estimados** y un coste aproximado orientativo con precios de referencia (el
  proveedor no informa del uso real). El selector de modelo está junto al botón de enviar. El Markdown admite
  tablas, separadores y saltos de línea forzados (`<br>`); el resto del HTML se muestra como texto.
- **F-12.4** Generar título y descripción de PR a partir de los commits de la rama.
- **F-12.5** Sugerir resolución de conflicto.
- **F-12.7** **Chat con la IA** (panel lateral "✨ Asistente", `Ctrl/Cmd+I`): conversación en streaming sobre el repo
  actual. Se puede **adjuntar contexto** con chips: cambios staged/unstaged, un commit, una rama vs. otra, un archivo,
  la PR actual o los conflictos. Si existe índice de memoria, se añade automáticamente un bundle citado y acotado
  (sin MCP) con símbolos, consumidores, tests, decisiones y hechos negativos. Si la pregunta trata de **cambios
  pendientes** (revisar, diff, sin commitear…) y no hay chip de staged/unstaged, se adjuntan en vivo `git status`
  (incluidos archivos nuevos sin seguimiento), los diffs staged y sin preparar y un extracto de los archivos nuevos;
  la IA los revisa directamente en vez de pedir que se ejecute `git status`/`git diff`. En «Investigar», la
  herramienta `git` del agente ofrece el mismo estado con `kind: status`. Muestra cuántos tokens/caracteres se
  enviarán antes de enviar. El compositor es una sola caja redondeada con el campo arriba; debajo, a la izquierda,
  adjuntar, selector de proveedor/modelo con indicador de capacidades (p. ej. visión) y la etiqueta del contexto
  usado con su antigüedad («Memoria · hace 2 d»); a la derecha, el anillo con el porcentaje de contexto y el botón
  redondo de enviar/parar. La línea de ayuda recuerda `@` para mencionar, `/` para comandos rápidos y que la IA
  puede equivocarse. Los modos (Contexto/Investigar/Plan) son compactos, las sugerencias tienen el tamaño de su
  contenido y nada se estira al redimensionar. En la cabecera: separar en ventana (panel acoplado), pantalla
  completa y cerrar (ventana aparte).
- **F-12.8** **Biblioteca de prompts**: prompts guardados con nombre y variables (`{{diff}}`, `{{branch}}`,
  `{{commits}}`), incluidos de serie ("Revisa este diff", "Escribe tests para…", "Resume la rama") y editables.
- **F-12.9** Las respuestas con bloques de comandos git muestran "Ejecutar paso a paso" (nunca ejecución directa) y
  las que proponen mensaje de commit/PR, "Usar como mensaje".
- **F-12.10** Historial local de conversaciones por repositorio. La barra izquierda se puede ocultar en el panel
  y en la ventana independiente. En la **ventana aparte** hay una columna izquierda con «Nueva conversación», las
  conversaciones agrupadas por fecha (Hoy, Últimos 7 días, Anteriores), la activa resaltada y un menú «…» por
  conversación con renombrar, archivar y borrar (con confirmación); «Archivadas» queda fijo abajo con su contador.
  Las conversaciones abiertas se muestran en pestañas. Al cambiar de pestaña se conservan el borrador, los adjuntos,
  el modo y el último plan durante la sesión. Cerrar una pestaña conserva la conversación guardada. El backend
  expone `assistant.historyRename` y `assistant.historyArchive` (commands CQRS) y lista `archived` en las
  conversaciones guardadas.
  Si la respuesta llega con el panel desmontado (otra pestaña a la vista) se guarda igual, se avisa y se abre al
  volver; si falla, la pregunta vuelve al borrador.
- **F-12.6** Responder en streaming (texto aparece progresivamente) y poder cancelar.
```gherkin
Escenario: Generar commit sin proveedor configurado
  Dado que no hay proveedor de IA configurado
  Cuando pulso "✨ Generar con IA"
  Entonces se abre el wizard de configuración de IA
```

## F-13 · GitHub (vía `gh`) — P1
Ver [07](07-integracion-github.md).
- **F-13.1** Detectar `gh` y estado de autenticación; guía si falta. Centro de notificaciones:
  hilos sin leer, badge y acciones para abrir o marcar como leídas. (#278) Sin `gh` o sin sesión, la vista no muestra
  pestañas ni contadores: un único estado vacío con la acción para continuar. (#375) Si `gh` **no está instalado**,
  el repositorio no muestra la pestaña **GitHub** (ni en la barra ni en el menú «Herramientas»); la guía de
  instalación sigue en Ajustes → Integraciones. Con `gh` instalado y sin sesión, la pestaña se mantiene con su guía.
- **F-13.2** Listar PRs abiertas (estado de checks, revisores, rama) y ver detalle.
- **F-13.3** Crear PR (wizard): base → head → título/descripción (✨ IA) → draft/reviewers/labels → crear.
- **F-13.4** Checkout de una PR (`gh pr checkout`).
- **F-13.5** Listar issues abiertas con labels y filtros; ver detalle; crear issue; crear rama desde issue.
- **F-13.6** Crear repositorio en GitHub (F-01.3), clonar de la lista (F-01.4) y elegir un repo para añadirlo como
  remoto del repositorio abierto (#159). El picker de **Mis repos** se comparte entre clonar y añadir remoto.
- **F-13.7** Sin remotos, la pestaña **GitHub** del repositorio se muestra deshabilitada (también en el menú «Herramientas»)
  (`aria-disabled`, con la explicación en el tooltip y en `aria-description`); las flechas del `tablist` la saltan,
  en el menú «Herramientas» se puede enfocar pero no elegir y, si era la vista activa, se vuelve al Historial (#288).
- **F-13.8** (#375) Pestañas que **se ocultan**: **Cambios** sin archivos preparados, sin preparar ni en conflicto, y
  **GitHub** sin `gh` instalado. Las ocultas no están en la barra ni en el menú «Herramientas», no entran en la
  navegación con flechas, `Inicio`/`Fin` ni en el reparto entre barra y menú. Si la vista activa queda oculta (se
  restaura de la sesión, se pide por atajo o paleta, o desaparecen los cambios estando en Cambios) se vuelve al
  Historial. Mientras no se conoce el estado del repositorio o de `gh` no se oculta ni se redirige nada. Cuando
  vuelven a aparecer cambios, «Cambios» reaparece con su contador.

## F-14 · Ajustes — P0
- Identidad git (user.name/email global y por repo), tema (oscuro/claro/sistema), idioma (es/en),
  ruta del binario git, proveedor de IA por defecto, comportamiento de pull (merge/rebase).

## F-15 · Terminal de auditoría — P1
- Panel "Qué ha ejecutado Arka": lista de comandos git/gh ejecutados con su salida, para aprender y depurar.

## F-16 · Worktrees — P0
**Historia**: Como usuario quiero trabajar en varias ramas a la vez con worktrees, viéndolos y cambiando entre ellos
como si fueran pestañas, sin recordar comandos.

- **F-16.1** Selector de worktrees en la barra del repositorio (#281): un botón con el color, el icono de worktrees
  (`layers`, no el de rama) y la rama del worktree activo (y el número de worktrees si hay más de uno) abre un panel
  con una "sub-pestaña" por worktree con rama, número de cambios sin commit, marca del principal, selector de
  color (muestra cuadrada con flecha, distinta del punto) y sus acciones (bloquear, eliminar con icono de papelera),
  más «+ Nuevo worktree» y «Limpiar huérfanos». Clic = cambiar el contexto de toda la vista a ese worktree.
  El nombre accesible del botón empieza por la rama visible. `Escape`, elegir un worktree o abrir un diálogo desde
  el panel lo cierran y devuelven el foco al botón; al cerrar ese diálogo, el foco vuelve también al botón.
  Con más de un worktree, el panel incluye un **buscador** que recibe el foco al abrirlo y filtra por rama o por
  nombre de carpeta (parcial, sin mayúsculas ni acentos), resalta la coincidencia y avisa si no hay resultados.
  `↑`/`↓` recorren las filas, `Enter` elige el primer resultado y `Escape` limpia la búsqueda antes de cerrar el panel.
  Al cambiar de worktree no se muestra el estado del anterior mientras llega el del nuevo (ni si falla): las acciones
  de Cambios solo operan sobre archivos del worktree activo.
- **F-16.2** Crear worktree (wizard 3 pasos): **rama** (existente o nueva desde X) → **carpeta** (sugerida:
  `../<repo>.worktrees/<rama>`) → **resumen** → `git worktree add [-b <nueva>] <ruta> <ref>`. Se abre en una sub-pestaña.
  (#370) También desde el diálogo **Crear rama** (F-05) con «Crear en un worktree nuevo»: `git worktree add -b` en una
  sola operación con las validaciones de F-16.5. Si git crea la rama y falla el worktree, el adaptador borra la rama
  (solo si no existía antes) para no dejarla huérfana.
- **F-16.3** Eliminar worktree (wizard): muestra cambios sin commit que se perderían; opción "forzar" solo si hay
  cambios y tras confirmación escrita del nombre; ofrece borrar también la rama si está mergeada. Mientras borra,
  el wizard muestra la fase en curso (cerrar terminales, comprobar cambios, borrar la carpeta, borrar la rama) y el
  tiempo transcurrido; si borrar la carpeta pasa de 15 s, explica que git borra archivo a archivo y puede tardar
  minutos con `vendor/`, `node_modules/` o builds.
- **F-16.4** Bloquear/desbloquear (`lock`/`unlock`) con motivo, y "Limpiar huérfanos" (`git worktree prune`) mostrando qué se eliminará.
- **F-16.6** **Color por worktree**: cada worktree recibe un color estable (paleta de 8, asignado por orden de
  creación y editable con un selector). El color se usa en: su sub-pestaña, el borde superior de la vista, sus pestañas
  de terminal (F-18), su etiqueta en el grafo (el commit HEAD de cada worktree lleva un chip de su color) y la barra
  de estado. El color elegido se persiste por ruta de worktree. Tras elegirlo, el foco vuelve al botón de color de
  ese worktree (o al selector si ya no está).
- **F-16.7** **Ubicación de worktrees en otro disco**: carpeta base configurable (global y por repo), p. ej. una unidad
  externa con más espacio para compilar. El wizard muestra las unidades disponibles con **espacio libre** y avisa si
  queda poco (< 5 GB). Si la unidad no está montada, el worktree aparece como "🔌 unidad desconectada" (no se borra)
  y se ofrece "Reintentar" o "Limpiar" (prune) explícitamente.
- **F-16.8** **Borrar todos los worktrees** desde el panel Salud (wizard): resumen de los worktrees secundarios con
  su estado → confirmación escrita del nombre del repo. Nunca toca el principal ni las ramas; omite los bloqueados,
  los desconectados, los que no dejan leer su estado y, salvo que se marque "forzar", los que tienen cambios sin
  commit, y avisa de los omitidos y de los que fallen. Solo borra las rutas que se mostraron en el resumen (si siguen
  existiendo) y siempre opera sobre el repositorio base, aunque haya otro worktree activo; si el activo se borra,
  vuelve al principal. Cierra antes sus terminales (F-18.6).
- **F-16.5** Validaciones: no se puede crear un worktree de una rama ya extraída en otro worktree; la carpeta destino no debe existir o debe estar vacía.
```gherkin
Escenario: Crear worktree para una rama nueva
  Dado un repositorio abierto en "main"
  Cuando creo un worktree con rama nueva "feature/login" desde "main"
  Entonces se ejecuta "git worktree add -b feature/login <ruta> main"
  Y aparece una sub-pestaña "feature/login" activa

Escenario: Colores distintos por worktree
  Dado un repositorio con 3 worktrees
  Entonces cada sub-pestaña tiene un color distinto
  Y las terminales de cada worktree usan el mismo color que su sub-pestaña

Escenario: Rama ya en uso por otro worktree
  Dado que "develop" está extraída en otro worktree
  Cuando intento crear un worktree con "develop"
  Entonces veo "Esta rama ya está abierta en <ruta>" y la opción "Ir a ese worktree"
```

## F-17 · Mantenimiento y optimización — P1 (botón "Optimizar" P0)
- **F-17.1** Botón **"🗜 Optimizar repositorio"**: muestra tamaño actual (`git count-objects -vH`) → ejecuta
  `git gc --prune=now` (o `--aggressive` en modo avanzado) con progreso → muestra tamaño antes/después y ahorro.
- **F-17.2** Panel "Salud del repo": objetos sueltos, packs, tamaño, ramas remotas obsoletas, worktrees huérfanos,
  con acciones de un clic: `fetch --prune`, `worktree prune`, `remote prune`, `git maintenance run`.
  Es un **dashboard a todo el ancho** de la pestaña, con datos reales únicamente:
  - Cabecera con el estado global (pill «Repositorio sano», «Requiere atención» o «Necesita mantenimiento») y
    «Actualizar».
  - **Puntuación de salud** 0–100 % en un anillo (función pura): resta por objetos rotos de `git fsck` (40),
    basura en el almacén (10), objetos sueltos (1 punto cada 25, máx. 10), ramas remotas obsoletas (3 c/u, máx. 15),
    worktrees huérfanos (5 c/u, máx. 15), ≥ 50 packs (5) y mantenimiento sin programar (1). Sano ≥ 90, atención
    60–89, crítico < 60 o con objetos rotos. Junto al anillo, comprobaciones de integridad, referencias remotas,
    worktrees y mantenimiento pendiente (✓ / ! / sin verificar).
  - **Recomendaciones** ordenadas por prioridad con «Optimizar repositorio» (wizard F-17.1) y la acción de la primera
    (podar, limpiar, programar o verificar; las destructivas piden confirmación con el comando).
  - **Almacén de objetos**: tamaño total y barra apilada sueltos/empaquetados con recuento, packs y tamaño.
  - **Evolución del repositorio**: Arka guarda como máximo **una muestra de tamaño al día** por repositorio
    (`vc.repoSizeSample.record`, retención 120 días) al abrir o recalcular la pestaña, y la gráfica de área muestra los
    últimos 7, 30 o 90 días (`vc.repoSizeHistory`). Con menos de dos días muestra un estado vacío.
  - Tarjetas de ramas remotas, worktrees e integridad con su detalle desplegable, y **mantenimiento programado** con
    estado, frecuencia (la más alta de las tareas), próxima ejecución aproximada, «Ejecutar ahora» y «Programar».
  - Animaciones (entrada escalonada, anillo y contador, barra que crece, línea que se dibuja, brillo al recalcular)
    que se desactivan con `prefers-reduced-motion`.
- **F-17.3** Verificar integridad (`git fsck`) con resultado legible.
- **F-17.4** Programar mantenimiento automático (`git maintenance start/stop`).
```gherkin
Escenario: Optimizar muestra el ahorro
  Dado un repositorio de 120 MB
  Cuando pulso "Optimizar" y termina el proceso
  Entonces veo "120 MB → 84 MB (−30 %)"

Escenario: Puntuación de salud con datos reales
  Dado un repositorio con 17 objetos sueltos y el mantenimiento sin programar
  Cuando abro la pestaña "Salud"
  Entonces el anillo muestra "98 %" y la pill "Repositorio sano"
  Y la recomendación dice "Hay 17 objetos sueltos…" junto a "Optimizar repositorio"

Escenario: La evolución no inventa datos
  Dado que solo hay una muestra de tamaño guardada
  Cuando abro la pestaña "Salud"
  Entonces "Evolución del repositorio" muestra "Aún no hay suficiente histórico" en vez de una gráfica
```

## F-18 · Terminales por worktree — P0
**Historia**: Como usuario quiero abrir terminales dentro de cualquier worktree sin salir de Arka, para lanzar tests,
servidores o comandos en cada rama en paralelo.

- **F-18.1** Panel inferior "Terminal" (plegable, `Ctrl/Cmd+J`) con **pestañas de terminal**; cada pestaña está ligada
  a un worktree y muestra su rama como título (`feature/login · zsh`). Al desplegar el panel dentro de un repositorio
  se abre directamente una terminal en el worktree activo si aún no tiene ninguna; plegar y desplegar no duplica
  sesiones y cerrar la última pestaña con el panel abierto no abre otra.
  Las sesiones sobreviven a cambiar de pestaña de repositorio: al volver, cada terminal conserva su historial y la
  salida que llegó mientras tanto. Cerrar la pestaña del repositorio cierra sus terminales y lo avisa.
- **F-18.2** Botón "＞_" en cada sub-pestaña de worktree y en el menú contextual: "Abrir terminal aquí" → nueva
  pestaña de terminal con `cwd` = ruta del worktree.
- **F-18.3** Al cambiar de worktree, el panel filtra/resalta las terminales de ese worktree (opción "mostrar todas").
- **F-18.4** "Abrir en terminal del sistema" (Terminal/iTerm en macOS, Windows Terminal/PowerShell en Windows,
  `x-terminal-emulator`/GNOME Terminal/Konsole en Linux), configurable en Ajustes.
- **F-18.5** Shell configurable (por defecto `$SHELL` / PowerShell). Cerrar el worktree avisa si hay terminales con
  procesos vivos.
- **F-18.6** Eliminar un worktree (F-16.3) cierra antes sus terminales, previa confirmación.
- **F-18.7** Cerrar una terminal (pestaña, app o recarga de la ventana) termina también sus trabajos en segundo plano
  (`cmd &`); lo lanzado con `nohup` o `setsid` sobrevive (ADR-0007).
```gherkin
Escenario: Abrir terminal en un worktree
  Dado un worktree "feature/login" en "/repos/app.worktrees/feature-login"
  Cuando pulso "Abrir terminal aquí"
  Entonces aparece una pestaña de terminal "feature/login" con el directorio de trabajo en esa ruta
```

## F-19 · Vista de proyectos — P0
**Historia**: Como usuario con muchos repositorios quiero una vista general de todos mis proyectos, para saber de un
vistazo dónde tengo trabajo pendiente y saltar a él.

- **F-19.1** Pantalla «Repositorios» (entrada de la barra lateral de Inicio, F-19.8): rejilla de **tarjetas** (o modo lista) con: nombre, ruta,
  rama actual, nº de worktrees (puntos de color F-16.6), cambios sin commit, ahead/behind respecto al upstream,
  último commit (mensaje + fecha relativa), **mini-mapa de actividad** de las últimas 12 semanas y, si hay `gh`,
  nº de PRs/issues abiertas.
- **F-19.2** **Grupos** (p. ej. "Trabajo", "Personal", "OSS"): crear, renombrar, borrar, arrastrar tarjetas entre
  grupos; un repo pertenece a 0..1 grupo. Favoritos arriba. Favoritos, cada grupo y «Sin grupo» son chips de la
  barra de filtros (junto a «Todos», «Con cambios»…, con su contador), con «+ Nuevo grupo» al final; se suelta una
  tarjeta sobre un chip para moverla y el chip muestra renombrar/borrar al pasar el ratón. «Todos» quita grupo y filtros.
- **F-19.3** Búsqueda por nombre/ruta y filtros rápidos: "con cambios", "por detrás del remoto", "con PRs abiertas".
- **F-19.4** Acciones rápidas por tarjeta: abrir, fetch, pull, abrir terminal, abrir en el explorador, optimizar, quitar.
  A la vista solo van «Abrir» y «Terminal» (con texto); el resto está en un menú «⋯» (`aria-haspopup="menu"`,
  flechas/Inicio/Fin, `Esc` devuelve el foco al botón y un clic fuera lo cierra). Si la carpeta ya no existe solo
  quedan «Mover a grupo…» y «Quitar de la lista». La acción principal de la cabecera depende del estado: «Traer
  todos» con repositorios; sin ninguno desaparece y la principal es «Abrir». El estado vacío ofrece Abrir, Clonar y
  Escanear carpeta…; un filtro no disponible (p. ej. «Con PRs abiertas») sigue enfocable y explica el motivo.
- **F-19.5** "Traer todos" con progreso global; refresco en segundo plano configurable (por defecto cada 10 min, desactivable).
  Ese refresco solo relee el estado local de las tarjetas (no hace red); el fetch automático del repositorio abierto
  es F-08.1 y no se aplica a las tarjetas.
- **F-19.6** "Escanear carpeta…": busca repos git en una carpeta (profundidad configurable) y permite añadirlos en bloque.
- **F-19.7** El estado de las tarjetas se calcula de forma perezosa (solo tarjetas visibles) y en paralelo limitado (máx. 4 procesos git).
- **F-19.8** **Inicio (dashboard)**: pantalla de arranque (su pestaña de la barra de título también se llama «Inicio») con barra lateral (Inicio, Repositorios, Pull Requests,
  Issues, Asistente IA, favoritos, estado del MCP y modelo de IA). Es una herramienta, no una landing (#275): abre
  con «Continuar», los 4 últimos repositorios abiertos con su rama y lo pendiente («N cambios sin commit»,
  «↓N commits por integrar», «↑N commits por publicar» o «Al día», con singular y plural); debajo, las estadísticas en una sola fila (repos, PRs, issues, con cambios, en revisión),
  tabla de repositorios con filtros (la rama tiene al menos 120 px y la actividad es un sparkline de 64 px)
  (todos, favoritos, con cambios, inactivos ≥ 30 días sin commits) y menú de acciones, actividad reciente, PRs,
  tareas sugeridas a partir del estado real (revisar PR, pull, commit, push, indexar memoria) y cobertura de memoria.
  Las tareas sugeridas salen de reglas, no de la IA: cada una lleva el icono de su motivo (↓ por traer, ↑ por
  publicar, ● sin commitear). Pull y push no se ejecutan desde Inicio: abren el repositorio en «Comparar» con los
  commits que entrarían o saldrían (ver antes de hacer). En el primer arranque (sin ningún repositorio) Inicio es
  un estado vacío con Abrir, Clonar y Escanear carpeta….
  Las PRs/issues se consultan con `gh` en los 8 repos más relevantes (favoritos primero). La vista de tarjetas de
  F-19.1 pasa a la sección "Repositorios". Animaciones suaves que respetan `prefers-reduced-motion`.
- **F-19.9** Barra superior con buscador (abre la paleta F-53, `Ctrl/⌘+K`) y botón de terminal: con un repositorio
  activo despliega su terminal integrada (F-18); en Inicio deja elegir repositorio (integrada o del sistema).
```gherkin
Escenario: Filtrar proyectos con cambios
  Dado 5 proyectos, 2 de ellos con cambios sin commit
  Cuando activo el filtro "con cambios"
  Entonces solo veo esas 2 tarjetas

Escenario: Escanear una carpeta
  Dado una carpeta con 3 repositorios git en subcarpetas
  Cuando la escaneo
  Entonces veo los 3 repositorios seleccionables y puedo añadirlos en bloque
```

## F-20 · Perfiles de identidad (quién firma los commits) — P0
**Historia**: Como usuario que trabaja en repos personales y de empresa quiero tener varios perfiles (nombre, email,
firma) y que cada repo use el correcto, pudiendo cambiarlo en un clic, para no subir commits con el email equivocado.

- **F-20.1** Gestionar perfiles: crear/editar/borrar con *nombre del perfil* ("Trabajo"), `user.name`, `user.email`,
  clave de firma opcional (GPG o SSH, `user.signingkey` + `gpg.format`), firmar por defecto (sí/no) y color/emoji.
- **F-20.2** Asignar un perfil a un repo → escribe `git config --local user.name/user.email[/user.signingkey/commit.gpgsign]`.
- **F-20.3** **Reglas automáticas**: por carpeta (`~/work/**`) o por host/owner del remoto (`github.com/mi-empresa/*`).
  Al abrir un repo sin identidad local se aplica la regla que coincida (la más específica) y se avisa con un toast.
- **F-20.4** **Selector en la barra de estado** y en el formulario de commit: muestra avatar + email activos; cambiarlo
  aplica el perfil al repo (o solo a este commit con `--author`, opción "solo este commit").
- **F-20.5** Aviso preventivo: si el email del repo no coincide con la regla aplicable (o no hay identidad), el botón
  Commit muestra "⚠ Vas a commitear como X" con opción de cambiar.
- **F-20.6** Importar la identidad global actual como primer perfil al iniciar por primera vez.
  Al sincronizarla después, el perfil se busca por email; el nombre solo lo identifica si es el perfil global activo.
  Otro perfil con el mismo nombre y distinto email no se modifica: se crea uno nuevo.
```gherkin
Escenario: Regla automática por carpeta
  Dado un perfil "Trabajo" con email "ana@empresa.com" y regla "~/work/**"
  Cuando abro "~/work/api" que no tiene identidad local
  Entonces se configura user.email "ana@empresa.com" en ese repo
  Y veo "Perfil Trabajo aplicado"

Escenario: Email inválido
  Cuando creo un perfil con email "ana@"
  Entonces veo "Introduce un email válido" y no se puede guardar
```

## F-53 · Paleta de comandos y atajos — P1
**Historia**: Como usuario que trabaja con el teclado quiero abrir cualquier acción desde una paleta con búsqueda,
sin recordar dónde está cada botón, y consultar los atajos disponibles.

- **F-53.1** **Paleta** con `Ctrl/Cmd+K`: overlay modal con búsqueda difusa por nombre, sinónimos y sección;
  `↑/↓` para navegar, `Enter` para ejecutar, `Esc` para cerrar, contador de resultados y estado vacío.
- **F-53.2** **Acciones**: abrir/cerrar pestañas de repositorio; ir a Historial, Cambios, Actividad, GitHub y Salud;
  mostrar/ocultar Terminal, Auditoría y Asistente; fetch/pull/push; commit (solo con cambios preparados);
  nueva rama; stash/pop; nuevo tag; nuevo worktree; optimizar; ajustes; tema y la ayuda de atajos. La paleta no
  se lista a sí misma (#280).
- **F-53.3** **Sin duplicar lógica**: las acciones delegan en el `Store` y en las vistas/wizards existentes. Las
  operaciones destructivas conservan sus confirmaciones y wizards.
- **F-53.4** **Atajos con registro central**: `Ctrl/Cmd+K` paleta, `Ctrl/Cmd+T` añadir repositorio (#361), `Ctrl/Cmd+/` ayuda, `Ctrl/Cmd+J` terminal,
  `Ctrl/Cmd+I` asistente, `Ctrl/Cmd+Enter` commit, `Ctrl/Cmd+1..5` vistas, `Ctrl/Cmd+,` ajustes y (#280)
  `Ctrl/Cmd+Shift+F` fetch, `Ctrl/Cmd+Shift+L` pull y `Ctrl/Cmd+Shift+P` push del repositorio activo, con las
  mismas reglas que los botones de la barra (sin rama remota, push publica la rama; sin remoto, con HEAD
  desacoplado o, en pull, sin rama remota, un aviso explica por qué no se hace nada). La ayuda se
  pinta desde el mismo registro que resuelve los eventos y añade la sección **Grafo** con `G` y las teclas que
  solo actúan con el foco en el grafo (`↑/↓`, `Home/End`, `Enter/Espacio`, `←/→`, `Tab/Shift+Tab`, `+/-`, `0`,
  `F`, `Ctrl/Cmd+F`, `Esc`).
- **F-53.7** **Ranking** (#280): el título gana a los sinónimos y, dentro del título, el principio (del título o
  de una palabra) gana a una subcadena: «rama» → «Nueva rama» antes que «Nuevo worktree». Un único contador de
  resultados.
- **F-53.8** **Proveedores** (#280): con un repositorio activo la paleta busca también ramas locales y remotas
  (`VcBranches`, revela su tip en el grafo), los commits de la primera página del Historial con su filtro
  (`VcHistory`, por mensaje, hash corto o autor) y los archivos con cambios (`VcStatus`, abre Cambios). Solo salen
  al escribir, como mucho 8 por proveedor y nunca por una subsecuencia suelta.
- **F-53.9** **Teclas según el sistema** (#280): el componente `Kbd` escribe `⌘⇧K` en macOS y `Ctrl+Shift+K` en
  Windows/Linux, con las letras en mayúscula y `Esc`, `Enter`/`↩`, `Espacio` escritas igual en toda la app; el
  lector de pantalla oye los nombres (`Cmd+Shift+K`).
- **F-53.5** **Guardia de escritura**: los atajos globales no se disparan con el foco en `input`, `textarea`,
  `select` o `contenteditable`; la excepción es `Ctrl/Cmd+K`, que siempre abre o cierra la paleta.
  Tampoco actúan con un diálogo modal abierto (salvo salir y cerrar la propia ayuda de atajos). Con varios diálogos
  apilados, `Esc` cierra solo el de encima. Los atajos con símbolo (`/`, `,`) admiten Shift, porque en teclados como el
  español o el alemán hace falta para escribirlo.
- **F-53.6** **Accesibilidad**: `role="dialog"`/`listbox`, `aria-activedescendant`, foco atrapado durante la paleta
  y devuelto al cerrar, etiquetas `aria-label`, foco visible y contraste AA.
- **F-53.7** **Chips de filtro (#363)**: con un repositorio abierto, `author:`/`autor:`, `path:`/`ruta:`,
  `branch:`/`rama:`, `hash:` y `msg:`/`mensaje:` seguidos de un valor y un espacio se convierten en un chip
  (`palette_query.rs`). Un clic en el chip lo devuelve al campo para editarlo, la × lo quita y Retroceso con el
  campo vacío quita el último. Con chips, la paleta lista los commits que cumplen el filtro equivalente
  (`VcHistory`, hasta 200) y el contador dice «N commits en el historial».
- **F-53.8** **Mostrar en el grafo (#363)**: con resultados, la última opción es «Mostrar solo estos en el grafo ·
  N commits» (`N+` si se llega al tope): aplica ese filtro al Historial del worktree visible y lo muestra.
```gherkin
Escenario: Filtro por autor como chip
  Cuando abro la paleta y escribo "author:mei search"
  Entonces "author: mei" se muestra como chip
  Y los resultados son commits de "mei" que contienen "search"

Escenario: Filtrar el grafo desde la paleta
  Dado 3 commits encontrados
  Cuando elijo "Mostrar solo estos en el grafo"
  Entonces el Historial muestra solo esos 3 commits con el filtro activo visible

Escenario: Ejecutar una acción desde la paleta
  Dado un repositorio abierto con cambios preparados
  Cuando pulso Ctrl/Cmd+K y escribo "subir"
  Entonces la paleta muestra "Push al remoto" como primera opción
  Cuando pulso Enter
  Entonces se ejecuta el push y la paleta se cierra

Escenario: Los atajos no interrumpen la escritura
  Dado el foco en el resumen del commit
  Cuando pulso Ctrl/Cmd+J
  Entonces no se abre la terminal
  Pero Ctrl/Cmd+K sigue abriendo la paleta

Escenario: Ayuda de atajos
  Cuando pulso Ctrl/Cmd+/
  Entonces veo la lista de atajos agrupada por secciones
  Y una sección "Grafo" con sus teclas

Escenario: Buscar una rama desde la paleta
  Dado un repositorio con la rama "feature/login"
  Cuando pulso Ctrl/Cmd+K y escribo "login"
  Entonces la sección "Ramas" muestra "feature/login"
  Cuando pulso Enter
  Entonces el Historial selecciona el tip de "feature/login"
```

## F-21 · Índice de contexto del repositorio para asistentes (MCP) — P1

**Historia**: Como desarrollador que trabaja con asistentes (Claude Code, Codex, OpenCode…) quiero que el asistente
encuentre en una sola consulta los símbolos, consumidores, tests, cambios y decisiones de este repositorio, para
gastar menos tokens y menos tiempo investigando, con citas verificables y sin exponer secretos.

**Contexto de producto**: épica [#130](https://github.com/josAlba/Arka-git/issues/130), milestone «Contexto del
repositorio para asistentes», propuesta [contexto-arquitectura](../propuestas/contexto-arquitectura.md) y
[ADR-0009](../adr/0009-indice-de-contexto-sqlite-y-mcp.md). El índice es local y autoritativo; UI, IPC y MCP son
derivados. Engram y `gh` son enriquecedores opcionales: sin ellos el producto funciona completo.

**Invariantes** (se conservan en todas las subsecciones): fuente única local; un escritor por base y lectores por
snapshot (WAL); ámbito nacido del estado de Git; presupuesto en bytes determinista; frescura explícita
(`indexed_rev`, `stale`, `dirty`); confianza explícita (`EXTRACTED`, `INFERRED`, `AMBIGUOUS`) y hechos negativos;
todo lo externo es un puerto con implementación nula; sin secretos (deny-list al indexar y redacción al servir).

### F-21.1 Extractor y consultas que alimentan el contexto — #131

- Spike con timebox (2–3 días) y sin código de producción; el entregable es el ADR-0009 y sus mediciones.
- Comparar Graphify (como oráculo), un extractor Rust con tree-sitter y rust-analyzer/`cargo metadata` sobre
  métodos, consumidores y un renombrado real, con un consumidor en otro crate.
- Documentar precision/recall, proporción de aristas `AMBIGUOUS`, tiempos y coste de distribución.
- Definir el contrato mínimo de consultas: símbolo, consumidores, fragmento y repo map.
- La primera fase usa el extractor heurístico propio de `arka-core`; lo dudoso se marca, no se inventa.

### F-21.2 Persistencia de hechos y relaciones por repositorio — #132

- Un SQLite por repositorio en `memoria/<repo_id>/index.sqlite`; nunca una base global. `registry.sqlite` solo
  resuelve identidad y alias, nunca guarda contexto.
- Esquema versionado con `PRAGMA user_version`, WAL, `busy_timeout`, FTS5 y publicación atómica del snapshot.
- Tablas `nodes`, `edges`, `gaps`, `revisions`, `files` y `meta`; `confidence` en nodos y aristas; tipos nuevos se
  admiten sin migración.
- El índice no duplica el código: `path`, `span`, `hash` y extractos acotados.
- Los worktrees comparten base y se separan por `worktree_id`; mover la carpeta o cambiar de worktree no duplica la
  base ni pierde el índice.
- El mismo `(rev, consulta, presupuesto)` produce el mismo resultado.
- Eliminar la memoria de un repositorio borra solo su base y su entrada de registro.

### F-21.3 Indexación Rust en segundo plano y reanudable — #133

- Indexar símbolos y relaciones con exclusiones configurables mientras Arka está abierta.
- Watcher con debounce sobre archivos y sobre `.git` (HEAD, refs, index); polling como respaldo. Invalidación por
  `mtime` + hash; un checkout, rebase o cambio de worktree invalida lo necesario sin reindexar todo.
- Exclusiones: `target/`, `.git/`, binarios, no UTF-8, symlinks, submódulos, archivos grandes/generados; respetar
  `.gitignore` y `.arkaignore`.
- Deny-list de secretos **antes de leer**: `~/.ssh`, `.env*`, `*.pem`, `*.key`, credenciales, `.aws`,
  `.config/gh/hosts.yml`.
- Tras cerrar durante una actualización, reanudar sin duplicados y conservar la última instantánea completa.
- Progreso por archivo, pausa real y cancelación con `Ctx`; medir duración, CPU en reposo y tamaño en Arka.

### F-21.4 Estado de indexación y consulta en la UI «Memoria» — #134

- Mostrar el estado por fase (escaneo, extracción, enlace, persistencia, pausa, desactivado, error), con pausa y
  reanudación.
- Al cambiar de repositorio, mostrar su estado, su última revisión indexada y el tamaño de **su** índice.
- Ofrecer repo map y búsqueda de símbolos con consumidores, con navegación al código.
- Mostrar `stale`, `dirty` y un acceso a «Diagnóstico» (F-21.26).
- Permitir eliminar el índice de ese repositorio indicando cuánto espacio libera.
- La pestaña se llama «Memoria» y va justo antes de «Salud».
- La pestaña ocupa todo el ancho. En el centro, dos vistas en pestañas, ambas pensadas para responder preguntas y no
  para enseñar el proceso de indexación:
  - **Mapa** (la vista por defecto): un bloque por módulo (`memory.moduleMap`), agrupado por crate o carpeta de primer
    nivel.
    - El área del bloque es proporcional a sus símbolos y su color indica la salud: proporción de funciones sin test,
      riesgos señalados por la IA (F-21.33) y aristas `AMBIGUOUS`.
    - Las flechas son las dependencias entre módulos (llamadas y usos agregados), con grosor según el peso.
    - Al pasar el ratón por un módulo se resaltan sus dependencias y quién depende de él. Al pulsarlo, un panel muestra
      sus archivos, símbolos centrales, tests, funciones sin test y las últimas notas de commits que lo tocan.
    - Una leyenda explica el tamaño y el color, y un filtro deja ver solo los módulos con riesgos o sin tests. Como
      mucho se pintan 60 módulos (los más relevantes) y se indica cuántos se omiten.
  - **Historia**: línea de tiempo vertical de la rama principal (`memory.commitTimeline`). Cada commit muestra su fecha,
    asunto, autor y los módulos que toca (como chips del mismo color que el mapa). Si tiene nota de la IA, también
    muestra el resumen, la intención, las decisiones y los riesgos. Los merges se distinguen de los commits directos y
    los commits sin nota aparecen atenuados con la acción «Revisar con IA».
- La indexación en curso se ve como una barra de progreso por fase encima de las vistas, no como animación.
- A la derecha, el estado, las acciones y las pestañas Actividad, Símbolos, Commits (F-21.33) y MCP. Con
  `prefers-reduced-motion` no hay transiciones. Las vistas se adaptan al ancho disponible, sin desplazamiento
  horizontal de la página.

### F-21.5 Servidor MCP: herramientas y recursos del contexto — #135

- Con Arka abierta y MCP activo, un cliente consulta el repo map y un símbolo con ruta, líneas y revisión.
- Exponer `neighbors`, `shortest_path`, `explain`, `god_nodes` y `graph_stats` con presupuesto.
- Recursos `repo://map` y `repo://symbol/{id}` además de herramientas; paginación con cursor y truncado explícito.
- Aislamiento entre repositorios y respuestas con `indexed_rev`, `stale`, `truncated` y `next_cursor`.
- Servidor dentro del proceso Rust; solo `127.0.0.1`, nunca `0.0.0.0`; Streamable HTTP con versión fijada,
  validación de `Host`/`Origin` contra DNS rebinding, token efímero y permisos 0600 (ACL en Windows).
- Tests negativos: otro repositorio, token inválido y origen no permitido.

### F-21.6 Activar, conectar y revocar clientes MCP — #136

- Probar una instalación limpia con un cliente real por sistema; registrar la matriz de compatibilidad.
- Arka escribe la configuración de Claude Code, Codex y OpenCode con copia de seguridad y vista previa; si no puede,
  guía al usuario.
- Desactivar bloquea consultas nuevas **y cierra las existentes**; salir de Arka cierra el servicio.
- Volver a abrir con MCP activado restablece el acceso sin comandos ni arranques manuales.
- Revocación por cliente y por repositorio; el servidor es de solo lectura.
- Atiende como máximo 32 conexiones a la vez; las que sobran se cierran.

### F-21.7 Reservada (no aplicable en esta épica)

Se reserva el número para futuras extensiones del contrato MCP que #130 deja fuera de alcance (chat, exportación,
aportes de asistentes, etc.). No genera issue ni criterio de aceptación en esta oleada.

### F-21.8 Reconstruir la evolución de un método desde Git — #138

- Seguir un método anterior a la instalación de Arka a través de un renombrado, citando SHA y diff.
- Combinar `git log -L :fn:ruta`, `--follow` y similitud de AST con umbral; cubrir también partial clone
  (`--filter=blob:none`), no solo shallow.
- Mostrar incertidumbre si la correspondencia es ambigua o el clon es superficial; nunca presentar una inferencia
  como hecho.
- Limitar coste con rango máximo de commits y caché de resultados.

### F-21.9 Explicar una decisión desde commits, ADR, issues y PR — #139

- Partiendo de una issue, recuperar la explicación documentada con su fuente.
- Orden de fuentes: mensaje de commit, ADR del repositorio, issue/PR vía `gh` y código.
- Distinguir motivo documentado de inferencia. Sin `gh` autenticado, degradar a evidencia local sin fallar.
- Si nadie documentó el motivo, devolver la evidencia local y decirlo explícitamente.

### F-21.10–21.15 Reservadas (no aplicables en esta épica)

Números reservados para funcionalidades que #130 excluye: chat interno, portabilidad/export/import, generación de
commits, revisión de PR como vista propia, comparación de ramas, riesgos de merge, autostart, detección de
incidencias y grafo de personas. No se especifican en esta oleada.

### F-21.16 Eliminar el índice del repositorio — #146

- Desde Memoria, confirmar el repositorio con su nombre, detener su indexación y eliminar el índice y las cachés.
- Las consultas MCP dejan de devolver datos de inmediato.
- Al reiniciar, la indexación permanece desactivada para ese repositorio hasta pulsar «Crear memoria».
- Verificar que se conservan el código, el historial Git y el índice de otros repositorios.
- El flag «indexación desactivada» va por identidad de repositorio, no por ruta, para sobrevivir a mover el
  directorio; borrado verificado en Windows (sin handles abiertos).

### F-21.17–21.22 Reservadas (no aplicables en esta épica)

Números reservados para extensiones de contexto y MCP no incluidas en el alcance de #130. No generan issues ni
criterios en esta oleada.

### F-21.23 Medir ahorro de tokens y tiempo con un baseline — #153

- Banco publicado (Arka Git y un repositorio ajeno) con 10 tareas de implementación, revisión, diagnóstico y
  explicación.
- Baseline medido con el mismo cliente, `temperature 0`, misma revisión y versión, sin Arka.
- Registrar tokens de entrada, tiempo hasta la evidencia y lecturas de archivo.
- Reducir la mediana de tokens y de tiempo sin perder evidencia para el mismo diagnóstico.
- Resultados por caso, distinguiendo medido de estimado. Sin telemetría externa: la medición se queda en local.
- Umbral de éxito explícito: ≥ 30 % de ahorro de mediana y evidencia preservada.

### F-21.24 Servicio de contexto: repo map y get_context — #158

- `repo_map` devuelve, en un presupuesto de bytes acotado, módulos, símbolos más centrales, entry points y tests.
- `get_context(task, scope, intent, budget_bytes)` devuelve un bundle único, deduplicado y con citas.
- Cuatro capas: `repo_map` → `search` (preview con IDs) → `get_context` (bundle) → `explain`/`source` (detalle).
- `intent` admite `implement`, `review`, `diagnose` y `explain`; `scope` admite `repo`, `branch`, `worktree`,
  `staged_diff`, `diff`, `issue`, `pr` y `symbol`.
- Cada respuesta incluye `indexed_rev`, `head_rev`, `stale`, `dirty`, `truncated` y `next_cursor`.
- Los hechos negativos («sin consumidores», «sin tests», «no documentado») se devuelven como resultado.
- El mismo `(rev, intent, scope, budget_bytes)` produce el mismo bundle y se cachea.
- Cada fragmento se marca como dato no confiable (`untrusted`): el código puede contener instrucciones.

### F-21.25 Conector opcional Engram: decisiones en el bundle — #160

- Sin Engram instalado, el bundle es idéntico y no hay error, aviso bloqueante ni configuración extra.
- Con Engram accesible, `get_context` añade hasta N aportes relevantes con origen, fecha y referencia.
- Timeout corto y degradación explícita a «no disponible», sin bloquear el resto del bundle.
- La búsqueda usa `GET /search?q=…` (Engram exige `q`) y, si Engram es local, `cwd` con la ruta del repositorio,
  para que Engram elija el mismo proyecto que sus agentes.
- Solo lectura: este conector nunca escribe en Engram (los agentes sí, vía F-44.2, y Arka solo si el usuario activa
  F-21.34). No se acopla a su esquema: usa API HTTP local o MCP, nunca el SQLite directamente.
- El merge lo hace Arka: dedupe por cita, mismo presupuesto y origen marcado. Los aportes que son notas publicadas
  por Arka (`topic_key` `arka/commit/…`) se descartan, porque ya están en la memoria local.
- Puerto `ContextEnricher` con `NullEnricher` por defecto; adaptador Engram solo en infraestructura.

### F-21.26 `arka doctor`: diagnóstico de índice y MCP — #161

- Comprobar `user_version`, `PRAGMA quick_check`, frescura (`indexed_rev` frente a HEAD), tamaño y permisos de la
  base del repositorio activo.
- Verificar la coherencia del registro (`repo_id` ↔ ruta) y detectar worktrees huérfanos.
- Verificar que las exclusiones de secretos están activas y que el índice no contiene rutas absolutas de `$HOME`.
- Informar del estado de MCP (activo, puerto, clientes) sin exponer el token.
- Salida legible y `--json`, con código de salida distinto por gravedad (0 sano, 1 avisos, 2 errores).
- Se ejecuta con `arka-git --doctor`. En Windows la app no tiene consola: si la salida no está redirigida, el informe se
  muestra en un cuadro de diálogo; `arka-git --doctor | more` lo escribe en la terminal.
- Solo lectura: no repara, no migra y no escribe. Nunca imprime claves ni contenido de archivos excluidos.

### F-21.27 Contrato del agente para usar el contexto — #163 (PAUSADA)

> **PAUSADA** — no empezar hasta que el usuario lo indique.

- Publicar un `SKILL.md` (o equivalente por cliente) con el flujo
  `repo_map` → `search` → `get_context` → `explain`/`source`.
- Descripciones de herramientas que digan cuándo usarlas y cuándo no; ejemplos de implementar una issue, revisar un
  diff y diagnosticar un bug.
- Regla explícita: no leer un archivo completo si el bundle ya responde.
- Medir el efecto con el banco de F-21.23: mismo modelo, con y sin contrato.
- Instalación sin pasos manuales para Claude Code, Codex y OpenCode. Versionado junto al contrato MCP.

### F-21.28 Índice de tests a símbolos — #164

- Mapear cada test a los símbolos que ejercita mediante análisis estático (llamadas directas y transitivas).
- `get_context` incluye los tests relevantes cuando `intent=implement|review|diagnose`.
- Devolver «sin tests» como hecho negativo cuando no hay mapeo.
- Medir la cobertura del mapeo sobre Arka Git (símbolos con test identificado).
- No ejecutar tests ni requerir instrumentación.
- Heurística inicial test → llamadas → símbolos, marcada como `INFERRED`; macros y tests generados se marcan como
  ambiguos antes que inventar. Integrar en el grafo existente, sin tabla paralela.

### F-21.29 Índice de documentos: ADRs, README y guías — #165

- Indexar `docs/**/*.md`, `README*`, `CONTRIBUTING*` y ADRs con títulos, rutas y anclas.
- Enlazar documentos con símbolos, issues y PRs por referencias textuales (`F-xx`, ADR, rutas).
- `explain` cita el documento con ruta y sección.
- Distinguir documento vigente de histórico (por ejemplo, un ADR sustituido).
- Respetar exclusiones y no indexar documentos con secretos.
- Sin embeddings: FTS5 más enlaces explícitos, para que el «por qué» no dependa de servicios externos.

### F-21.30 Redacción de secretos y PII al indexar y servir — #166

- Excluir antes de indexar: claves AWS/GitHub/Slack/Stripe, JWTs, `.env*`, `*.pem`, `*.key`, `~/.ssh`, `.aws` y
  `gh/hosts.yml`.
- Redactar emails, IPs, tokens y rutas absolutas de `$HOME` antes de servir un fragmento.
- Tests con fixtures por tipo de secreto: el índice no debe contenerlos.
- `arka doctor` verifica que la redacción está activa.
- Nunca registrar en logs el contenido redactado ni el original.
- La redacción ocurre en dos límites: al indexar y al servir. Mejor un falso positivo que una fuga.
- Las asignaciones a un nombre de secreto se redactan con prefijo o sufijo (`DB_PASSWORD=`, `clientSecret:`), con la
  clave entre comillas (JSON) y con tipo (`const API_KEY: &str = "…"`). También las claves de URL
  (`https://usuario:clave@host`), `Authorization` y los tokens de GitHub, GitLab, Atlassian y de los proveedores de IA.
- No se redacta el código que solo nombra un secreto: tipos (`token: String`), llamadas (`secret = get_secret()`),
  variables ni referencias (`${DB_PASSWORD}`, `{{ clave }}`). En `CLAVE=valor` siempre se redacta.

### F-21.31 Presupuesto de contexto por cliente y capacidad — #167

- Cada conexión MCP declara una capacidad o usa un perfil por cliente.
- `repo_map` y `get_context` ajustan el presupuesto al perfil sin cortar evidencia crítica.
- Perfiles iniciales para Claude Code, Codex y OpenCode, configurables: `claude` 64 000, `codex` 32 000,
  `opencode` 48 000, `small` 12 000; por defecto 24 000 bytes.
- La respuesta indica el presupuesto aplicado y si se truncó.
- Cambiar de perfil no invalida la caché por revisión.
- Presupuesto en bytes; tokens solo para métricas. Evitar que un cliente con ventana pequeña reciba un bundle
  pensado para otro.

### F-21.32 Banco de evaluación reproducible en CI — #168

- Fixtures versionados (Arka Git y un repositorio ajeno) con 10 tareas y respuesta esperada:
  `docs/eval/casos-contexto.json` (E01–E10).
- Script reproducible que compare baseline frente a Arka: tokens, tiempo, lecturas de archivo y evidencia
  recuperada.
- `temperature 0`, mismo cliente y versión, misma revisión; semilla y parámetros registrados.
- Salida por caso y agregada (mediana), con umbral de éxito explícito (≥ 30 %).
- Ejecutable en CI sin claves (modo seco) y en local con un cliente real.
- Si el baseline no mejora, el banco falla el job; no solo avisa. Distinguir medido de estimado y reutilizar las
  tareas de F-21.23.

### F-21.33 Revisión de commits con IA en la memoria

La IA lee cada commit o merge y guarda en la memoria del repositorio **qué cambia y para qué, las decisiones técnicas
y los riesgos o deuda** que se ven en el diff. Así `get_context`, `explain`, MCP y el chat pueden responder «por qué»
aunque el mensaje del commit no lo diga. Decisión técnica en
[ADR-0012](../adr/0012-revision-de-commits-con-ia-en-la-memoria.md).

- **Nota por commit**: resumen (2–3 frases), intención, decisiones y riesgos. Cada nota guarda el SHA, el asunto, el
  autor, la fecha, si es un merge, las rutas tocadas y el modelo que la generó. Siempre es `INFERRED`: es una lectura
  de la IA, no un hecho documentado.
- **Automática y opcional por repositorio** (desactivada por defecto): al activarla se apunta la fecha de activación y
  solo se revisan los commits nuevos de HEAD (primer padre) a partir de esa fecha. El historial anterior nunca se
  revisa solo. Cada vez que HEAD cambia, los commits nuevos entran en una cola en segundo plano, que se puede cancelar.
  El vigía mira para ello `HEAD` y su registro (también los de un worktree enlazado), aunque no cambie ningún archivo.
- **Revisión manual del historial**: solo commits de la rama principal (`origin/HEAD`, o en su defecto `main`,
  `master` o `trunk`), siguiendo el primer padre para que cada merge cuente como una unidad, del más reciente al más
  antiguo, sin los que ya tienen nota y con un máximo de N (por defecto 50, tope 500). Antes de empezar se muestra un
  resumen con el número de commits y una estimación de bytes y tokens, y hay que confirmarlo.
- **Coste acotado**:
  - El diff que se envía se corta a un presupuesto en bytes (24 000 por defecto) y la nota indica si se truncó.
  - Un commit enorme se revisa en modo resumen: mensaje, estadística y lista de archivos, sin diff.
  - Un commit sin cambios no llama a la IA.
  - La revisión automática tiene un tope diario (30 commits por defecto) y al llegar a él se para y lo dice.
    Cuenta cada respuesta del modelo, también las que no se pueden interpretar; tras dos respuestas inservibles, ese
    commit deja de intentarse solo hasta reiniciar la app (a mano se puede siempre).
  - La revisión manual solo gasta lo que se confirmó.
- **Privacidad**: los archivos de la deny-list (F-21.30) se quitan del diff, y el resto se redacta con la misma
  política antes de salir del equipo. Nunca se guardan ni se registran en logs el diff ni la respuesta en bruto.
- **Sin IA configurada** no se encola nada, y la UI lo explica con un enlace a la configuración de IA. Si la IA
  devuelve algo que no se puede interpretar, ese commit queda como fallido con el motivo, sin nota inventada, y se
  puede reintentar.
- **Consumo**:
  - `get_context` añade hasta 5 notas cuyas rutas coinciden con el bundle o con la tarea, como hechos `commit-note` /
    `commit-risk` citados con `commit:<sha>`.
  - `explain` las usa como evidencia no documentada (`documented = false`).
  - Las notas también están en la pestaña «Memoria».
- **UI «Memoria» → pestaña «Commits»**: activar o desactivar la revisión automática, ver el uso del día respecto al
  tope, el progreso y la cola, la lista de notas (resumen, decisiones, riesgos, modelo y si se truncó) y el asistente
  «Revisar historial de la rama principal».
- Las notas se guardan en el índice del repositorio (`index.sqlite`): borrar la memoria (F-21.16) las borra también.

```gherkin
Escenario: Revisión automática de un commit nuevo
  Dado un repositorio con IA configurada y la revisión automática activada
  Cuando hago un commit
  Entonces en segundo plano se crea una nota con resumen, intención, decisiones y riesgos
  Y get_context sobre un archivo de ese commit incluye la nota citada como commit:<sha> e INFERRED

Escenario: Revisar el historial de la rama principal con coste conocido
  Dado un repositorio con 5000 commits en main
  Cuando pido revisar los últimos 50
  Entonces veo cuántos commits se revisarán y una estimación de tokens antes de confirmar
  Y solo se revisan commits de main por primer padre que aún no tienen nota

Escenario: Secretos fuera del prompt
  Dado un commit que añade .env y una clave AWS en un .rs
  Cuando se revisa
  Entonces .env no forma parte del diff enviado y la clave va redactada
```

```gherkin
Escenario: Indexar y consultar con frescura explícita
  Dado un repositorio Rust abierto con la pestaña «Memoria» activada
  Cuando termina la indexación en segundo plano
  Entonces veo la revisión indexada, el tamaño de su índice y si está desfasada
  Y una consulta de símbolos devuelve ruta, líneas, consumidores y tests
  Y si HEAD cambió, la respuesta indica stale = true sin ocultar el resultado

Escenario: get_context respeta el presupuesto y cita la evidencia
  Dado un índice completo y una tarea «añadir un método al agregado de worktrees»
  Cuando pido get_context con intent=implement y un presupuesto de 8000 bytes
  Entonces recibo un bundle único y deduplicado con citas ruta:líneas@rev
  Y usedBytes no supera budgetBytes
  Y si se corta, truncated = true y nextCursor permite continuar

Escenario: MCP aislado y revocable
  Dado Arka abierta con MCP activo en 127.0.0.1 y un cliente autorizado para el repositorio A
  Cuando el cliente consulta el repo map del repositorio A
  Entonces recibe datos de A con indexed_rev y stale
  Cuando el cliente intenta consultar el repositorio B o usa un token inválido
  Entonces la petición se rechaza
  Y al revocar el cliente, las sesiones abiertas se cierran y las consultas nuevas fallan

Escenario: Borrado completo del índice
  Dado un repositorio con índice y una consulta MCP en curso
  Cuando confirmo «Eliminar memoria» escribiendo el nombre del repositorio
  Entonces se detiene la indexación y se elimina su base y sus cachés
  Y las consultas MCP dejan de devolver datos de inmediato
  Y el código, el historial Git y el índice de otros repositorios se conservan intactos

Escenario: Sin secretos en el índice ni en el bundle
  Dado un repositorio con un archivo .env y una clave AWS en un fixture de test
  Cuando se indexa y se sirve un fragmento
  Entonces el archivo .env no se lee y la clave aparece redactada
  Y el bundle no contiene emails, IPs, tokens ni rutas absolutas de $HOME
  Y los logs no registran ni el contenido original ni el redactado

Escenario: El banco de evaluación demuestra el ahorro
  Dado el fixture versionado con 10 tareas E01–E10 y un baseline medido
  Cuando ejecuto el banco reproducible en modo seco
  Entonces obtengo resultados por caso y la mediana de tokens y tiempo
  Y la evidencia esperada se conserva en todas las tareas
  Y si el ahorro de mediana es menor que el 30 %, el job falla
```

### F-21.34 Publicar las notas de commits en Engram (opcional)

Las notas de F-21.33 se pueden publicar también en [Engram](https://github.com/Gentleman-Programming/engram), para
que las vean los agentes que lo usan fuera de Arka. Es opcional: **sin Engram, Arka se comporta exactamente igual que
sin esta función**. Decisión técnica en [ADR-0015](../adr/0015-publicar-notas-de-commits-en-engram.md).

- **Detección**:
  - Endpoint, por este orden: `ENGRAM_HTTP_URL`, luego `ENGRAM_PORT` en `127.0.0.1` y, por último, el puerto por
    defecto de Engram (`127.0.0.1:7437`).
  - Se comprueba con `GET /health` del cliente de F-44, solo al abrir la pestaña «Commits» o si la publicación está
    activa.
  - Hay tres estados: **No detectado**, **No disponible** (configurado pero no responde) y **Conectado**.
  - Esta función nunca instala ni arranca Engram: eso es Herramientas → Engram (F-44.1).
- **Engram no instalado o parado**:
  - No hay error, aviso bloqueante, notificación ni configuración obligatoria.
  - La revisión de commits, la cuota y las notas locales no cambian.
  - En «Commits» se ve una línea con el estado que remite a Herramientas → Engram. El interruptor no aparece.
- **Opt-in por repositorio**, desactivado por defecto. El interruptor «Publicar notas en Engram» solo se activa si el
  estado es **Conectado**. Si Engram deja de responder con la publicación activa, la opción sigue guardada y las notas
  esperan en la bandeja.
- **Qué se publica**:
  - Una observación por commit con:
    - el título `<sha corto> <asunto>`;
    - el resumen, la intención, las decisiones, los riesgos y las rutas (como mucho 20);
    - el modelo, la marca `INFERRED` y la cita `commit:<sha>`.
  - `topic_key` `arka/commit/<sha>`: al volver a revisar un commit, Engram actualiza la observación en lugar de
    duplicarla.
  - El proyecto es el mismo que usan los agentes de Engram en ese repositorio: Arka se lo pide a Engram
    (`/project/current`). Si no responde, o si Engram es remoto, se usa el nombre de la carpeta.
  - **Nunca se envían el diff, la respuesta en bruto de la IA ni la ruta absoluta del repositorio.** El texto se
    vuelve a redactar con la política de F-21.30.
  - Las notas vacías (commits sin cambios) no se publican.
- **Bandeja de salida**:
  - Guardar la nota en local nunca depende de Engram. La publicación entra en una bandeja del índice del repositorio
    y se envía en segundo plano.
  - Si falla, se reintenta con espera creciente, como mucho 5 veces. Después queda como fallida con el motivo y se
    puede reintentar.
  - Un fallo de Engram no marca el commit como fallido ni consume la cuota diaria.
- **Notas que ya existen**: la acción «Publicar notas existentes» muestra cuántas hay y pide confirmación antes de
  enviarlas.
- **Borrar la memoria** (F-21.16) vacía la bandeja, pero **no borra lo publicado en Engram**. El diálogo de borrado lo
  dice.
- **Seguridad**:
  - El token (`ENGRAM_HTTP_TOKEN`) solo se lee del entorno y nunca aparece en logs, en la UI ni en los DTOs.
  - El estado solo muestra el host del endpoint.
- **Contrato**: `memory.engramPublishStatus` (Query), `memory.setEngramPublish` y `memory.publishCommitNotes`
  (Commands, devuelven `()`). Un handler por mensaje.
- **Arquitectura**:
  - Puerto `KnowledgeSink` con `NullSink` por defecto, separado del `ContextEnricher` de F-21.25 y del
    `EngramGateway` de F-44 (que es de solo lectura).
  - La traducción de nota a observación es dominio puro.
  - El adaptador `EngramSink` vive en `arka-infra` y reutiliza `EngramHttp` (F-44).
- **Mensaje de commit sugerido por la IA**: no se publica, porque es un borrador anterior al commit. Cuando el commit
  existe, la revisión de F-21.33 genera la nota y esa es la que se publica.

```gherkin
Escenario: Sin Engram instalado todo sigue igual
  Dado un repositorio con la revisión automática activada y sin Engram en la máquina
  Cuando hago un commit
  Entonces se guarda la nota local como siempre
  Y no aparece ningún error ni aviso
  Y en «Memoria → Commits» Engram figura como «No detectado» con el interruptor desactivado

Escenario: Publicar una nota en Engram
  Dado Engram en marcha en 127.0.0.1:7437 y la publicación activada en el repositorio
  Cuando la revisión automática crea la nota de un commit
  Entonces Engram recibe una observación con topic_key arka/commit/<sha>, la cita commit:<sha> y la marca INFERRED
  Y la observación no contiene el diff ni la ruta absoluta del repositorio

Escenario: Engram se cae mientras está activo
  Dado la publicación activada y Engram parado
  Cuando se revisan 3 commits
  Entonces las 3 notas se guardan en local y quedan 3 pendientes en la bandeja
  Y la revisión no falla ni consume cuota por culpa de Engram
  Cuando Engram vuelve a responder
  Entonces las 3 notas se publican sin duplicados

Escenario: Revisar otra vez no duplica
  Dado un commit ya publicado en Engram
  Cuando se vuelve a revisar
  Entonces Engram actualiza la misma observación (mismo topic_key) en lugar de crear otra
```

## F-22 · Agente interno de solo lectura y modo Plan — P1

**Historia**: Como usuario quiero que el asistente investigue el repositorio en varios pasos antes de responder y que pueda convertir esa revisión en un plan descargable, sin ejecutar nada ni pasar por MCP.

### F-22.1 Agente interno de solo lectura — #171
- Bucle acotado de herramientas: `repo_map`, `search`, `context`, `read_file`, `git` y `history`.
- Solo lectura: sin escritura, shell, commits, ramas ni acciones destructivas.
- Cada paso conserva citas, confianza, hechos negativos, presupuesto y cancelación.
- UI: traza de pasos, evidencia y estado de investigación.

### F-22.2 Modo Plan y exportación Markdown — #172
- El plan se construye desde la revisión real de #171; sin evidencia suficiente se devuelve un error explícito.
- Estructura: evidencia, archivos/símbolos, pasos, tests, riesgos, criterios y frescura.
- Descarga `.md` con diálogo nativo, cabecera de repositorio/revisión/modelo y aviso de contenido no confiable.
- No aplica cambios ni ejecuta comandos.

```gherkin
Escenario: Investigar antes de responder
  Dado un repositorio indexado
  Cuando pido localizar un símbolo y sus tests
  Entonces el agente usa varias herramientas
  Y responde con rutas, líneas y revisión indexada

Escenario: Plan con evidencia
  Cuando genero un plan para una tarea
  Entonces el plan incluye evidencia citada, pasos, tests y riesgos
  Y puedo descargarlo en Markdown

Escenario: Sin evidencia
  Dado que el agente no puede revisar nada
  Cuando pido un plan
  Entonces veo un error explícito
  Y no se genera un plan inventado

Escenario: Solo lectura
  Dado el agente en ejecución
  Entonces no puede escribir archivos, cambiar ramas, hacer commit/push ni ejecutar shell
```

## F-23 · Integraciones con forjas (GitHub, GitLab, Bitbucket) — P1

**Historia**: Como usuario quiero conectar mis cuentas de GitHub, GitLab y Bitbucket desde Ajustes para buscar mis
repositorios, clonarlos y hacer fetch/pull/push sin configurar credenciales a mano.

### F-23.1 Cuentas conectadas en Ajustes → Integraciones
- Conectar con token personal (GitHub PAT, GitLab PAT con host propio opcional, Bitbucket usuario + app password/API token).
- Al conectar se verifica el token contra la API de la forja y se muestra usuario, avatar y host.
- El token se guarda **solo en el llavero del sistema**; el JSON de cuentas no contiene secretos. Desconectar borra ambos.
- GitHub CLI (`gh`) aparece como integración si está autenticado.

### F-23.2 Credenciales para git sobre HTTPS
- En clone/fetch/pull/push, si hay una cuenta conectada para el host del remoto, git recibe las credenciales por
  variables de entorno del proceso (`credential.<host>.helper`), nunca en la URL, los argumentos ni la auditoría.

### F-23.3 Wizard de clonado por pasos
- Pasos: cuenta (`gh`, cuentas conectadas o URL manual) → buscar repositorio (propios y, con ≥ 3 caracteres, públicos)
  → destino (carpeta, nombre, rama y clon superficial) → clonado con barra de progreso por fases y cancelación.

```gherkin
Escenario: Conectar GitLab con host propio
  Dado un token válido de https://git.empresa.com
  Cuando lo conecto en Integraciones
  Entonces veo la cuenta con su usuario y el token queda en el llavero

Escenario: Clonar desde una cuenta conectada
  Dado una cuenta de Bitbucket conectada
  Cuando busco "api" en el wizard de clonado, elijo un destino y clono
  Entonces veo el progreso por fases y el repositorio se abre al terminar
```


## F-24 · Repositorios en máquinas remotas por SSH — P1

**Historia**: Como usuario que trabaja en servidores y máquinas de desarrollo remotas quiero dar de alta conexiones
SSH, explorar sus carpetas, encontrar y clonar repositorios allí y abrir una terminal remota en cada uno, sin salir de
Arka. Decisión técnica en [ADR-0010](../adr/0010-repositorios-remotos-por-ssh.md).

### F-24.1 Conexiones SSH (wizard por pasos)
- Pantalla **Inicio → Remotos SSH** con la lista de conexiones y un botón «Nueva conexión». También se llega desde el
  modal «Añadir repositorio» (opción «Repositorio remoto (SSH)»).
- Wizard: **Servidor** (nombre visible, host, puerto opcional, usuario opcional) → **Autenticación** (ssh-agent,
  clave privada por ruta o alias de `~/.ssh/config`) → **Probar** (se ejecuta `ssh` en modo `BatchMode` y se muestra
  sistema, versión de git y `$HOME` remoto, o el error clasificado: autenticación, host desconocido, clave de host
  cambiada, inalcanzable) → **Resumen** y «Guardar». Editar reutiliza el mismo wizard.
- Validación en dominio: host y usuario sin espacios ni `-` inicial (evita inyectar opciones de `ssh`), puerto
  1–65535, ruta de clave no vacía. Se guarda en `ssh-connections.json` **sin secretos**: Arka no pide ni guarda
  contraseñas ni passphrases (se usan ssh-agent y claves); la terminal remota es interactiva y es ahí donde `ssh`
  pide lo que necesite.
- Borrar una conexión es destructivo: diálogo con resumen (conexión y nº de repositorios remotos que se olvidarán)
  y confirmación. No toca nada en el servidor.

### F-24.2 Explorador de carpetas remoto
- Navega directorios del host (empieza en `~`), con «subir», ruta editable, migas, carpetas ocultas opcionales y
  marca de las carpetas que son repositorios git. Se usa para elegir la ruta de búsqueda y el destino del clonado.
- El listado se obtiene con un único `ssh … <comando remoto>` cuyos argumentos variables van **entrecomillados para
  POSIX sh** (comilla simple, `'\''`); `~` se traduce a `"$HOME"`. Las rutas deben ser absolutas (`/…`) o empezar
  por `~` y no pueden contener saltos de línea ni NUL.

### F-24.3 Buscar repositorios remotos
- Busca carpetas con `.git` bajo una ruta remota con profundidad 1–6 (por defecto 3), sin entrar en carpetas ocultas
  ni `node_modules`, con límite de seguridad de 500 resultados (avisa si se trunca).
- Los seleccionados se **añaden a Repositorios** como repositorios remotos (`ssh-repositories.json`): aparecen en
  Inicio → Repositorios y en Remotos SSH con la insignia de su conexión (`usuario@host`). Quitar uno solo lo olvida.

### F-24.4 Clonar en remoto (por pasos)
- Pasos: **Origen** (URL validada como en F-01.4) → **Destino** (conexión, carpeta remota con el explorador, nombre,
  rama y clon superficial opcionales, vista previa del comando) → **Progreso** (fases de `git clone --progress`
  reenviadas desde el remoto, cancelable). Al terminar, el repositorio se añade a los repositorios remotos.

### F-24.5 Terminal remota
- Cada repositorio remoto tiene «Abrir terminal»: abre una pestaña del panel de Terminal (F-18) con
  `ssh -t <conexión> 'cd <ruta> && exec "$SHELL" -l'` sobre el PTY existente. Varias pestañas por repositorio,
  cerrar/terminar como en F-18.
- Cada repositorio remoto muestra rama actual y nº de cambios (`git -C <ruta> status --porcelain -b` por SSH).

### Fuera de alcance (F-24, primera entrega)
- Historial, commits, ramas, diff, worktrees, IA, memoria y GitHub sobre repositorios remotos (las pantallas de
  repositorio siguen siendo locales). Contraseñas/passphrases gestionadas por Arka y reenvío de agente.
- Gestionar `known_hosts`: la primera conexión acepta la clave del host (`StrictHostKeyChecking=accept-new`, TOFU);
  una clave **cambiada** siempre se rechaza y se informa.
- Windows: requiere el cliente OpenSSH en el `PATH`; shells remotos no POSIX (p. ej. `cmd.exe`) no son compatibles.

```gherkin
Escenario: Dar de alta una conexión con ssh-agent
  Dado que relleno host "dev.example.com", usuario "ana" y autenticación "ssh-agent"
  Cuando pulso "Probar conexión" y el servidor responde
  Entonces veo el sistema remoto, la versión de git y el $HOME
  Y al guardar la conexión aparece en la lista sin ningún secreto en disco

Escenario: Host no válido
  Dado que escribo "-oProxyCommand=evil" como host
  Entonces el wizard muestra "Host no válido" y no ejecuta ssh

Escenario: Buscar y añadir repositorios remotos
  Dado una conexión y la carpeta remota "~/src" con 2 repositorios
  Cuando busco repositorios con profundidad 3 y añado ambos
  Entonces aparecen en Repositorios marcados con "ana@dev.example.com"

Escenario: Abrir una terminal remota
  Dado un repositorio remoto "~/src/api" en la conexión "dev"
  Cuando pulso "Abrir terminal"
  Entonces se abre una pestaña de terminal que ejecuta ssh -t y entra en "~/src/api"
```

## F-25 · Reflog y «Deshacer la última acción» — P1

**Historia**: Como usuario quiero recuperar el estado anterior a un reset, rebase, merge, commit, checkout o borrado
de rama sin conocer el reflog de memoria, y quiero que Arka me diga exactamente qué va a hacer antes de hacerlo.

### F-25.1 Vista Reflog
- Pestaña **Reflog** del repositorio: entradas de `git reflog` de HEAD (más reciente primero, 200 como máximo) con
  selector `HEAD@{n}`, hash corto, acción (commit, amend, checkout, reset, rebase, merge, pull, cherry-pick, revert,
  rama, clone u otro), mensaje y fecha relativa. El parser vive en `arka-infra` (`git/refs.rs`).
- Por entrada: **Restaurar** (wizard de 2 pasos) y **Crear una rama aquí** (diálogo de nueva rama).
- Restaurar HEAD usa `git reset --keep <hash>` (nunca `--hard`); restaurar otra rama local que no es la actual usa
  `git branch -f <rama> <hash>`, sin tocar HEAD ni el árbol de trabajo. Con una operación en curso se rechaza.

### F-25.2 Diario de operaciones y «Deshacer»
- Las operaciones de historia lanzadas desde Arka (commit, amend, reset, rebase, merge, checkout, borrado de rama y
  restauración F-25.1) se registran en un **diario** (`operation-journal.json`, `DocumentStore`) con la foto de las
  referencias **antes y después**: rama actual, HEAD y, si aplica, la rama afectada (destino del merge, rama borrada,
  rama restaurada). Solo se registra si la operación terminó y cambió alguna referencia. Máximo 200 entradas.
- **Deshacer** (botón de la barra del repositorio, botón de la vista Reflog y comando de la paleta F-53 «Deshacer la
  última acción») abre un wizard con la operación, el antes → después, el comando equivalente y los avisos.
- La decisión es pura (`arka-core`, `plan_undo`):
  - commit / amend → `git reset --soft <antes>` (los cambios vuelven al índice; nada se pierde);
  - reset soft o mixed → `git reset --soft|--mixed <antes>` (no tocan el árbol de trabajo);
  - reset hard / rebase / merge / restaurar HEAD → `git reset --keep <antes>`;
  - merge o restauración sobre una rama que no es la actual → `git branch -f <rama> <antes>`;
  - checkout → `git checkout <rama o hash anterior>`;
  - borrado de rama → `git branch <rama> <último hash>`.
- **Bloqueos**: nada que deshacer, operación en curso, conflictos, HEAD/rama movidos después de la operación (se
  sugiere el Reflog), la rama a recrear ya existe, o el primer commit del repositorio.
- **Avisos**: cambios sin commit (se usa `--keep`: git cancela si chocarían) y merge que cambió de rama antes de
  integrar (se deshace la rama destino, no el cambio de rama).
- El comando recibe el `entryId` confirmado y falla con `undo.stale` si ya no es la última entrada. Una vez deshecha,
  la entrada se marca y «Deshacer» pasa a la anterior.
- **Fuera de alcance**: operaciones hechas fuera de Arka (terminal, otros clientes) y rebase/merge que terminan tras
  resolver conflictos con «Continuar» no entran en el diario; para ellas está el Reflog. «Rehacer» no existe.

### F-25.3 Diff de una entrada y copiar el hash (#199)
- Cada entrada del Reflog tiene **Ver cambios respecto a HEAD** (`vc.refDiff`, `git diff HEAD <entrada>`: lo que
  cambiaría al restaurar) y **Copiar hash** (portapapeles, con aviso). El diff se muestra en el visor de diffs, en
  solo lectura; si supera 400 KB se recorta por línea y se avisa (`truncate_patch`, puro en `arka-core`).
- El destino se valida (`reflog.invalid-target`: vacío, con espacios, `..` o con aspecto de opción).

### F-25.4 Commits perdidos (#199)
- Sección **Commits perdidos** en la vista Reflog con el botón «Buscar commits perdidos» (no se lanza sola: `fsck`
  puede tardar). Usa `git fsck --no-reflogs --no-progress` y lista los `dangling commit` con `git show -s`: un commit
  que solo sostiene el reflog (p. ej. tras un `reset --hard`) cuenta como perdido. Más recientes primero, sin
  duplicados y 100 como máximo (`lost_commits`, puro).
- Por commit: **Inspeccionar** (`git show`, sus propios cambios), **Copiar hash** y **Recuperar creando una rama**
  (diálogo de nueva rama con «Cambiar a la rama» desactivado: no mueve HEAD).
- No se usa `git fsck --lost-found`: escribe en `.git/lost-found` y la consulta no debe mutar nada.

### F-25.5 Limpiar el reflog (#199)
- Solo desde **Ajustes → Avanzado** («Limpiar el reflog…»): repositorio abierto y antigüedad (todas, 30, 90 o 180
  días). Wizard de 2 pasos: resumen con el comando (`git reflog expire --expire=<e> --expire-unreachable=<e> --all`)
  y aviso de que no se puede deshacer; después, **confirmación escrita** con el nombre de la carpeta del repositorio.
- El handler vuelve a comprobar la confirmación (`reflog.confirm-mismatch`) y la antigüedad (0–3650,
  `reflog.invalid-days`) antes de ejecutar nada.

### F-25.6 Aviso tras operaciones que reescriben historia (#199)
- Tras un `reset --hard`, un rebase terminado (sin conflictos pendientes) o un force push, aparece un aviso no
  bloqueante «Puedes deshacerlo desde Reflog» con el botón **Abrir Reflog** (`format::offers_reflog_hint`).
- **Auditoría (F-15)**: todos los comandos de F-25 pasan por `GitRunner`, que registra cada invocación en la
  auditoría de comandos; no hay un registro aparte.
- **Fuera de alcance (#199)**: abrir el Reflog desde la paleta F-53 (sí está «Deshacer») y el reflog de otras
  referencias que no sean HEAD en la UI (el mensaje `vc.reflog` ya admite `ref`).

### F-25.7 Línea de tiempo, filtros, detalle y caducidad (#228)
- Cabecera con tres métricas: **Movimientos** (entradas), **Estado actual** (hash corto de HEAD, en verde) y **Puntos
  anteriores** (commits distintos de HEAD a los que se puede volver). Cálculo puro en `arka-ui` (`reflog_view`).
- **Filtros** en píldoras con contador: Todos, Commits (commit, amend, cherry-pick, revert), Merge / Pull, Reset,
  Rebase y Checkout. **Búsqueda** por prefijo de hash, mensaje o referencia (`HEAD@{n}`).
- **Línea de tiempo vertical**: un punto de color por tipo de operación (verde commit, ámbar merge/pull, rojo reset,
  violeta rebase, azul checkout), hash, operación, mensaje, fecha relativa e insignia «HEAD actual». Cada entrada es
  un botón (`aria-pressed`) y se recorre con ↑/↓.
- **Panel de detalle** de la entrada elegida (por defecto `HEAD@{1}`): referencia, commit (con «Copiar hash»),
  operación, fecha (relativa y absoluta) y caducidad estimada. Acciones: **Comparar con HEAD** (abre Comparar F-30
  con la entrada como base y `HEAD` como comparada), **Crear rama aquí**, **Recuperar este estado** (F-25.8), «Ver
  cambios respecto a HEAD» (F-25.3) y «Restaurar a esta entrada» (F-25.1, `reset --keep`).
- **IA**: «¿Por qué se hizo este cambio?» adjunta el commit al asistente (F-12) para preguntar con contexto.
- **Caducidad** (`vc.reflog.expiry`): lee `gc.reflogExpire` y `gc.reflogExpireUnreachable` (`git config --get`);
  sin valor se usan los de git (90 y 30 días). Entiende `N.days.ago`, `N days`, `N.weeks`, `never`/`false`
  (`parse_expiry_days`, puro). La sección enlaza a «Limpiar el reflog» (F-25.5).

### F-25.8 «Recuperar estado» (#228)
- Sustituye al «Deshacer» genérico de la vista Reflog (el «Deshacer» de la barra y la paleta siguen, F-25.2). Wizard
  de 3 pasos:
  1. **Qué cambia** (`vc.recoverPreview`): archivos que cambiarían respecto a HEAD (+/−, 200 como máximo), commits que
     **dejarían de estar en la rama** y los que **vuelven** (50 como máximo cada lista, `git log`), y los **cambios
     sin commit** (sin contar archivos sin seguimiento ni ignorados). Si la entrada ya es HEAD o hay una operación en
     curso no se puede seguir.
  2. **Tipo de reset**: soft, mixed (recomendado) o hard, con su explicación y diagrama, y **rama de seguridad**
     activada por defecto con nombre `backup/<rama>-<AAAAMMDD-HHMM>` libre (sufijo `-N` si existe; validado con
     `vc.validateBranchName`). Sin rama de seguridad y con commits que salen se avisa.
  3. **Resumen** con los comandos (`git branch <copia> HEAD` y `git reset --<tipo> <hash>`). Con hard y cambios sin
     commit hay que marcar «Entiendo que se descartarán…».
- `vc.recoverState` valida el destino (`recover.invalid-target`), el nombre (`branch.*`) y que la rama no exista
  (`recover.backup-exists`) y rechaza con operación en curso (`integration.busy`); crea la rama **antes** del reset.
  Pasa por el diario (F-25.2), así que se puede deshacer; tras hard aparece el aviso de F-25.6.

```gherkin
Escenario: Recuperar un estado anterior con rama de seguridad
  Dado que HEAD@{1} es el commit anterior a un commit que no quería
  Cuando elijo HEAD@{1} y pulso «Recuperar este estado»
  Entonces veo que 1 commit dejaría de estar en la rama y qué archivos cambian
  Y con mixed y la rama de seguridad marcada se ejecutan git branch backup/<rama>-<fecha> HEAD y git reset --mixed
```

```gherkin
Escenario: Deshacer un commit
  Dado que hice un commit desde Arka
  Cuando pulso «Deshacer»
  Entonces el wizard muestra "git reset --soft <hash anterior>"
  Y al confirmar HEAD vuelve atrás con los cambios preparados

Escenario: Deshacer con cambios sin commit
  Dado un reset hecho desde Arka y cambios locales sin commit
  Cuando abro «Deshacer»
  Entonces veo el aviso de que se usará --keep y git cancelará si chocan

Escenario: El repositorio cambió después
  Dado un reset hecho desde Arka y un commit posterior hecho en la terminal
  Cuando abro «Deshacer»
  Entonces el wizard lo bloquea y sugiere usar el Reflog

Escenario: Recuperar una rama borrada
  Dado que borré la rama feature/x desde Arka
  Cuando confirmo «Deshacer»
  Entonces feature/x vuelve a existir en su último commit
```

## F-26 · Dependencias: submódulos y Git LFS — P2

**Objetivo**: que los repositorios con submódulos o con archivos en Git LFS se entiendan y se pongan al día sin ir a
la terminal. Arka no reimplementa LFS: solo detecta, informa y llama a `git lfs`.

### F-26.1 Submódulos
- Nueva pestaña **Dependencias** (antes «Submódulos», #229) del repositorio con cada submódulo: ruta, URL (de `.gitmodules`), commit esperado por
  el repositorio, commit actual y estado: *sin inicializar*, *al día*, *con cambios*, *otro commit* o *en conflicto*.
  Se calcula en `arka-core` (`build_submodules`) a partir de `git submodule status [--cached] --recursive`,
  `git config -f .gitmodules` y `git status --porcelain=v2`.
- Acciones por submódulo y para todos: **Actualizar** (`git submodule update --init --recursive [-- <ruta>]`, con
  progreso), **Sincronizar URL** (`git submodule sync --recursive [-- <ruta>]`) y **Abrir** el submódulo como
  repositorio en Arka (deshabilitado si no está inicializado). Las rutas se validan (`submodule.invalid-path`).
- En **Cambios**, una entrada que es un submódulo (`S...` en porcelain v2, `StatusDto.submodules`) se marca con la
  insignia «submódulo» y un texto que dice si apunta a otro commit, tiene cambios o archivos sin seguimiento.

### F-26.2 Git LFS
- Detecta `filter=lfs` en el `.gitattributes` raíz (patrones listados) y si `git-lfs` está instalado
  (`git lfs version`). Si el repositorio usa LFS y falta la herramienta, la pestaña muestra un aviso.
- Lista `git lfs ls-files` marcando los archivos que son **solo puntero** y cuántos faltan por descargar.
- **Descargar archivos** ejecuta `git lfs pull` con progreso; sin `git-lfs` falla con `lfs.not-installed` y el botón
  aparece deshabilitado.
- **Fuera de alcance**: `.gitattributes` de subcarpetas, `git lfs migrate`, bloqueos LFS y la instalación de
  `git-lfs`. `git lfs track`/`untrack` llegan con F-26.11.

### F-26.3 Rama configurada, ahead/behind y estado recursivo
- Cada submódulo muestra la **rama** de `.gitmodules` (`submodule.<n>.branch`) y, si está inicializado, cuántos
  commits va **por delante / por detrás** de su rama remota (`git rev-list --left-right --count HEAD...<upstream>`
  dentro del submódulo; `<upstream>` es `origin/<rama>` u `origin/HEAD` si no hay rama o es `.`). Se calcula con las
  referencias del último fetch del submódulo; si no hay upstream no se muestra.
- (#278) Cada fila tiene **un único chip de estado**: «En conflicto», «Sin inicializar», «Cambios locales»,
  «Otro commit», «Por actualizar» (hay commits nuevos en su rama remota) o «Al día». Los contadores a cero se
  ocultan y el `↓N` no se repite si la fila ya ofrece «Ver N commits nuevos».
- La lista es **recursiva**: los submódulos anidados aparecen sangrados bajo su padre con la insignia «anidado»
  (`SubmoduleDto.depth`, profundidad según la ruta).

### F-26.4 Añadir un submódulo
- Asistente **Añadir submódulo…**: URL, ruta (propuesta a partir de la URL) y rama opcional. La vista previa
  (`vc.submodules.addPreview`) valida URL, ruta relativa sin `..` y nombre de rama (`submodule.invalid-url`,
  `submodule.invalid-path`, `submodule.invalid-branch`), muestra el comando y avisa si la ruta ya existe; en ese caso
  no se puede confirmar y el comando falla con `submodule.path-exists`.
- Ejecuta `git submodule add --progress [-b <rama>] -- <url> <ruta>` con progreso. **No hace commit**: `.gitmodules`
  y el gitlink quedan preparados en Cambios.

### F-26.5 Quitar un submódulo
- Asistente **Quitar el submódulo…** con dos opciones: conservar los archivos en disco y conservar su entrada en
  `.gitmodules`. El resumen muestra los comandos exactos (`vc.submodules.removePreview`):
  - Por defecto: `git submodule deinit -f -- <ruta>` + `git rm -f -- <ruta>` (borra carpeta y entrada).
  - Conservando `.gitmodules`: `deinit` + `git rm --cached`.
  - Conservando archivos: `git rm --cached` + `git config -f .gitmodules --remove-section submodule.<n>` y
    `git add .gitmodules`.
  - Conservando ambos: solo `git rm --cached`.
- Confirmación **escrita**: hay que teclear la ruta del submódulo (`submodule.confirm-mismatch` si no coincide).
  Nunca se borra nada sin ese paso. No hace commit.
- **Fuera de alcance**: borrar `.git/modules/<nombre>` (el clon interno se conserva para poder volver a añadirlo).

### F-26.6 Actualizar al remoto
- **Actualizar al remoto…** (por submódulo inicializado) muestra el **rango** que se incorporará: commit actual →
  HEAD de la rama remota (`<upstream>` de F-26.3), con hasta 50 commits (`git log HEAD..<upstream>`) e indicación de
  si hay más. Si no hay commits nuevos no se puede confirmar. Sin upstream falla con `submodule.no-upstream`; sin
  inicializar, con `submodule.uninitialized`.
- Al confirmar ejecuta `git submodule update --remote --progress -- <ruta>` (que vuelve a traer el remoto) y el nuevo
  puntero queda como cambio en Cambios, **sin commit**. La vista previa usa el último fetch del submódulo.

### F-26.7 Terminal y enlaces al submódulo
- **Abrir en la terminal**: abre una pestaña de la terminal integrada (F-18) en la carpeta del submódulo.
- En **Cambios**, la insignia «submódulo» es un botón que lleva a la pestaña Dependencias del repositorio.
- En el diff de un commit, un parche con `Subproject commit` muestra un aviso «Cambio de puntero de submódulo:
  <antes> → <después>» con un botón **Ver en Dependencias**.
- Todas las acciones pasan por `GitRunner` y quedan en la auditoría (F-15).

### F-26.8 Vista «Dependencias»: métricas, estructura y tabla (#229)
- Métricas: número de **submódulos** (con anidados o con cambios locales), **sincronización** «al día / total» y
  «N actualización(es) disponible(s)» (submódulos por detrás de su remoto), y **Git LFS** (tamaño total y archivos
  gestionados, o «Sin configurar»). Cálculo puro en `arka-ui` (`dependencies`).
- **Estructura del repositorio**: nodo del repositorio principal y una tarjeta por submódulo (ruta relativa al padre,
  commit fijado y punto de estado: verde al día, ámbar con cambios/otro commit/por detrás, rojo en conflicto, hueco
  sin inicializar); los anidados cuelgan de su padre.
- **Tabla** Repositorio / Commit / Estado / Acciones: **Abrir en Arka**, **Actualizar** y **Más…** (menú con
  Sincronizar URL, Actualizar al remoto, Abrir en la terminal y Quitar). Si va por detrás, el enlace «Ver N commits
  nuevos» abre la comparación de versiones de F-26.6.
- **Cambios locales dentro del submódulo**: `SubmoduleDto.dirty` (archivos modificados o sin seguimiento, de
  `git status --porcelain=v2`) se marca con la insignia «cambios locales».
- **Estado vacío** con ilustración y «Añadir submódulo», y bloque LFS con «Configurar LFS».
- **Visibilidad** (S13): la pestaña se oculta de la barra y del menú «Herramientas» si el repositorio no tiene
  submódulos ni usa Git LFS; si era la vista activa se vuelve al Historial y reaparece al cargar dependencias.

### F-26.9 Tamaños y desglose de LFS (#229)
- `git lfs ls-files -s` aporta el tamaño de cada archivo (`LfsFileDto.size`); `LfsStatusDto` incluye `totalBytes` y
  `breakdown` por tipo (imágenes, vídeo y audio, binarios, otros; `lfs_category`, puro por extensión). La vista los
  pinta como una barra segmentada con leyenda.

### F-26.10 Detector de archivos grandes (#229)
- «Buscar archivos grandes» (no se lanza solo) usa `vc.lfs.largeFiles`: archivos del commit actual
  (`git ls-tree -r -l -z HEAD`) y nuevos sin seguimiento no ignorados (`git ls-files -z --others --exclude-standard`
  + tamaño en disco) que superan 10 MB y **no** casan ningún patrón LFS (`lfs_pattern_matches`, semántica de
  `.gitattributes`). 100 como máximo, más grandes primero, con el patrón sugerido (`*.ext` o la ruta) y sugerencias
  agrupadas por patrón. Desde ahí se abre «Configurar LFS» con los patrones elegidos. Avisa de que los archivos ya
  confirmados no se migran.

### F-26.11 Configurar LFS y gestionar patrones (#229)
- Wizard **Configurar LFS**: activar Git LFS en el repositorio (`git lfs install --local`), añadir patrones (escritos,
  sugeridos por el detector o habituales) y quitar patrones existentes. La vista previa (`vc.lfs.trackPreview`) valida
  cada patrón (`lfs.invalid-pattern`: vacío, con saltos de línea, comillas o que empiece por `-`), descarta los que ya
  estaban y muestra los comandos (`git lfs track "<p>"`, `git lfs untrack "<p>"`).
- `vc.lfs.configure` falla con `lfs.nothing-to-do` si no queda nada y con `lfs.not-installed` sin `git-lfs`; ejecuta
  con `--` antes del patrón. **No hace commit** (`.gitattributes` queda en Cambios) ni migra historia.
- Quitar un patrón desde la vista abre el mismo wizard con `untrack`.
- **Fuera de alcance (#229)**: bloqueos LFS (`git lfs lock`), descargar un archivo concreto, `git lfs migrate` y
  caducidad por patrón de referencia del reflog. (Descargar un archivo concreto llega con F-26.13.)

### F-26.12 Objetos de Git LFS (#206)
- La sección Git LFS de Dependencias muestra una **tabla de objetos** (`LfsFileDto`): ruta, **OID completo** (se ve
  abreviado a 12 caracteres y entero en el `title`), tamaño y estado: **descargado** (el árbol tiene el contenido),
  **en caché** (el objeto está en `.git/lfs` tras un `fetch`, pero el árbol aún tiene el puntero) o **puntero**.
- Fuente: `git lfs ls-files --json` (git-lfs ≥ 3.3: `checkout` → descargado, `downloaded` → en caché); si la versión
  no lo admite, `git lfs ls-files --long --size` (`*` descargado, `-` puntero; sin estado «en caché»). Ambos
  parsers son puros (`parse_lfs_ls_files_json`, `parse_lfs_ls_files`) y tienen tests.
- En **Cambios**, las rutas que son objetos LFS llevan la insignia «LFS» (consulta `vc.lfs.status` al abrir la
  vista; solo archivos ya registrados por `ls-files`).
- **Diff de un puntero**: si el diff de un archivo es solo un puntero LFS (`version https://git-lfs.github.com/spec/…`,
  `oid sha256:…`, `size …`, `ext-*`), el visor muestra un bloque «Puntero de Git LFS» con OID y tamaño de antes y
  después en lugar del texto (`lfs_pointer_change`, puro en `arka-ui`). Autocontenido: no depende del visor de
  imágenes/binarios de F-37 (#211), que podrá reutilizarlo.

### F-26.13 Descargar y traer objetos (#206)
- **Descargar archivos** (`vc.lfs.pull`) y **Traer objetos** (`vc.lfs.fetch`) para todos los objetos o para **una
  ruta** desde su fila (`--include=<ruta>`), con progreso en streaming. `fetch` solo llena `.git/lfs`; `pull`
  además sustituye los punteros del árbol.
- La ruta se valida (`validate_lfs_include`, `lfs.invalid-path`): sin `-` inicial, `/` inicial, comas (separan la
  lista de `--include`), `\`, `..` ni caracteres de control. Va como un único argumento `--include=<ruta>`.

### F-26.14 Integridad y hooks (#206)
- **Comprobar integridad** (`vc.lfs.fsck`, query) ejecuta `git lfs fsck --dry-run` (no mueve objetos dañados a
  `.git/lfs/bad`) y muestra «correcto» o la lista de problemas `<objects|pointer>: <tipo>: <detalle>`
  (`corruptObject`, `openError`, `nonCanonicalPointer`, `unexpectedGitObject`…); si falla sin problemas
  reconocibles, enseña la salida.
- `LfsStatusDto.hooksInstalled`: el filtro `filter.lfs.process` apunta a git-lfs y el hook `pre-push` (de
  `git rev-parse --git-path hooks/pre-push`) llama a git-lfs. Si el repositorio usa LFS, la herramienta está y faltan,
  un aviso ofrece **Activar Git LFS**, que abre «Configurar LFS» con `git lfs install --local` (F-26.11).

### F-26.15 Clonar sin objetos LFS (#206)
- El asistente de clonar tiene en «Opciones avanzadas» la casilla **Descargar objetos LFS** (activada por defecto).
  Desactivada, `CloneRepository.skipLfs` hace que el proceso `git clone` reciba `GIT_LFS_SKIP_SMUDGE=1` en su
  entorno (nunca a través de una shell) y solo se clonan los punteros; la vista previa del comando lo refleja. Los
  objetos se descargan después desde Dependencias.

### F-26.16 Sin `git lfs` (#206)
- Se mantiene el aviso «Falta git-lfs» y ahora incluye **Instalar git-lfs** (abre git-lfs.com en el navegador).
  Descargar, Traer, Comprobar integridad y las acciones por fila quedan **deshabilitadas** y el núcleo las rechaza con
  `lfs.not-installed` (también `fetch` y `fsck`); la insignia y el bloque de puntero siguen funcionando.
- **Fuera de alcance (#206)**: bloqueos (`git lfs lock`), `git lfs migrate`, `git lfs prune`, progreso con porcentaje
  propio de LFS, la insignia «LFS» en archivos nuevos que casan un patrón y la previsualización del contenido real de
  un objeto (F-37).

```gherkin
Escenario: Submódulo sin inicializar
  Dado un repositorio con un submódulo que nunca se inicializó
  Cuando abro la pestaña Dependencias
  Entonces lo veo como «Sin inicializar» y no puedo abrirlo
  Y al pulsar «Actualizar» se ejecuta git submodule update --init --recursive

Escenario: Submódulo modificado en Cambios
  Dado que edité un archivo dentro de un submódulo
  Cuando abro Cambios
  Entonces su ruta aparece con la insignia «submódulo» y no como un archivo normal

Escenario: Quitar un submódulo conservando los archivos
  Dado el submódulo vendor/lib
  Cuando elijo «Quitar el submódulo…», marco «Conservar los archivos en disco» y escribo «vendor/lib»
  Entonces se ejecuta git rm --cached y se elimina su sección de .gitmodules
  Y la carpeta vendor/lib sigue en disco y no se hace commit

Escenario: Actualizar al remoto con vista previa
  Dado que origin/main del submódulo tiene 2 commits nuevos
  Cuando abro «Actualizar al remoto…»
  Entonces veo el rango y los 2 commits antes de confirmar

Escenario: Falta git-lfs
  Dado un repositorio con filter=lfs en .gitattributes y sin git-lfs instalado
  Cuando abro la pestaña Dependencias
  Entonces veo el aviso «Falta git-lfs» y «Descargar archivos» está deshabilitado

Escenario: Llevar archivos grandes a LFS
  Dado un archivo dist/app.zip de 25 MB sin seguimiento y sin patrón LFS
  Cuando pulso «Buscar archivos grandes» y «Llevar todos a LFS…»
  Entonces el wizard muestra git lfs track "*.zip"
  Y al aplicar .gitattributes queda modificado en Cambios sin commit

Escenario: Clonar solo con punteros y descargar un archivo
  Dado un remoto con assets/logo.psd en Git LFS
  Cuando clono con «Descargar objetos LFS» desactivado
  Entonces assets/logo.psd aparece en Dependencias como «puntero» con su OID y tamaño
  Y al pulsar «Descargar» en su fila se ejecuta git lfs pull --include=assets/logo.psd

Escenario: Comprobar la integridad de LFS
  Dado un repositorio con objetos LFS
  Cuando pulso «Comprobar integridad»
  Entonces se ejecuta git lfs fsck --dry-run y veo «Objetos y punteros LFS correctos» o la lista de problemas

Escenario: Diff de un puntero LFS
  Dado que cambié el contenido de assets/logo.psd (en LFS)
  Cuando abro su diff
  Entonces veo el bloque «Puntero de Git LFS» con el OID y el tamaño de antes y después
```

## F-27 · Ignorar desde Cambios — P2

**Objetivo**: dejar de ver en Cambios archivos que no deben versionarse sin editar `.gitignore` a mano.

- Cada fila de «Sin preparar» en Cambios tiene un menú **Ignorar…** (clic derecho o botón de la fila) con:
  - **Ignorar este archivo** → `/ruta/al/archivo` en `.gitignore` (anclado a la raíz);
  - **Ignorar todos los \*.ext** → `*.ext` en `.gitignore` (solo si el archivo tiene extensión; `.env` no cuenta);
  - **Ignorar la carpeta** → `/carpeta/` en `.gitignore` (solo si el archivo está dentro de una carpeta);
  - **Excluir solo en local** → `/ruta/al/archivo` en `.git/info/exclude` (la ruta la da
    `git rev-parse --git-path info/exclude`, válido en worktrees); no se comparte con el equipo.
- Un wizard muestra el **archivo destino** y la **línea** que se añadirá antes de confirmar.
- La generación de la regla es pura (`arka-core`, `ignore_pattern`): escapa `*`, `?`, `[`, `]`, `\`, un `#` o `!`
  inicial y los espacios finales; ancla con `/` las reglas de archivo y carpeta; rechaza rutas absolutas, con `..` o
  que empiezan por `-` (`ignore.invalid-path`). Si la regla ya está en el archivo no se duplica y el wizard no deja
  confirmar.
- La escritura del archivo es E/S y va por `arka-infra` (`GitIgnoreFiles`): añade al final con salto de línea y crea
  la carpeta si falta.
- Si la ruta **ya tiene seguimiento** (`git ls-files`), el wizard avisa de que la regla no bastará y ofrece
  «Dejar de seguirla» (`git rm --cached -r -- <ruta>`), con el comando a la vista y botón de peligro. Los archivos
  siguen en disco.
- **Fuera de alcance**: el menú en la lista de preparados o en el panel WIP del Historial, y generar reglas de
  negación (`!`) desde el menú (sí se pueden escribir en el editor de F-27.3).

### F-27.2 Raíz o carpeta y «ya ignorado»
- Con una ruta dentro de una carpeta, el wizard deja elegir **Raíz del repositorio** (`.gitignore`) o **Carpeta del
  archivo** (`IgnoreTargetDto::FolderGitignore`): la regla va al `.gitignore` de la carpeta que contiene lo que se
  ignora y se escribe relativa a ella (`/archivo`, `*.ext` o `/subcarpeta/`; `folder_rule` en `arka-core`). Si ese
  `.gitignore` no existe, se crea. En la raíz no se ofrece la opción (es el mismo archivo).
- La vista previa ejecuta `git check-ignore -v -z --no-index -- <ruta>` y, si una regla ya la ignora, avisa con la
  regla, su archivo y su línea («Ya está ignorado por «\*.log» (logs/.gitignore, línea 2)»). Una regla de negación
  (`!patrón`) no cuenta como ignorada.

### F-27.3 Editor de `.gitignore` / `.gitattributes`
- Botón **Reglas de ignorado…** en Cambios y comando «Reglas de ignorado…» en la paleta (#375, también con el
  repositorio limpio, cuando la pestaña Cambios está oculta): abre un editor del `.gitignore` raíz con accesos a `.gitattributes` y
  a cualquier otro `.gitignore`/`.gitattributes` del repositorio por ruta relativa (`ignore.invalid-rules-file` para
  otras rutas, `..`, absolutas o dentro de `.git`).
- **Guarda exactamente lo escrito** (`vc.rules.save`): comentarios, líneas en blanco y espacios incluidos. Si el
  archivo no existe, lo avisa y lo **crea** al guardar (con su carpeta).
- **Resaltado simple** por línea: comentario, patrón, negación (`!`), atributos y macros `[attr]` de
  `.gitattributes`, con número de línea.
- **Ver coincidencias** (`vc.rules.preview`, sobre el texto sin guardar) lista para cada patrón los archivos, con y
  sin seguimiento, que casan: `git ls-files -z -c -o -i --exclude=<patrón> -- <carpeta>`. Los patrones con `/` se
  anclan a la carpeta del archivo (`scoped_exclude`). Como mucho 200 patrones y 20 archivos por patrón (con «más»).
  En `.gitattributes` el patrón es la primera palabra de la línea.

### F-27.4 Archivos con seguimiento que ya se ignoran
- El editor lista los archivos con seguimiento que las reglas actuales ignoran (`git ls-files -z -c -i
  --exclude-standard`, hasta 500) y se recalcula al guardar. Se eligen con casillas y **Dejar de seguir…** abre un
  wizard con la lista, el comando (`git rm --cached -r -- <rutas>`) y confirmación de peligro
  (`vc.ignore.untrack`). Los archivos siguen en disco y no se hace commit.

### F-27.5 Documentación de patrones
- El wizard de ignorar y el editor enlazan a la documentación oficial («Formato de los patrones»:
  `https://git-scm.com/docs/gitignore#_pattern_format`, o `gitattributes` en el editor de atributos), que se abre en
  el navegador del sistema (`shell.openExternal`).
- Todas las operaciones git de F-27 pasan por `GitRunner` y quedan en la auditoría (F-15).
- **Fuera de alcance**: editar el `excludesFile` global, la vista previa de patrones de `.git/info/exclude` en el
  editor (se sigue usando desde el menú) y el rendimiento con millones de archivos sin seguimiento bajo una carpeta
  ignorada (la lista se recorta, pero git la recorre entera).

```gherkin
Escenario: Ignorar por extensión
  Dado un archivo sin seguimiento logs/app.log
  Cuando elijo «Ignorar todos los *.log» y confirmo
  Entonces .gitignore termina con "*.log" y el archivo desaparece de Cambios

Escenario: Excluir solo en local
  Dado un archivo sin seguimiento tmp/cache.bin
  Cuando elijo «Excluir solo en local»
  Entonces el wizard muestra ".git/info/exclude" y la línea "/tmp/cache.bin"

Escenario: Archivo con seguimiento
  Dado config/local.toml ya versionado
  Cuando elijo «Ignorar este archivo»
  Entonces el wizard avisa y ofrece "git rm --cached -r -- config/local.toml" con confirmación

Escenario: Ignorar en el .gitignore de la carpeta
  Dado un archivo sin seguimiento web/debug.log
  Cuando elijo «Ignorar todos los *.log» y «Carpeta del archivo»
  Entonces web/.gitignore termina con "*.log" y el .gitignore raíz no cambia

Escenario: Editor que conserva el formato
  Dado un .gitignore con comentarios y líneas en blanco
  Cuando lo edito y guardo
  Entonces el archivo contiene exactamente el texto escrito

Escenario: Archivos con seguimiento ignorados
  Dado config/local.toml versionado y la regla "/config/"
  Cuando abro el editor de reglas
  Entonces aparece en «Archivos con seguimiento que ya se ignoran» y puedo dejar de seguirlo tras confirmar
```

## F-28 · Notificaciones del sistema — P2

**Objetivo**: enterarse de que algo terminó o falló sin tener Arka delante.

- Notificación nativa del sistema (`tauri-plugin-notification`) **solo si la ventana no tiene el foco**
  (`document.hasFocus()`) y el ajuste está activo. Con la ventana delante basta el toast de siempre.
- Eventos: clonado terminado o fallido, fetch / pull / push / publicar fallidos (barra del repositorio), merge y
  rebase con conflictos o terminados (wizards), y fin de una indexación de la Memoria (pestaña Memoria abierta).
- **Ajustes → General → «Notificaciones del sistema»**, activado por defecto. Se guarda en
  `AppSettingsDto.notifications_enabled` (último campo, `#[serde(default = true)]`; los documentos antiguos cargan
  activado) y `SettingsPatch.notifications_enabled` (ausente conserva el valor).
- Servicio reutilizable en la UI: `notify::notify(store, título, cuerpo)` decide (`format::should_notify`, puro) y
  envía el comando `shell.notify` (`NotifySystem { title, body }`). El backend lo atiende en `src-tauri/shell.rs`
  (solo app), limpia caracteres de control y recorta título (80) y cuerpo (240). Los fallos se ignoran.
- Seguridad: el plugin se invoca desde Rust, nunca desde la webview, así que **no se añade ningún permiso** a
  `capabilities/default.json` (la webview no puede lanzar notificaciones arbitrarias) y la CSP no cambia (el canal
  es el IPC existente).
- En E2E el mock registra `shell.notify` en `window.__ARKA_E2E__.calls` y el foco se simula sobrescribiendo
  `Document.prototype.hasFocus`.
- **Fuera de alcance**: autofetch (el servicio queda listo para que lo llame), acciones dentro de la notificación,
  agrupar avisos y notificar la indexación de la Memoria si su pestaña no está abierta.

```gherkin
Escenario: Push fallido en segundo plano
  Dado que Arka no tiene el foco y las notificaciones están activadas
  Cuando falla un push
  Entonces recibo una notificación del sistema "Push ha fallado" con el error

Escenario: Ventana en primer plano
  Dado que Arka tiene el foco
  Cuando falla un fetch
  Entonces solo veo el toast, sin notificación del sistema

Escenario: Desactivadas
  Dado que desactivé «Notificaciones del sistema» en Ajustes
  Cuando termina un clonado sin foco
  Entonces no se envía ninguna notificación
```

## F-29 · Hooks de git visibles y gestionables — P2

**Objetivo**: que un commit, un push o un checkout que falla por un hook no sea un error opaco. El usuario ve qué
hook se ejecutó, su salida y su código, y lo gestiona sin abrir la terminal. Relacionado con F-04 (Commit) y F-15
(Auditoría). Issue #201.

### F-29.1 Vista «Hooks»

- Pestaña «Hooks» del repositorio con cada hook: nombre, ruta, activo/desactivado, ejecutable y última salida
  conocida (código y hace cuánto; clic para verla).
- Carpeta efectiva: `core.hooksPath` si está configurado (relativo a la raíz del árbol, admite `~/`) o la de
  `git rev-parse --git-path hooks` (compartida por los worktrees). Se muestran la carpeta y `core.hooksPath`.
- Solo cuentan los nombres que reconoce git (`man githooks`); los `.sample` se ignoran. `<hook>.disabled` es un hook
  desactivado por Arka. Si conviven ambos, manda el activo.
- La vista no confunde «sin hooks» con otros casos: si la carpeta no se puede leer, muestra el error (`hook.io`); si
  `core.hooksPath` apunta a una carpeta que no existe, lo dice (`dirMissing`); si no hay hooks pero sí archivos con
  nombres que git no reconoce (`pre-commit.sh`), los enumera (`unrecognized`, sin los `.sample`); y avisa de los hooks
  activos de `.git/hooks` que git ignora por `core.hooksPath` (`shadowed`).
- Se recarga con el repositorio (checkout, pull, commit…) y al recuperar el foco, además de con «Recargar».
- Gestores detectados por contenido del script, `core.hooksPath` y archivos de la raíz: **husky** (`.husky`),
  **lefthook** (`lefthook.yml` y variantes), **pre-commit** (`.pre-commit-config.yaml`) y **Arka** (hook de ejemplo).
- La última salida conocida vive en memoria durante la sesión: la de «Ejecutar ahora» y la de cada operación que
  falla por un hook.
- Lógica pura en `arka-core` (`build_hooks`, `classify_hook_file`, `detect_manager`, `supports_hook_run`); E/S en
  `arka-infra` (`GitHooks`, `HookRunLog`).

### F-29.2 Salida del hook cuando falla una operación

- En las operaciones que ejecutan hooks (`commit`, `push`, `checkout`/`switch`, `merge`, `pull`, `am`), `GitRunner`
  activa trace2 (`GIT_TRACE2_EVENT`) hacia un archivo temporal privado (creado nuevo, `0600`, se borra al terminar).
  Los eventos `child_start` con `child_class: "hook"` y su `child_exit` identifican el hook, su código y su duración.
- Si la operación falla por un hook, el error es `git.hook-failed` y lleva `hook: { hook, exitCode, stdout, stderr,
  durationMs }` (`ErrorDto.hook` y `DomainError.hook`, opcional y compatible con los errores anteriores).
- La UI abre un panel de detalle con el hook, el código, la duración y las últimas 12 líneas de la salida, con
  «Ver salida completa» (stdout y stderr por separado), «Copiar salida» y **«Reintentar»** (commit, push/publicar y
  cambio de rama). **Nunca se salta un hook**: no se usa `--no-verify` ni se reintenta solo.

### F-29.3 Acciones (siempre con confirmación)

- **Activar / desactivar**: wizard con el renombrado `<hook>` ↔ `<hook>.disabled`; reversible desde la misma vista.
  No pisa un `.disabled` existente (`hook.exists`).
- **Ver contenido** en solo lectura (hasta 256 KiB, se avisa si se recorta) y **copiar la ruta**.
- **Ejecutar ahora**: wizard que muestra el comando y, al confirmar, ejecuta solo el hook (sin la operación git que lo
  contiene) y enseña salida, código y duración. Con git ≥ 2.36 usa `git hook run <hook> [-- <archivo>]`; con versiones
  anteriores ejecuta el script directamente desde la raíz del árbol con args en array. `commit-msg`,
  `prepare-commit-msg` y `applypatch-msg` reciben un mensaje de prueba editable en un archivo temporal dentro de
  `.git`. Un hook desactivado (`hook.disabled`) o sin permiso de ejecución (`hook.not-executable`) no se ejecuta.
- **Instalar el hook de ejemplo de Arka**: `commit-msg` POSIX que valida Conventional Commits (deja pasar `Merge`,
  `Revert`, `fixup!`, `squash!` y `amend!`). Se crea con `create_new` y permiso de ejecución; si ya hay un
  `commit-msg` activo o desactivado, no se toca (`hook.exists`).

### F-29.4 Aviso en el formulario de commit

- Si `pre-commit` o `commit-msg` están activos y son ejecutables, el formulario de commit avisa de que se ejecutarán,
  con un acceso a la vista «Hooks».

### Fuera de alcance (F-29)

- Editor de scripts con resaltado (se abre el editor externo), ejecutar hooks sin que el usuario lo pida, hooks del
  servidor remoto, persistir la última salida entre sesiones y el «Reintentar» en los cambios de rama del grafo y de
  la paleta (allí se muestra el panel sin reintento).

```gherkin
Escenario: pre-commit que falla
  Dado un pre-commit que sale con código 1 y escribe "lint: 2 errores"
  Cuando hago commit
  Entonces el commit no se crea
  Y veo el panel "El hook pre-commit ha fallado" con "Código de salida 1" y su salida
  Y puedo «Reintentar» el mismo commit

Escenario: Desactivar y reactivar
  Dado un pre-commit activo
  Cuando lo desactivo y confirmo
  Entonces se renombra a pre-commit.disabled y aparece como desactivado
  Y puedo reactivarlo desde la misma vista

Escenario: Ejecutar ahora
  Dado un pre-commit ejecutable
  Cuando elijo «Ejecutar ahora» y confirmo
  Entonces veo su salida, su código y su duración y no se lanza ningún commit

Escenario: Hook de ejemplo
  Dado un repositorio sin commit-msg
  Cuando instalo el hook de ejemplo y confirmo
  Entonces se crea commit-msg ejecutable
  Y si ya existía uno, no se sobrescribe
```

## F-30 · Comparar dos ramas, tags o refs — P1

**Objetivo**: ver qué commits tiene una ref y no la otra, su merge base y el diff agregado sin pasar por el chat de
IA. Concreta el «comparar dos ramas» de F-05 con una vista propia (#203).

### F-30.1 Vista «Comparar»
- Nueva pestaña **Comparar** del repositorio con dos selectores, **Base** y **Comparada**, que aceptan ramas locales,
  remotas, tags o un hash (autocompletado con ramas y tags) y un botón para intercambiarlas. Las últimas 6
  comparaciones de cada repositorio se guardan en `localStorage` y aparecen como **Recientes**.
- Al abrirla sin petición compara la rama actual con `main` (o `master`/`develop`).
- **Resumen**: estado, `↑ahead ↓behind`, merge base (clic → detalle del commit) y acciones. Estados:
  - **Iguales**: apuntan al mismo commit;
  - **Fast-forward posible**: la base es ancestro de la comparada (`behind = 0`);
  - **Ya integrada en la base**: la comparada es ancestro de la base (`ahead = 0`);
  - **Divergidas**: cada lado tiene commits propios (también sin ancestro común).
- **Commits exclusivos** de cada lado («Solo en …») con hash, mensaje, autor y fecha relativa; un clic abre el
  detalle del commit en el Historial (`reveal_commit`, #156). Se listan como mucho 500 por lado (aviso si hay más).
- **Diff agregado** desde el merge base hasta la comparada (`git diff <merge-base> <comparada>`, lo mismo que
  `base...comparada`) con el **árbol de archivos y el visor de diff del detalle de commit** (estado A/M/D/R y `+/−`).
  Sin ancestro común se compara directamente con la punta de la base.
- **Filtros**: por ruta (el filtro del árbol, que también acota los commits a los que tocan esa ruta), por autor (de
  los commits exclusivos; los archivos se limitan a los que tocó ese autor en la comparada) y **«Solo archivos
  cambiados en ambos lados»** (archivos que también cambió la base desde el merge base, candidatos a conflicto).

### F-30.2 Acciones
- **Crear PR** (solo con `gh` instalado y autenticado, F-13.3): abre el wizard de PR con base y head precargados.
  `origin/x` se traduce a la rama local `x`; tags y hashes no ofrecen PR.
- **Preguntar al asistente**: abre el panel del asistente con el adjunto `Rama base...comparada` (F-12.7).
- **Merge…** con el wizard de F-06 precargado: fast-forward → la comparada en la base con `--ff-only` (el botón dice
  «Merge --ff-only…»); ya integrada → la base en la comparada con `--ff-only`; divergidas → la comparada en la base
  con `--no-ff`. Con «Iguales» no se ofrece.
- **Rebase…** con el wizard de F-06 y la base como upstream.

### F-30.3 Entradas
- **«Comparar con…»** en el menú contextual (clic derecho) de cada rama local y remota de la barra lateral: la
  rama es la comparada y la base es la por defecto (si coincide, la rama actual).
- Comando de la paleta (F-53) **«Comparar ramas, tags o commits»**.

### F-30.4 Contrato y arquitectura
- Queries `vc.compareRefs` (`VcCompareRefs { repo, base, compared }` → `RefsComparisonDto`) y `vc.compareFileDiff`
  (`VcCompareFileDiff { repo, base, compared, path }` → diff unificado). Errores: `compare.invalid-ref` (vacía,
  espacios, empieza por `-` o contiene `..`), `compare.unknown-ref` y `compare.invalid-path`.
- La lógica es pura en `arka-core` (`version_control::domain::compare`): recuento de
  `git rev-list --left-right --count base...comparada`, `git merge-base`, `git log --left-right --name-only` y el
  estado. El adaptador `GitRefCompare` (`arka-infra`) solo ejecuta git con argumentos en array y se prueba contra
  repositorios temporales.
- **Fuera de alcance**: revisión con comentarios (#191) y comparar tres o más refs.

```gherkin
Escenario: Rama divergida
  Dado main y feature/x con commits propios desde su ancestro común
  Cuando comparo base main con feature/x
  Entonces veo «Divergidas», el merge base y solo los commits y archivos de cada lado

Escenario: Fast-forward
  Dado que main es ancestro de feature/x
  Cuando los comparo
  Entonces veo «Fast-forward posible» y «Merge --ff-only…» abre el wizard con esa estrategia

Escenario: Filtro de ruta
  Dado una comparación con archivos en src/ y docs/
  Cuando escribo "docs" en el filtro
  Entonces el árbol y las listas de commits solo muestran lo que toca docs/
```

## F-31 · Verificación de firmas GPG/SSH en commits y tags — P2

**Objetivo**: cerrar el ciclo de la firma. Si Arka permite firmar (F-04.4, con la identidad de F-20), también debe
verificar y mostrar el resultado de las firmas de commits y tags, incluidos los que llegan del remoto.
Relacionada con F-04.4 (firma al commitear), F-10 (tags) y F-20 (perfiles). Issue #205.

- **F-31.1 · Modelo**: el estado es el de `%G?` de git (`G` verificada, `B` inválida, `U` no confiable, `X` firma
  caducada, `Y` clave caducada, `R` clave revocada, `E` no se puede comprobar / clave desconocida, `N` sin firma),
  con `%GS` (firmante), `%GK` (clave), `%GF`/`%GP` (huella y huella primaria) y `%GT` (confianza). El dominio
  (`arka-core`, sin E/S) lo traduce a una gravedad (`verified`, `unverified`, `invalid`, `unsigned`) y a una
  explicación, e interpreta también las líneas `[GNUPG:]` y el texto de `ssh-keygen` de `git verify-commit --raw` /
  `git verify-tag --raw` (de ahí sale la fecha de la firma).
- **F-31.2 · Grafo**: badge discreto (icono de escudo) para firma verificada; estado distinto en ámbar para firma
  correcta de clave no confiable, caducada, revocada o desconocida, y en rojo para firma inválida. Sin firma, sin
  badge. **La verificación nunca bloquea el render**: `%G?` no va en el `git log` del grafo (cada commit firmado lanza
  `gpg`/`ssh-keygen`, ~15 ms; 100 commits firmados pasan de ~13 ms a ~1,7 s). La UI pide en segundo plano solo los
  commits visibles, en lotes de 40 (`vc.signatures`, un `git log --no-walk` por lote), y no repite hashes ya pedidos.
  Los commits sin firma no lanzan ningún proceso de verificación (git solo invoca a GPG/SSH si hay firma).
- **Caché**: por hash (y por id del objeto tag) en el backend, compartida por las consultas. Se invalida al cambiar la
  configuración de confianza: un token con toda la configuración `gpg.*`, el `GNUPGHOME` efectivo y la fecha de
  modificación del llavero (`pubring.kbx`, `pubring.gpg`, `trustdb.gpg`) y de `gpg.ssh.allowedSignersFile`.
- **F-31.3 · Detalle del commit**: sección «Firma» con estado, tipo (GPG/SSH), firmante, clave, huella, confianza,
  fecha de la firma y explicación (`vc.commitSignature`, bajo demanda; un commit sin firma no muestra la sección ni
  lanza `verify-commit`).
- **F-31.4 · Tags**: la barra lateral indica con el mismo badge si cada tag anotado está firmado y en qué estado
  (`vc.tagSignatures`: `for-each-ref` detecta la firma y solo se lanza `verify-tag` para los firmados). Al pulsar el
  badge se abre el detalle de la firma del tag.
- **F-31.5 · Ajustes → Firmas**: «Mostrar badges de firma en el historial» (activado por defecto;
  `AppSettingsDto.signature_badges`, último campo con `#[serde(default)]`), carpeta de GnuPG (`gnupg_home`; vacío =
  la del entorno) y lista **de solo lectura** de las claves de confianza: `gpg --list-keys --with-colons` con ese
  `GNUPGHOME` y las entradas de `gpg.ssh.allowedSignersFile` (`vc.trustedKeys`).
- **Tests sin red**: dominio con salidas reales de git/gpg/ssh-keygen; integración con claves generadas en un
  `GNUPGHOME` temporal (`gpg --batch --quick-gen-key`, sin passphrase) y con `ssh-keygen` y un `allowed_signers`
  temporal (commit válido, manipulado, de clave desconocida o fuera de `allowed_signers`, sin firma y tag firmado).
  Si `gpg` o `ssh-keygen` no están instalados, esos tests se saltan con un aviso.
- **Fuera de alcance**: crear o gestionar claves (se hace con `gpg`/`ssh-keygen`), firmar tags desde la UI y descargar
  claves de un keyserver.

```gherkin
Escenario: Commit firmado y válido
  Dado un commit firmado con una clave de confianza
  Cuando aparece en el historial
  Entonces veo un badge «Firma verificada» y en el detalle el firmante y la huella

Escenario: Commit manipulado
  Dado un commit cuya firma no coincide con su contenido
  Cuando aparece en el historial
  Entonces veo el badge rojo «Firma inválida» y la explicación en el detalle

Escenario: Commit sin firma
  Dado un commit sin firma
  Cuando aparece en el historial
  Entonces no hay badge y no se lanza ningún proceso de verificación

Escenario: Tag firmado
  Dado un tag anotado firmado
  Cuando abro la sección Tags
  Entonces veo su estado de firma y, al pulsarlo, el firmante, la huella y la fecha

Escenario: Cambia la configuración de confianza
  Dado que cambio GNUPGHOME o allowed_signers
  Cuando vuelvo a ver el historial
  Entonces las firmas se verifican de nuevo con la nueva configuración
```

## F-32 · Gestión de claves SSH — P1

**Historia**: Como usuario nuevo quiero crear, cargar y probar mis claves SSH desde Ajustes para usar GitHub, GitLab o
Bitbucket por SSH sin abrir una terminal. Relacionada con F-23 (Integraciones), F-24 (remotos por SSH) y F-01.4
(clonar). Issue #204.

### F-32.1 Listado de claves (Ajustes → Claves SSH)
- Lista las claves públicas de `~/.ssh` (`*.pub`): nombre de archivo, tipo (`ED25519`, `RSA`…), bits, comentario,
  huella `SHA256:…` (`ssh-keygen -lf`), si existe la clave privada y si está **cargada en ssh-agent** (huellas de
  `ssh-add -l`). Si el agente no está disponible se indica sin romper la lista.
- Nunca se lee ni se muestra el contenido de una clave privada: solo se comprueba que el archivo existe.

### F-32.2 Generar una clave (wizard)
- Pasos: **Tipo y nombre** (Ed25519 por defecto, RSA 4096 opcional; nombre de archivo sugerido que no exista) →
  **Comentario y passphrase** (comentario = email global de git por defecto; passphrase opcional con confirmación) →
  **Resumen** (ruta, tipo, comentario y si lleva passphrase) y «Generar».
- Se ejecuta `ssh-keygen -t <tipo> -C <comentario> -f <ruta> -q` con argumentos en array, nunca a través de un
  shell; sin passphrase se añade `-N ""` y con passphrase esta llega por `SSH_ASKPASS` (F-32.5), nunca con `-N`. Si `~/.ssh` no existe se crea con permisos 0700; `ssh-keygen` deja la privada en 0600 y la
  pública en 0644.
- **Nunca sobrescribe**: si existe la privada o la `.pub` con ese nombre, error `ssh-key.exists` y no se lanza
  `ssh-keygen`.
- Validación en dominio: nombre sin separadores de ruta, sin `..`, sin `-` ni `.` inicial, sin acabar en `.pub` y de
  como mucho 64 caracteres `[A-Za-z0-9._@-]`; comentario sin saltos de línea (≤ 256); passphrase vacía o de al menos
  5 caracteres, sin saltos de línea.
- La passphrase solo viaja al proceso: no se guarda en JSON, no aparece en el `Debug` del mensaje, en la auditoría, en
  los logs ni en el estado de la UI (el wizard la borra en cuanto termina, con éxito o error).
- Al terminar se muestra la huella y la clave pública de la nueva clave.

### F-32.3 Acciones sobre una clave
- **Copiar clave pública** al portapapeles (`sshKeys.publicKey`, solo archivos `.pub`).
- **Añadir a ssh-agent** (`ssh-add <privada>`): si la clave tiene passphrase y no hay forma de pedirla
  (`ssh-key.passphrase-required`) o no hay agente (`ssh-key.agent-unavailable`), se explica cómo hacerlo en una
  terminal.
- **Probar conexión** con GitHub, GitLab o Bitbucket (diálogo con resumen y confirmación):
  `ssh -T -o BatchMode=yes -o StrictHostKeyChecking=accept-new -o ConnectTimeout=10 [-i <privada> -o
  IdentitiesOnly=yes] git@<host>` con límite de tiempo. El dominio interpreta la salida: éxito («successfully
  authenticated», «Welcome to GitLab», «authenticated via», «logged in as», con el usuario si aparece), clave
  rechazada (`Permission denied`), clave de host cambiada, host inalcanzable o tiempo agotado.
- **Subir a GitHub** (`gh ssh-key add <pub> --title <título>`) solo si `gh` está autenticado; diálogo con resumen
  (clave, huella, cuenta y título) y confirmación. Sin el permiso `admin:public_key` se indica
  `gh auth refresh -s admin:public_key`.

### F-32.4 Contrato y arquitectura
- Mensajes `sshKeys.list` (Query), `sshKeys.generate` (Command), `sshKeys.publicKey` (Query), `sshKeys.addToAgent`
  (Command), `sshKeys.test` (Query) y `sshKeys.uploadToGitHub` (Command).
- Puerto `SshKeyGateway` en `arka-core` (contexto `ssh`, sin E/S) y adaptador `SshKeysCli` en `arka-infra`
  (`ssh-keygen`, `ssh-add`, `ssh`); `gh ssh-key add` amplía `GitHubGateway`.
- Tests sin red: dominio y handlers con dobles; parsers del adaptador con salidas reales; integración con un
  `ssh-keygen` real en un `HOME` temporal (se saltan si falta `ssh-keygen`).

### Fuera de alcance (F-32, primera entrega)
- Gestionar claves en la forja por API (salvo `gh ssh-key add`), certificados SSH y sustituir al agente del sistema.
  Importar, borrar y pedir la passphrase para `ssh-add` llegaron después (F-32.6–F-32.8, #235).

```gherkin
Escenario: Generar una clave Ed25519
  Dado que no existe ~/.ssh/id_ed25519
  Cuando genero una clave Ed25519 con el comentario "ana@ejemplo.com" y una passphrase
  Entonces se crean ~/.ssh/id_ed25519 (0600) e ~/.ssh/id_ed25519.pub (0644)
  Y veo su huella y su clave pública, pero nunca la privada ni la passphrase

Escenario: No sobrescribir una clave existente
  Dado que ya existe ~/.ssh/id_ed25519
  Cuando intento generar otra clave con ese nombre
  Entonces veo "Ya existe una clave con ese nombre" y no se ejecuta ssh-keygen

Escenario: Ver si la clave está cargada en el agente
  Dado una clave cuya huella aparece en ssh-add -l
  Cuando abro Ajustes → Claves SSH
  Entonces la clave aparece marcada como "En el agente"

Escenario: Probar la conexión con GitHub
  Dado una clave subida a GitHub y cargada en el agente
  Cuando pruebo la conexión con github.com
  Entonces veo "Autenticado como ana"

Escenario: Clave rechazada
  Dado una clave que la forja no conoce
  Cuando pruebo la conexión
  Entonces veo "La forja rechazó la clave" con una pista para subirla

Escenario: Subir la clave a GitHub
  Dado que gh está autenticado como "ana"
  Cuando elijo "Subir a GitHub", reviso el resumen y confirmo
  Entonces se ejecuta gh ssh-key add con la clave pública y el título indicado
```

### F-32.5 Passphrase fuera de la línea de órdenes (#235)
- La passphrase nunca es un argumento de `ssh-keygen` ni de `ssh-add`: `/proc/<pid>/cmdline` es legible por cualquier
  usuario local, mientras que `/proc/<pid>/environ` solo lo lee el mismo usuario (y root).
- Mecanismo: OpenSSH (≥ 8.4) pide la passphrase al programa de `SSH_ASKPASS` cuando `SSH_ASKPASS_REQUIRE=force`,
  también `ssh-keygen` al crear una clave sin `-N` (verificado con OpenSSH 10.2). El ayudante es **el propio binario de
  Arka**: con `ARKA_ASKPASS=1` responde con `ARKA_ASKPASS_SECRET` y termina antes de abrir ninguna ventana
  (`arka_infra::askpass`, llamado al principio de `main`). El secreto solo existe en el entorno del hijo.
- El ayudante se niega (código 1) si no hay passphrase, si la pregunta es «Bad passphrase…» (evita el bucle de
  reintentos de `ssh-add`) o si es una confirmación (`SSH_ASKPASS_PROMPT=confirm|none`).
- Si el ayudante falla, `ssh-keygen` guarda la clave **sin cifrar** sin avisar. Por eso, tras generar con passphrase,
  Arka comprueba con `ssh-keygen -y -P "" -f <privada>` que la passphrase vacía no la abre; si la abre, borra ambos
  archivos y devuelve `ssh-key.askpass-failed`.
- Sin ayudante disponible (no se conoce el ejecutable) no se genera ni se carga ninguna clave con passphrase:
  `ssh-key.askpass-unavailable`.
- **Riesgo residual**: el proceso hijo y el ayudante tienen el secreto en su entorno mientras viven (segundos), legible
  por el mismo usuario o root, que ya podrían leer la memoria de Arka. OpenSSH anterior a 8.4 ignora
  `SSH_ASKPASS_REQUIRE` (la comprobación anterior evita la clave sin cifrar). En Windows (Win32-OpenSSH) el binario de
  la app es de subsistema gráfico; el mecanismo no se ha verificado allí y, si falla, se informa sin crear la clave.

### F-32.6 Cargar en el agente una clave protegida
- «Añadir al agente» prueba primero sin passphrase (`ssh-add` con el ayudante, que se niega al instante). Si la clave
  está protegida (`ssh-key.passphrase-required`) se abre un diálogo con un campo de contraseña; al confirmar se envía
  `sshKeys.addToAgent { name, passphrase }`.
- Passphrase errónea → `ssh-key.wrong-passphrase`, aviso en el diálogo y campo vacío para reintentar. La passphrase
  se borra del estado tras cada intento y al cerrar; no aparece en `Debug`, logs ni mensajes de error.
- Dominio: `Passphrase::existing` acepta passphrases cortas (claves antiguas) pero no caracteres de control.

### F-32.7 Importar una clave por ruta
- Ajustes → Claves SSH → «Importar»: wizard **Origen** (ruta absoluta de la privada o de su `.pub`; nombre sugerido
  = nombre del archivo, editable) → **Confirmar** (origen y destino `~/.ssh/<nombre>` 0600 / `.pub` 0644) →
  `sshKeys.import { path, name }`.
- Requisitos: ruta absoluta, la privada empieza por `-----BEGIN … PRIVATE KEY-----` (solo se mira la cabecera; nunca
  se muestra) y ≤ 64 KB, la `.pub` al lado es una clave pública válida. Nunca sobrescribe (`ssh-key.exists`); los
  archivos se crean con `create_new` y los permisos desde el primer byte; el original no se toca.
- Errores: `ssh-key.import-path`, `ssh-key.import-invalid`, `ssh-key.import-failed`.

### F-32.8 Borrar una clave con confirmación escrita
- Botón de papelera en cada clave → wizard **Revisar** (rutas de la privada y la `.pub`, huella, si está en el agente)
  → **Confirmar** escribiendo el nombre exacto de la clave → `sshKeys.delete { name, confirmation }`.
- El dominio rechaza la orden si `confirmation` no coincide (`ssh-key.confirmation-mismatch`). Antes de borrar se
  intenta `ssh-add -d <pub>` (sin agente no pasa nada); después se borran la privada y la `.pub`.

### F-32.9 Página de claves de la forja
- Fila «Claves en tu forja» con GitHub (`https://github.com/settings/keys`), GitLab
  (`https://gitlab.com/-/user_settings/ssh_keys`) y Bitbucket (`https://bitbucket.org/account/settings/ssh-keys/`),
  abiertas con `shell.openExternal` (solo https).

### Contrato (F-32.5–F-32.9)
- `sshKeys.addToAgent` gana `passphrase` (opcional, omitida si está vacía, redactada en `Debug`).
- Nuevos `sshKeys.import` (Command → `SshKeyDto`) y `sshKeys.delete` (Command → `()`); `SshKeyGateway` gana
  `import` y `delete`.

### Aplazado (#235)
- Detectar que falta la clave al añadir o clonar un remoto SSH y ofrecer generarla o cargarla.
- Selector de archivo nativo para importar (hoy la ruta se escribe o se pega).

```gherkin
Escenario: Cargar una clave protegida en el agente
  Dado una clave con passphrase que no está en ssh-agent
  Cuando pulso "Añadir al agente"
  Entonces Arka me pide la passphrase en un campo de contraseña
  Y al escribirla la clave queda "En el agente" sin que la passphrase aparezca en la línea de órdenes

Escenario: Importar una clave
  Dado una clave en /home/ana/Descargas/trabajo con su .pub
  Cuando la importo y confirmo el resumen
  Entonces existen ~/.ssh/trabajo (0600) y ~/.ssh/trabajo.pub (0644) y el original sigue igual

Escenario: Borrar una clave
  Dado la clave "vieja"
  Cuando la borro
  Entonces solo se borra tras escribir "vieja" y deja de estar en el agente
```

---

## F-33 · Revisión de código — P1

**Historia**: Como revisor quiero ver todos los cambios de una PR o de una rama, marcar lo que ya he revisado,
comentar líneas (con ayuda de la IA) y saber si mis comentarios se han corregido, sin salir de Arka. Relacionada con
F-30 (Comparar), F-13 (GitHub) y F-12 (Asistente IA). Issue #191. Esta primera entrega es un MVP.

### F-33.1 Vista «Revisión» de una PR o una rama
- Nueva pestaña **Revisión** del repositorio. Se abre con **«Revisar»** en una PR de la pestaña GitHub
  (base `origin/<base>`, head `origin/<head>`) o con **«Revisar rama»** en el menú contextual de una rama de la barra
  lateral (base = la rama por defecto, head = la rama). Sin petición revisa la rama actual frente a `main`
  (o `master`/`develop`).
- Reutiliza la comparación de F-30: diff agregado desde el merge base hasta el head (`base...head`), con estado
  A/M/D/R y `+/−` por archivo, y el diff de cada archivo con `vc.compareFileDiff`.
- Si una ref no existe en local (p. ej. la rama de una PR sin fetch) se explica que hay que hacer fetch.

### F-33.2 Archivos «Revisado» y progreso
- Cada archivo tiene una casilla **«Revisado»**. El estado se guarda en local (`review-state.json`, mismo patrón
  `DocumentStore` que el resto de ajustes) por repositorio + revisión (PR `#n` o rama `base...head`) + archivo,
  junto con el **hash del blob** revisado (`git diff --raw` en el head).
- Si el blob del archivo cambia después de marcarlo (nuevos commits), vuelve a **«no revisado»** y se indica
  «Cambió desde tu revisión».
- Barra de progreso **«7 / 12 revisados»** y filtros **Todos / Pendientes / Revisados**.

### F-33.3 Comentarios en borrador
- Cada línea del diff tiene un botón **«Comentar»**. El comentario se guarda en local como **borrador** con ruta,
  línea, lado (`right` = versión nueva, `left` = versión base), texto y el **commit head** sobre el que se escribió.
- Los borradores se listan en el panel lateral y en línea en el diff; se pueden **editar** y **eliminar**.
- Validación: texto no vacío (≤ 65 536 caracteres), línea ≥ 1 y ruta relativa sin `..`.

### F-33.4 Publicar la revisión (GitHub)
- En una PR de GitHub, **«Publicar revisión…»** abre un wizard: **Resumen** (PR, número de comentarios y cada uno con
  ruta:línea) y comentario general opcional → **Confirmar**. Es una acción hacia fuera: nada se publica sin confirmar.
- Envía **una única revisión** con `gh api -X POST repos/{owner}/{repo}/pulls/<n>/reviews --input -`
  (`event: COMMENT`, `commit_id` = head revisado y `comments[]` con `path`, `line`, `side` `LEFT`/`RIGHT` y `body`),
  con argumentos en array y el JSON por stdin. Al publicarse se borran los borradores enviados.
- GitHub ancla cada comentario al número de línea en `commit_id`. Si el head avanzó desde que se escribió un borrador y
  su línea ya no es la misma (cambió, se desplazó o el commit no está en local), **no se publica nada** y se dice qué
  borradores hay que revisar (`review.stale-drafts`); nunca se recolocan solos.
- Errores: `review.not-a-pr` (revisión de rama), `review.no-drafts`, `review.stale-drafts` y los de `gh` (sin sesión, red, 422).

### F-33.5 Comentarios publicados en la PR
- Los comentarios de revisión existentes se leen con `gh api repos/{owner}/{repo}/pulls/<n>/comments --paginate` y se
  muestran en línea en el diff (autor, texto y enlace) y en el panel lateral.

### F-33.6 Revisión asistida por IA
- **«Revisar con IA»** sobre un archivo o sobre todo el cambio pide al proveedor configurado (F-12.1) hallazgos en
  JSON: `path`, `line`, `side`, `severity` (`info`, `warning`, `error`), `message` y `suggestion` opcional.
- El parser es robusto: acepta un array, un objeto `{"findings": […]}` o JSON envuelto en texto o en bloques
  ```` ``` ````, ignora entradas inválidas o de archivos fuera del cambio y **nunca muestra JSON crudo**; si no hay
  hallazgos válidos se dice «La IA no encontró nada que comentar».
- El diff pasa por la misma política y presupuesto que F-41.2: los archivos de secretos, lockfiles y binarios **no se
  envían** (tampoco al pedir la revisión de uno de ellos) y se listan, igual que los recortados.
- Si el modelo agota los tokens o su JSON no se puede leer, se muestran los hallazgos que llegaron enteros y se avisa
  de que la respuesta está incompleta (`AiReviewReportDto { suggestions, omitted, truncated, incomplete }`).
- Las sugerencias aparecen como **comentarios sugeridos**: **Aceptar** (pasa a borrador), **Editar** (abre el
  borrador con el texto) o **Descartar**. Nada de la IA se publica sin pasar por el wizard de F-33.4.
- La respuesta pertenece a la revisión que la pidió: si mientras tanto se abre otra, se descarta.

### F-33.7 Seguimiento de correcciones
- Cada comentario (borrador o publicado) guarda el commit head sobre el que se hizo (en GitHub, `original_commit_id`
  y `original_line`).
- Cuando el head avanza, para cada comentario del lado `right` se calcula el diff de ese archivo entre el commit del
  comentario y el head actual: si alguna línea comentada se borró o modificó, o el archivo se borró, el comentario
  pasa a **«Posiblemente corregido»**; si no, **«Pendiente»**. Sobre el head actual no hay badge. Si el commit no
  existe en local, el estado es **desconocido** (sin badge).
- La lógica (hunks de `git diff <commit> <head> -- <ruta>`) es pura en `arka-core` y tiene tests unitarios.

### F-33.8 Contrato y arquitectura
- Contexto `review` en `arka-core` (sin E/S). Mensajes: `review.open` (Query → `ReviewDto`), `review.markFile`,
  `review.saveDraft` (→ id), `review.deleteDraft`, `review.publish` (Commands), `review.prComments` y `review.ai`
  (Queries).
- Puertos: `ReviewStateStore` (`DocumentStore`), `ReviewGitReader` (`git diff --raw`), `PullRequestReviewGateway`
  (`gh api`) y `DraftIdGenerator`; reutiliza `RefCompareGateway` (F-30) y `Completion` del asistente (F-12).
- Infra: `GitReview` (git) y `GhCli` (`gh api`), con parsers probados con JSON de ejemplo.

### F-33.9 Resaltado de sintaxis con temas
- Motor propio en Rust puro dentro de `arka-ui` (ADR-0016): sin dependencias nuevas, funciona en WASM y se prueba en
  nativo. Detecta el lenguaje por extensión y nombre de archivo (`src/main.rs`, `Dockerfile`, etc.) y por el lenguaje
  del bloque Markdown (```rust`); si no lo reconoce, texto plano. Primera tanda: Rust, TypeScript/JavaScript,
  Python, Go, Java, Kotlin, C#, C/C++, PHP, Swift, SQL, Shell, HTML, CSS, JSON, YAML, TOML, Markdown y Dockerfile.
- Tokens con clase semántica propia y color por tema: palabra clave, tipo/clase, función, método, variable, parámetro,
  propiedad/campo, constante, cadena, número, comentario, operador, anotación/decorador y macro.
- Comentarios y cadenas multilínea (`/* */`, `<!-- -->`, `"""`/`'''`, plantillas JS, etc.) conservan su estado
  entre líneas y hunks. Si un hunk empieza a mitad de bloque, una heurística de mejor esfuerzo reconoce un cierre
  (`*/`, `-->`, comilla triple o backtick) antes de cualquier apertura y colorea hasta él; no reconstruye el archivo
  completo fuera del diff.
- Temas en `styles.css` como variables `--syn-*` con contraste AA sobre el fondo del código y de las líneas
  añadidas/borradas: **GitHub claro**, **GitHub oscuro**, **Monokai** y **One Dark**. Por defecto «Seguir el tema de
  la app» (GitHub oscuro con tema oscuro, GitHub claro con tema claro).
- Selector en Ajustes → General → Apariencia con vista previa del código; acceso rápido en el visor de diff y en
  Revisión. La elección se guarda en `AppSettingsDto.syntaxTheme` (`SyntaxTheme`).
- Se aplica en la vista Revisión, diff de commit y cambios sin commit, historial de archivo, editor de conflictos,
  comparar y bloques de código del asistente e issues/PR.
- Los diffs de más de 1500 líneas no se tokenizan: se muestran en texto plano con un aviso para no bloquear la UI.
- El código se pinta siempre como nodos de texto (nunca HTML interpretado): las etiquetas y scripts quedan visibles
  como texto.

### Fuera de alcance (F-33, MVP)
- Resolver o reabrir hilos en GitHub, responder hilos, «Aprobar» / «Pedir cambios» y reglas de aprobación de varios
  revisores.
- GitLab y Bitbucket (F-23), sincronizar el *Viewed* nativo de GitHub, diff en paralelo, revisión por commit y
  exportar notas a Markdown.

```gherkin
Escenario: Marcar archivos como revisados
  Dado una rama con 3 archivos cambiados frente a main
  Cuando abro «Revisar rama» y marco 2 archivos como «Revisado»
  Entonces veo «2 / 3 revisados» y el filtro «Pendientes» muestra solo el tercero

Escenario: Un archivo revisado recibe un commit nuevo
  Dado un archivo marcado como revisado
  Cuando la rama recibe un commit que lo modifica
  Entonces vuelve a «no revisado» con el aviso «Cambió desde tu revisión»

Escenario: Comentario en borrador
  Dado el diff de un archivo en la revisión
  Cuando comento la línea 12 con «Falta validar el nombre»
  Entonces el borrador aparece en la línea 12 y en el panel de borradores, y puedo editarlo

Escenario: Sugerencias de la IA
  Dado un proveedor de IA configurado
  Cuando pulso «Revisar con IA»
  Entonces veo comentarios sugeridos con severidad y, al aceptar uno, pasa a mis borradores
  Y ninguno se publica sin el wizard de publicación

Escenario: Publicar la revisión
  Dado una PR de GitHub con 2 borradores
  Cuando pulso «Publicar revisión…», reviso el resumen y confirmo
  Entonces se envía una sola revisión con los 2 comentarios y los borradores desaparecen

Escenario: Seguimiento de correcciones
  Dado un comentario en la línea 12 hecho sobre el commit A
  Cuando la rama recibe un commit B que modifica la línea 12
  Entonces el comentario muestra «Posiblemente corregido»
  Y un comentario sobre una línea que B no toca muestra «Pendiente»

Escenario: Resaltado de sintaxis en Revisión
  Dado un diff de un archivo Rust en Revisión
  Cuando abro el archivo
  Entonces las palabras clave, funciones, tipos, cadenas, números y comentarios tienen su color
  Y el fondo de las líneas añadidas y borradas sigue visible
  Y un `<script>` o `<img>` dentro del código se ve como texto y no se interpreta

Escenario: Elegir tema de sintaxis
  Dado el visor de diff abierto
  Cuando elijo «Monokai» en el selector rápido (o en Ajustes → General → Apariencia)
  Entonces los tokens cambian de color al instante
  Y el ajuste se guarda para el próximo arranque
  Y «Seguir el tema de la app» usa GitHub oscuro o claro según el tema de la app
```

## F-34 · Actualizaciones de la aplicación — P1

**Historia**: Como usuario quiero que Arka Git compruebe, descargue e instale versiones nuevas firmadas desde GitHub
Releases, con progreso y sin reinstalar a mano (#56, ADR-0011).

### F-34.1 Buscar actualizaciones (Ajustes → General)
- Botón «Buscar actualizaciones» (`updates.check`, Query): consulta
  `https://github.com/josAlba/Arka-git/releases/latest/download/latest.json` y compara versiones SemVer (una
  pre-release es anterior a su estable; nunca se ofrece una versión igual o anterior).
- Sin `latest.json` en la última release (404) → `upToDate`. Cualquier otro error HTTP o de red → `updates.network`,
  nunca «al día».
- Resultados: `available` (versión, notas y fecha), `upToDate`, `notConfigured` y `unsupported`.

### F-34.2 Wizard de instalación
- Pasos: **Versión** (instalada → nueva y notas) → **Confirmar** (resumen, verificación de firma y aviso de reinicio)
  → **Descargar** (barra de progreso; `updates.install` emite `{downloaded, total, percent}` por streaming, una vez
  por punto porcentual) → **Reiniciar**. Nada se descarga sin confirmar ni se reinicia sin pulsar «Reiniciar».
- En Windows el instalador cierra la app, así que se lanza al pulsar «Reiniciar»; en macOS y AppImage la versión nueva
  queda instalada al terminar la descarga. Si en Windows se sale sin reiniciar, hay que volver a descargarla.
- La firma minisign se verifica con la clave pública compilada (`requireSignedVersion`). Errores con código estable:
  `updates.signature`, `updates.network`, `updates.platform`, `updates.manifest`, `updates.stale`,
  `updates.not-newer`, `updates.install`, `updates.busy`. Ante cualquier error la app sigue en la versión actual.

### F-34.3 Reiniciar
- `updates.restart` (Command) pide a Tauri un reinicio ordenado (se cierran las terminales).
- Con trabajo en curso (F-42.3) no reinicia: responde `updates.busy`, la UI lo explica y «Reiniciar» sigue disponible.

### F-34.4 Cuándo no hay actualizaciones automáticas
- **Sin clave pública** (vacía o de ejemplo en `plugins.updater.pubkey`): `notConfigured` sin tocar la red; la UI
  dice «Actualizaciones no configuradas».
- **`.deb`/`.rpm`**: `unsupported` (`packageManager`); los actualiza el gestor de paquetes. Solo `.app`, NSIS y
  AppImage se autoactualizan.
- **Compilación de desarrollo** (sin bundle): `unsupported` (`development`).

### F-34.5 Comprobar al iniciar
- Ajuste `checkUpdatesOnStart` (activado por defecto). Al arrancar solo avisa (toast) si hay versión nueva; los
  errores se callan. Sin clave pública no hace nada.

### F-34.6 Contrato y arquitectura
- Mensajes `updates.check`, `updates.install` y `updates.restart`; DTOs `UpdateCheckDto` y `UpdateProgressDto`.
- Contexto `updates` en `arka-core` (dominio `AppVersion`, `UpdaterSetup`, `DownloadProgress`; puerto
  `UpdaterGateway`) y adaptador `TauriUpdater` en `src-tauri` sobre `tauri-plugin-updater`, usado solo desde Rust: la
  ventana no tiene permisos `updater:*` ni `process:*`.
- Máquina de estados del wizard en `arka-ui/src/updates.rs` (pura, con tests nativos).

```gherkin
Escenario: Hay una versión nueva
  Dado que existe una release con latest.json y firma válida
  Cuando pulso "Buscar actualizaciones"
  Entonces veo la versión nueva y sus notas
  Y tras confirmar puedo descargar con progreso
  Y al terminar puedo reiniciar para instalarla

Escenario: Firma inválida
  Dado un artefacto manipulado o sin firma válida
  Cuando se descarga
  Entonces la actualización se rechaza con un error claro
  Y la app sigue funcionando en la versión actual

Escenario: Actualizaciones no configuradas
  Dado una compilación sin clave pública del updater
  Cuando pulso "Buscar actualizaciones"
  Entonces veo "Actualizaciones no configuradas" y no se hace ninguna petición de red

Escenario: Instalada con .deb
  Dado que Arka Git se instaló con el paquete .deb
  Cuando pulso "Buscar actualizaciones"
  Entonces se me indica que la actualice con el gestor de paquetes
```

## F-35 · Bisect guiado — P2

> Issue #208. Relacionada con F-02 (Historial), F-06 (operaciones en curso) y F-12 (asistente).

Encontrar el commit que introdujo un fallo con un asistente sobre `git bisect`, sin memorizar comandos ni perder el
estado si se cierra la app a mitad.

**Alcance MVP implementado**: F-35.1 a F-35.7. **Aplazado**: `git bisect run` con un script (necesitará confirmación
explícita y salida en directo), términos personalizados (`--term-old/--term-new`: se leen como bueno/malo pero no se
pueden elegir), `--first-parent`, bisección limitada a rutas (`-- <pathspec>`), bisect en submódulos, atajos de
teclado propios para Bueno/Malo/Saltar y «Reset» del culpable desde el panel (se hace con el wizard de F-06).

### F-35.1 Empezar (wizard)
- Entradas: «Buscar regresión desde aquí (bisect)…» en el menú contextual de un commit del Historial (ese commit
  queda como **bueno**). El **malo** es `HEAD` por defecto; ambos aceptan rama, tag o hash.
- Paso 1 valida en vivo (`vc.bisectCheck`): las dos refs existen, son distintas y el bueno es **ancestro** del malo;
  muestra «N commits por revisar · ≈ P pasos». Si no hay commits intermedios no deja continuar.
- Paso 2 (resumen): hashes, estimación, comando equivalente (`git bisect start <malo> <bueno>`) y aviso de que HEAD
  queda separado hasta terminar.
- `vc.bisectStart` rechaza con códigos estables: `bisect.invalid-ref`, `bisect.unknown-ref`, `bisect.not-ancestor`,
  `bisect.active` (ya hay uno), `integration.busy` (merge/rebase/cherry-pick/revert en curso) e `integration.dirty`
  (cambios en archivos con seguimiento; los no seguidos no bloquean).

### F-35.2 Candidato y decisión
- Panel «Bisect» encima de las pestañas del repositorio (visible en todas) mientras hay un bisect en curso: commit a
  probar (HEAD) con autor y fecha, «N pendientes · ≈ P pasos», barra de progreso («paso X de ≈ Y») y botones
  **Bueno / Malo / Saltar** (`vc.bisectMark` → `git bisect good|bad|skip`).
- «Detalles» (plegable) muestra los **cambios del candidato** (archivos con estado y `+/−`, reutilizando `vc.commit`).
- La estimación de pasos sigue a `estimate_bisect_steps` de git (incluye el paso actual).

### F-35.3 Rango pendiente y decisiones
- Rango pendiente: commits de `<malo> --not <buenos>` sin el malo ni los saltados, del más nuevo al más antiguo
  (máximo 500 en la UI; el recuento es completo).
- Registro de decisiones interpretado de `git bisect log` (bueno, malo, saltado), en orden.
- «Saltar» no cuenta como bueno ni malo: el commit sale del rango y el recuento baja.

### F-35.4 Resultado
- Cuando git encuentra el **primer commit malo** (`# first bad commit` en el log) el panel lo destaca con acciones:
  **Ver detalle** (Historial con el commit seleccionado), **Crear rama** (sin mover HEAD), **Terminar y revertir…**
  (termina el bisect y abre el wizard de revert de F-06) y **Abrir en el asistente** (adjunta el commit, F-12).
- Si solo quedan commits saltados se listan los posibles culpables (`# possible first bad commit`).
- «Terminar bisect» ejecuta `git bisect reset` y vuelve a la rama original (`.git/BISECT_START`).

### F-35.5 Abortar
- «Abortar bisect» siempre visible mientras no ha terminado; es un wizard de confirmación con la rama a la que se
  vuelve, cuántas decisiones se descartan y el comando (`git bisect reset`). Deja el repositorio como estaba.

### F-35.6 Persistencia y detección
- El estado vive solo en los ficheros de git (`.git/BISECT_*`), no en Arka: un bisect a medias sobrevive a cerrar la
  app. Al abrir el repo (y en cada refresco) `vc.bisectState` lo detecta, igual que merge/rebase, y el panel aparece
  con el candidato actual. En un worktree se usa su propio directorio git.

### F-35.7 Contrato y arquitectura
- Queries `vc.bisectState` (`BisectStateDto`) y `vc.bisectCheck` (`BisectCheckDto`); commands `vc.bisectStart`,
  `vc.bisectMark` y `vc.bisectReset`. DTOs `BisectCommitDto`, `BisectLogEntryDto` y `BisectVerdictDto`.
- Dominio puro en `arka-core` (`version_control::domain::bisect`): parser del log, rango pendiente y estimación.
  Puerto `BisectGateway` y adaptador `GitBisect` (`arka-infra`) con salidas crudas.
- Decisión de UI: no se añade una pestaña nueva; el bisect es un estado transitorio del repositorio como un merge o
  un rebase, así que vive en un panel persistente sobre las pestañas (no se pierde al cambiar de vista) y se lanza
  desde el Historial, donde se eligen los commits.

```gherkin
Escenario: Encontrar el commit culpable
  Dado un repositorio cuyo fallo apareció en un commit intermedio
  Cuando empiezo un bisect con un commit bueno conocido y HEAD como malo
  Y marco cada candidato como bueno o malo según la prueba
  Entonces Arka muestra el primer commit malo con sus acciones

Escenario: El bueno no es ancestro del malo
  Dado dos commits donde el "bueno" no es ancestro del "malo"
  Cuando los elijo en el wizard
  Entonces veo "El commit bueno debe ser un ancestro del malo" y no puedo empezar

Escenario: Saltar un commit
  Dado un bisect en curso
  Cuando pulso "Saltar"
  Entonces el commit no cuenta como bueno ni malo y el rango pendiente se reduce

Escenario: Reabrir con un bisect a medias
  Dado un bisect en curso
  Cuando cierro y vuelvo a abrir Arka
  Entonces el panel del bisect aparece con el candidato actual y puedo continuar o abortar

Escenario: Abortar
  Dado un bisect en curso
  Cuando pulso "Abortar bisect" y confirmo
  Entonces vuelvo a mi rama y el repositorio queda como antes de empezar
```

## F-36 · Exportar e importar parches — P2

**Historia**: Como usuario quiero mover cambios entre repositorios o compartirlos por correo o archivo sin publicar una
rama: exportar commits como parches e importarlos con vista previa y confirmación (#210). Relacionada con F-06
(integración) y F-07 (conflictos).

**Alcance de esta entrega (MVP)**: F-36.1 a F-36.5. **Aplazado**: incluir o no el cuerpo completo y los binarios al
exportar (siempre se exporta todo, como `git format-patch`), progreso por parche de `git am`, `git apply --3way` y
`--reject`, decodificación de cabeceras en Base64 (`=?UTF-8?b?…?=`) y comando de la paleta (F-53). Fuera de alcance:
aplicar parches de forma masiva sin revisión, listas de correo y `git send-email`.

### F-36.1 Exportar como parche
- Entrada: **«Exportar como parche…»** en el menú contextual de un commit del Historial.
- Wizard de 3 pasos: **Qué exportar** → **Destino** → **Confirmar**.
  - Qué: **este commit** (`git format-patch -1 <hash>`), **un rango** (`desde..hasta`, «desde» excluido; «hasta» es el
    commit elegido y se puede cambiar) o **una rama** (`base..rama`, con la rama local del commit propuesta y `main`
    como base). Vista previa con los commits que se exportarán (`vc.patchExportPreview`: hash, asunto, autor y
    archivos con `+/−`; como mucho 500). Sin commits no se puede seguir.
  - Destino: **un solo `.patch`** (`git format-patch --stdout`, nombre opcional; si falta, se deduce del asunto del
    primer commit como hace git) o **serie numerada** (`git format-patch -o <carpeta>`: `0001-….patch`,
    `0002-….patch`). La carpeta se elige con el diálogo nativo (`shell.pickDirectory`); sin carpeta no se puede seguir.
  - Confirmar: resumen (commits, formato y carpeta) y comando equivalente. Exportar no cambia el repositorio.
- El `.patch` único **nunca sobrescribe** un archivo existente (`patch.file-exists`) y se rechaza si algún cambio no está
  en UTF-8 (`git.not-utf8`): la serie numerada, que escribe git, sí conserva los bytes.
- Validación (`arka-core`): refs no vacías, sin espacios ni aspecto de opción o rango (`patch.invalid-ref`); carpeta
  absoluta (`patch.invalid-dir`); nombre sin `/`, `\`, `..` ni `.`/`-` inicial (`patch.invalid-name`), con extensión
  `.patch` añadida si falta; rango vacío → `patch.empty-range`.

### F-36.2 Importar: origen y vista previa
- Entrada: **«Aplicar parche…»** en el menú **Integrar** del repositorio (junto a merge, rebase y reset).
- Paso **Origen**: **archivos** (uno o varios `.patch`, `.mbox`, `.diff` o `.eml` elegidos con el diálogo nativo
  `shell.pickPatchFiles`; se pueden quitar de la lista) o **pegar** (área de texto y botón «Pegar del portapapeles»;
  si el portapapeles no se puede leer se pide pegar con Ctrl+V).
- Paso **Revisar** (`vc.previewPatch`, no toca el repositorio): commits del buzón (asunto sin `[PATCH n/m]`, autor,
  correo y fecha; cabeceras RFC 2047 en Q decodificadas), archivos con `+/−` o «binario», y el resultado de
  `git apply --check` (el parche va por stdin): «se aplica sin conflictos» o «puede haber conflictos en: …» con los
  archivos señalados y la salida de git desplegable.
- **El texto pegado se valida antes de habilitar «Aplicar»**: sin ningún diff → `patch.not-a-patch`; más de 20 MiB →
  `patch.too-large`; archivos con otra extensión o rutas relativas → `patch.invalid-file`; archivo que no está en UTF-8 →
  `patch.not-utf8`.

### F-36.3 Aplicar
- Modos:
  - **Crear commits (`git am --3way`)**: conserva autor, fecha y mensaje; el committer es la identidad local. Solo si
    el parche trae cabeceras `From:`/`Subject:` (si no, `patch.not-a-mailbox`). Se ofrece aunque haya conflictos
    posibles: se resuelven con el editor de F-07.
  - **Solo árbol de trabajo (`git apply`)**: deja los cambios sin commit; todo o nada, por eso solo se ofrece si la
    comprobación pasa.
- Por defecto `git am` si es un buzón y `git apply` si es un diff sin cabeceras.
- Paso **Confirmar**: modo, commits, archivos y `+/−`, comando equivalente y aviso de lo que cambia. Nunca se aplica
  sin pasar por este resumen.

### F-36.4 `git am` en curso
- Un conflicto deja la operación en curso (`rebase-apply/applying` → `RepoOperation::Am`, «am» en el estado); el
  wizard avisa y abre **Cambios**, donde el banner de operación (F-06/F-07.1) ofrece **Continuar** (`git am
  --continue`), **Abortar** (`git am --abort`) y **Saltar** (`git am --skip`) y los archivos en conflicto se resuelven
  con el editor de F-07. Si al saltar el siguiente parche vuelve a chocar, la operación sigue en curso.

### F-36.5 Contrato y arquitectura
- Queries `vc.patchExportPreview` (`{ repo, range }` → `PatchCommitDto[]`) y `vc.previewPatch` (`{ repo, source }` →
  `PatchPreviewDto`); commands `vc.exportPatches` (`{ repo, range, outDir, singleFile, fileName? }` →
  `PatchExportDto { files, commits }`) y `vc.applyPatch` (`{ repo, source, mode }` → `OperationOutcomeDto`).
  `PatchRangeDto` = `commit { rev }` | `range { from, to }`; `PatchSourceDto` = `files { paths }` | `text { content }`;
  `PatchApplyModeDto` = `am` | `apply`. `shell.pickPatchFiles` lo resuelve la app (diálogo nativo).
- Dominio puro en `arka-core` (`version_control::domain::patches`: rangos, nombres, lectura de mbox y diffs,
  interpretación de `git apply --check`), handlers en `application::patches` con el puerto `PatchFileGateway` y
  adaptador `GitPatches` en `arka-infra` (args en array; el parche siempre por stdin, nunca por shell).
- Lógica pura de los wizards en `arka-ui/src/patches.rs` (tests nativos).

```gherkin
Escenario: Exportar un commit y aplicarlo en otro repositorio
  Dado un commit de "José López" en el repositorio A
  Cuando lo exporto como un solo .patch y lo aplico con git am en el repositorio B
  Entonces B tiene un commit con el mismo asunto y autor "José López"

Escenario: Vista previa antes de aplicar
  Dado dos archivos de una serie numerada
  Cuando los elijo en «Aplicar parche…»
  Entonces veo sus commits, autores y archivos antes de poder aplicar
  Y si git apply --check falla veo los archivos con posibles conflictos

Escenario: Conflicto durante git am
  Dado un parche que choca con un cambio local
  Cuando lo aplico con git am
  Entonces la operación queda en curso con los archivos en conflicto
  Y puedo resolverlos y continuar, saltar el parche o abortar

Escenario: Portapapeles no válido
  Dado un texto pegado sin ningún diff
  Cuando paso a «Revisar»
  Entonces veo el error y «Aplicar» sigue deshabilitado
```

## F-37 · Visor de imágenes y binarios en el diff — P2

**Objetivo**: revisar de forma útil los cambios en imágenes y otros binarios en lugar de «Binary files differ» o de un
volcado ilegible. Relacionado con F-02.3 (detalle de commit), F-04 (Cambios), F-10 (stash) y F-30 (Comparar) (#211).

### F-37.1 Detección
- Un archivo del diff se previsualiza si git lo marca como binario (`Binary files … differ` o `GIT binary patch`; en
  Cambios, `FileDiffDto.binary`), si su extensión es de imagen (`png`, `jpg`/`jpeg`, `gif`, `webp`, `svg`, `avif`;
  el SVG es texto para git y se previsualiza encima de su diff) o si el diff es un puntero de Git LFS.
- El tipo de cada lado lo decide el **contenido**: firma de la cabecera (PNG, JPEG, GIF, WebP, AVIF, `<svg` al
  principio en el SVG), puntero LFS y heurística de git (byte NUL en los primeros 8000 bytes). La extensión solo
  sirve para el MIME de binarios conocidos o cuando no se lee el contenido. Un `.png` que no empieza por la firma PNG
  es un binario desconocido: **nunca** se intenta mostrar un binario desconocido como texto ni como imagen.
- Dimensiones leídas de la cabecera sin dependencias externas: IHDR (PNG), pantalla lógica (GIF), SOFn (JPEG),
  `VP8 `/`VP8L`/`VP8X` (WebP), caja `ispe` (AVIF) y `width`/`height` o `viewBox` (SVG).

### F-37.2 Imágenes
- **Antes / Después** lado a lado (en una columna en pantallas estrechas) sobre un fondo de tablero para distinguir
  la transparencia, con formato, dimensiones (`640 × 480`), tamaño y hash corto de cada lado.
- **Cortinilla** (solo con los dos lados cargados): las dos versiones superpuestas y un control deslizante accesible
  («Posición de la cortinilla», teclado con flechas) que descubre la nueva sobre la anterior.
- **Placeholder** del lado que falta: «No existía: archivo añadido» o «Ya no existe: archivo borrado».
- Se muestran con `<img src="data:<mime>;base64,…">`. El **SVG** también va en `<img>`: nunca se inserta en el DOM,
  así que sus scripts no se ejecutan. La CSP de Tauri ya permite `img-src data:` (no se cambia).
- Si el WebView no sabe decodificar el formato (p. ej. AVIF en un WebView antiguo) se muestra «Este visor no puede
  mostrar el formato» con «Abrir en el visor del sistema».

### F-37.3 Otros binarios
- Tabla con **tamaño** antes/después (y la diferencia, `+1.5 KB`), **hash corto** de cada lado y **tipo MIME**
  (por firma: PDF, ZIP, gzip, WASM, ELF, SQLite, WOFF2; si no, por extensión; si no, `application/octet-stream`),
  y el aviso «Archivo binario: no se muestra su contenido».
- Acción **«Abrir en el visor del sistema»**.

### F-37.4 Límite de tamaño y carga
- Límite de **10 MiB** por lado (`BLOB_PREVIEW_LIMIT`): por encima no se lee el contenido, solo tamaño, tipo y hash,
  con el aviso «El archivo supera el límite de vista previa (10 MB)» y «Abrir en el visor del sistema».
- «Abrir en el visor del sistema» abre el archivo del árbol de trabajo en su sitio; una revisión o el índice se
  copian antes a un temporal (`<hash>-<nombre>` en la carpeta temporal del sistema) y se abren con la aplicación
  predeterminada.
- **Perezoso**: cada visor pide sus lados cuando entra en pantalla (`IntersectionObserver`) y las imágenes llevan
  `loading="lazy"`. La única transición (opacidad de la imagen) solo existe con `prefers-reduced-motion:
  no-preference`.

### F-37.5 Git LFS
- Si un lado es un puntero de Git LFS se muestran sus metadatos (**OID** y **tamaño** del objeto real) en lugar del
  contenido, con la nota de que el contenido está en el almacenamiento LFS. Descargar y previsualizar el objeto LFS
  es parte de #206.

### F-37.6 Dónde
| Pantalla | Antes | Después |
|---|---|---|
| Detalle de commit (Historial) | padre elegido o `<hash>^` | `<hash>` |
| Cambios, sin preparar | índice | árbol de trabajo (disco) |
| Cambios, preparado | `HEAD` | índice |
| Stash | `stash@{n}^1` | `stash@{n}` |
| Comparar (F-30) | merge base (o la base sin ancestro común) | comparada |

### F-37.7 Contrato y arquitectura
- Query `vc.blob` (`VcBlob { repo, path, side }` → `BlobDto`) con `BlobSideDto` = `rev { rev }` | `index` |
  `workTree`. `BlobDto`: `exists`, `size`, `mime`, `kind` (`image`, `binary`, `text`, `lfsPointer`), `format`,
  `width`, `height`, `shortHash`, `data` (base64, solo imágenes dentro del límite), `tooLarge` y `lfs { oid, size }`.
  Un lado que no existe no es un error (`exists: false`). Errores: `blob.invalid-path` (vacía, absoluta, `..`,
  empieza por `-` o con caracteres de control) y `blob.invalid-rev` (vacía, espacios, `:`, `..` o empieza por `-`).
- Comando de aplicación `shell.openBlob` (`OpenBlob { repo, path, side }`) en `src-tauri` con
  `tauri-plugin-opener` desde Rust (la ventana no gana permisos).
- Lógica pura en `arka-core` (`version_control::domain::blob`: detección, dimensiones, LFS, base64, validación) y
  handler `BlobQueryHandler` sobre el puerto `BlobGateway`. El adaptador `GitBlobs` (`arka-infra`) usa
  `git cat-file --batch-check` y `git cat-file blob` (sin filtros: un puntero LFS llega tal cual) con argumentos en
  array y lee el árbol de trabajo del disco (`git hash-object --no-filters` para el hash); se prueba contra
  repositorios temporales.
- En la UI, `binary_diff.rs` (puro, con tests nativos) decide qué archivos de un parche se previsualizan y los lados
  de cada pantalla; el componente `BlobCompare`/`BinaryPreviews` se usa desde `DiffView`, `SelectableDiff` y el
  diálogo del stash.

### Fuera de alcance (F-37, MVP)
- Límite de tamaño **configurable** en Ajustes (ahora fijo en 10 MiB).
- Visor de PDF con páginas, edición o anotación de imágenes y diferencia píxel a píxel.
- Descargar y mostrar el contenido de objetos Git LFS (#206).
- Archivos sin seguimiento guardados en el tercer padre de un stash (`stash@{n}^3`).

```gherkin
Escenario: Imagen modificada
  Dado un commit que cambia logo.png de 48×32 a 64×32
  Cuando abro su diff en el detalle del commit
  Entonces veo las dos versiones con sus dimensiones, tamaño y hash
  Y puedo cambiar a la cortinilla y moverla con el teclado

Escenario: Imagen añadida
  Dado un commit que añade icon.svg
  Cuando abro su diff
  Entonces veo solo la versión nueva dentro de <img> y un placeholder «No existía» en el lado anterior

Escenario: Binario desconocido
  Dado un cambio sin preparar en model.bin
  Cuando lo selecciono en Cambios
  Entonces veo tamaño antes/después, hash corto y tipo MIME
  Y no se muestra su contenido como texto

Escenario: Archivo demasiado grande
  Dado una imagen de 50 MB en un commit
  Cuando abro su diff
  Entonces veo el aviso de límite y «Abrir en el visor del sistema» la abre con la aplicación predeterminada

Escenario: Puntero de Git LFS
  Dado un archivo gestionado con Git LFS
  Cuando abro su diff
  Entonces veo el OID y el tamaño del objeto LFS de cada lado
```

## F-38 · Archivar una ref y notas de commit — P2

**Objetivo**: cerrar dos huecos clásicos de los clientes git: exportar una rama, tag o commit como comprimido sin
historial y consultar o escribir notas de commit (`git notes`) sin tocar los commits (#212). Relacionado con F-17
(Mantenimiento) y F-02.3 (detalle de commit).

### F-38.1 Archivar una rama, tag o commit
- Entradas: **«Archivar…»** en el menú contextual (clic derecho) de cada rama local o remota y de cada tag de la barra
  lateral, y **«Archivar este commit…»** en el menú contextual de un commit del Historial.
- Wizard de dos pasos:
  1. **Opciones**: formato **ZIP** o **tar.gz**; **carpeta de destino** elegida con el diálogo nativo
     (`shell.pickDirectory`); **nombre del archivo** (sugerido `<repo>-<ref>.<ext>`, cambia de extensión al cambiar
     de formato y se le añade si falta); **carpeta raíz** opcional dentro del comprimido (`--prefix=<carpeta>/`) y
     **patrones a excluir**, uno por línea, que se pasan como pathspec `:(exclude)<patrón>`.
  2. **Resumen** con origen, formato, ruta final, prefijo, exclusiones y el comando equivalente, y confirmación.
- Al terminar muestra la ruta y el **tamaño resultante** con «Mostrar en la carpeta».
- El comprimido **nunca incluye `.git` ni el historial** (`git archive` exporta solo el árbol del commit) y no modifica
  el repositorio.
- Si el archivo ya existe no se pisa (`archive.exists`): el resumen ofrece «Sobrescribir el archivo existente».
- `git archive` escribe en un temporal oculto junto al destino y se renombra al terminar: un fallo no deja un
  comprimido a medias ni estropea el anterior.
- Validación (pura, `version_control::domain::archive`): ref no vacía, sin espacios, sin `..` ni aspecto de opción
  (`archive.invalid-ref`); carpeta de destino absoluta (`archive.invalid-directory`); nombre sin barras ni `-` inicial
  (`archive.invalid-name`); prefijo relativo sin `..` (`archive.invalid-prefix`); exclusiones relativas, sin `..` ni
  pathspec mágica propia (`archive.invalid-exclude`), como mucho 64. Ref inexistente: `archive.unknown-ref`.

### F-38.2 Nota en el detalle del commit
- El detalle del commit del Historial tiene una sección **«Nota»** con el indicador «Con nota» y el contenido de la
  nota de `refs/notes/commits` (`git notes --ref=refs/notes/commits show`), o «Este commit no tiene nota».

### F-38.3 Añadir, editar y eliminar una nota
- **Añadir nota / Editar nota**: wizard *Escribir → Confirmar* con vista previa, el comando equivalente y los avisos
  «la nota no crea un commit nuevo ni cambia el hash» y «las notas no se suben con el push normal». Se guarda con
  `git notes add -f -F - <hash>` y el texto por **stdin** (nunca por un shell). La nota no puede estar vacía
  (`notes.empty`) ni superar 64 KB (`notes.too-long`).
- **Eliminar nota**: wizard de confirmación con la nota que se borra (`git notes remove --ignore-missing <hash>`);
  queda en el historial de `refs/notes/commits`.
- Añadir o editar una nota no crea commits en la rama y queda reflejado en el historial de `refs/notes/commits`.

### F-38.4 Pestaña «Notas»
- Nueva pestaña **Notas** del repositorio con los commits que tienen nota (como mucho 1000), del más reciente al más
  antiguo: hash (clic → detalle del commit en el Historial), asunto, primera línea de la nota, autor y fecha.
- **Búsqueda** en el texto de la nota, el asunto, el autor o por prefijo del hash, con el recuento «N de M».
- Editar y eliminar desde cada fila con los wizards de F-38.3. Estado vacío si ningún commit tiene notas.

### F-38.5 Publicar notas
- Aviso permanente en la pestaña: **las notas no se suben con el push normal**. Botón **«Publicar notas»**
  (deshabilitado sin remotos) que abre un wizard *Resumen → Confirmar*: elige el remoto (por defecto `origin`),
  muestra `git push <remoto> 'refs/notes/*:refs/notes/*'` y avisa de que git rechazará el envío si el remoto tiene
  otras notas. Es una operación separada del push de ramas.

### F-38.6 Contrato y arquitectura
- Command `vc.archive` (`ArchiveRef { repo, reference, format: zip|tar-gz, prefix, directory, fileName, excludes,
  overwrite }` → `ArchiveResultDto { path, sizeBytes }`).
- Query `vc.notes.show` (`VcCommitNote { repo, hash }` → `Option<String>`), commands `vc.notes.set`
  (`SetCommitNote { repo, hash, text }`) y `vc.notes.remove` (`RemoveCommitNote { repo, hash }`), query
  `vc.notes.list` (`VcNotes { repo }` → `Vec<CommitNoteDto>`) y command `vc.notes.push`
  (`PushNotes { repo, remote }`, remoto validado con `RemoteName`).
- Puertos `ArchiveGateway` y `NotesGateway`; adaptadores `GitArchive` y `GitNotes` en `arka-infra` (args en array,
  `--ref=refs/notes/commits` explícito, `git log --no-walk --stdin --notes` para el listado) con tests de integración
  contra repositorios temporales (`crates/arka-infra/tests/archive_notes.rs`).
- **MVP implementado**: F-38.1–F-38.6. **Diferido**: progreso en vivo del archivado (se muestra ocupado), autor y
  fecha de la propia nota (se muestran los del commit), elegir otros namespaces de notas, traer notas del remoto
  (`fetch refs/notes/*`), indicador de notas en las filas del grafo y archivar el repositorio completo con historial.

```gherkin
Escenario: Archivar main
  Dado un repositorio con la rama main
  Cuando elijo «Archivar…» en main, una carpeta y el formato ZIP, y confirmo
  Entonces se crea el comprimido con el árbol de main y sin la carpeta .git
  Y veo su tamaño y «Mostrar en la carpeta»

Escenario: Excluir patrones
  Dado un repositorio con target/ y archivos *.log versionados
  Cuando archivo con las exclusiones "target/" y "*.log"
  Entonces el comprimido no contiene target/ ni archivos .log

Escenario: Editar una nota
  Dado un commit con la nota "Revisado"
  Cuando edito la nota a "Desplegado" y confirmo
  Entonces el detalle muestra "Desplegado" y el hash del commit no cambia

Escenario: Publicar notas
  Dado un repositorio con notas locales y el remoto origin
  Cuando pulso «Publicar notas» y confirmo
  Entonces se ejecuta git push origin 'refs/notes/*:refs/notes/*', separado del push de ramas
```

## F-39 · Configuración de git y herramientas externas de diff/merge — P2

**Historia**: Como usuario quiero consultar y cambiar la configuración de git (`pull.rebase`, `core.autocrlf`, mi editor,
mis herramientas de diff y merge…) sin abrir la terminal, y abrir un diff o un conflicto en la herramienta externa que
ya uso. Relacionada con F-14 (Ajustes), F-03 (diff), F-06 (conflictos) y F-23 (credenciales). Issue #209.

**Alcance MVP implementado**: F-39.1–F-39.7. **Diferido**: pestaña de configuración del sistema (`--system`) y de
worktree (`--worktree`) como ámbitos editables, edición de claves multivalor (`--add` / `--replace-all`), abrir el
`.gitconfig` en el editor externo, avisos de conflicto global/sistema, registro de los cambios en el historial de
deshacer y botón «Abrir en herramienta externa» en la vista Comparar (F-30) y en Revisión (F-33).

### F-39.1 Listado por ámbito (Ajustes → Configuración de git)
- Pestañas **Global** y **Local** (`role="tablist"`, flechas ←/→, Inicio/Fin). Local solo se habilita con un
  repositorio abierto (el activo o, si no hay, el primero abierto) y muestra el nombre de su carpeta.
- Cada entrada se lee con `git config --global|--local --list --show-origin -z` y muestra **clave**, **valor** y
  **archivo de origen**. El formato `-z` (`origen NUL clave LF valor NUL`) se interpreta con una función pura de
  `arka-core` (`parse_config_list`) que admite valores multilínea y claves sin valor.
- Búsqueda por clave, valor u origen sin distinguir mayúsculas (los valores redactados no se buscan).
- Sin archivo global (`~/.gitconfig` inexistente) la lista está vacía, sin error.

### F-39.2 Editar, añadir y borrar
- **Editar** el valor de una clave existente en línea (Intro guarda, Escape cancela).
- **Añadir** una clave en el ámbito actual con validación de sintaxis en UI y en dominio
  (`sección[.subsección].nombre`: sección alfanumérica o `-`, nombre que empieza por letra; subsección sin saltos de
  línea). Error `git-config.invalid-key`.
- **Eliminar** = wizard de confirmación con clave, ámbito, archivo y el comando `git config --<ámbito> --unset-all
  <clave>` (borra todas las apariciones de la clave en ese ámbito; si ya no existe, no es error).
- Escrituras siempre con `git config --global|--local <clave> <valor>` en un array de argumentos: **nunca** se editan
  los archivos `.gitconfig` directamente. Ámbito local sin repositorio → `git-config.no-repo`.
- Los comandos quedan en la auditoría (F-15) con el valor de una clave sensible sustituido por `[REDACTED]` y sin la
  salida de las lecturas (`--list`, `--get*`).

### F-39.3 Atajos
- Controles dedicados en el ámbito de la pestaña activa: `core.autocrlf` (true/false/input), `core.editor` y
  `core.pager` (texto), `pull.rebase` (false/true/merges/interactive), `fetch.prune` (true/false), `diff.tool` y
  `merge.tool` (herramientas detectadas, F-39.5). Cada atajo muestra el valor efectivo y su ámbito.

### F-39.4 Valores efectivos y conflictos
- Valor efectivo de cada clave = la última aparición leída por git (sistema → global → local).
- Una entrada que no es la efectiva (aparece de nuevo más abajo o la anula la local) se marca «Anulada».
- Si global y local definen la misma clave con valores distintos se muestra un aviso con ambos valores (gana local).

### F-39.5 Herramientas externas
- `git difftool --tool-help` y `git mergetool --tool-help` se interpretan con una función pura (`parse_tool_help`):
  instaladas, válidas pero no disponibles y definidas por el usuario (`difftool.<nombre>.cmd`).
- Elegir la preferida en los atajos escribe `diff.tool` / `merge.tool` (el nombre se valida: nunca empieza por `-`).
- Si no hay ninguna instalada se muestra un aviso con alternativas.

### F-39.6 «Abrir en herramienta externa»
- En el diff de un archivo de **Cambios** (preparado o no), en el diff de un archivo del **detalle de commit** (contra
  el padre elegido o el primer padre; el commit raíz se compara con el árbol vacío) y en un **archivo en conflicto**
  («Resolver en herramienta externa»).
- Lanza `git difftool --no-prompt -t <tool> [--cached | <desde> <hasta>] -- <ruta>` o
  `git mergetool --no-prompt -t <tool> -- <ruta>` como **proceso aparte** (sin shell, argumentos en array, sin
  esperar a que termine) y queda en la auditoría.
- `difftool` usa `diff.tool` y, si no existe, `merge.tool` (como git). Fallback con mensaje si no hay herramienta
  configurada (`external-tool.not-configured`) o no está instalada (`external-tool.not-found`).

### F-39.7 Secretos
- Una clave es sensible si contiene `token`, `password` o `secret`, empieza por `credential.` o es
  `http.*.extraheader`; un valor es sensible si contiene una URL con credenciales (`https://usuario:token@…`).
- Los valores sensibles se **redactan en el backend** (`••••••`; en URLs solo la parte `usuario:clave@`): nunca viajan
  en claro a la UI. Editarlos exige escribir un valor nuevo (campo de contraseña vacío).
- `credential.helper` (y `credential.<url>.helper`) y las claves con credenciales en la propia clave son de **solo
  lectura** (`git-config.read-only`).
- `SetGitConfig` nunca muestra el valor en `Debug`.

### F-39.8 Contrato y arquitectura
- Mensajes `gitConfig.list`, `gitConfig.externalTools` (Query) y `gitConfig.set`, `gitConfig.unset`,
  `gitConfig.openDiffTool`, `gitConfig.openMergeTool` (Command).
- Dominio puro en `arka-core::settings::domain::git_config`; handlers en `settings::application::git_config` sobre
  el puerto `GitConfigGateway`; adaptador `GitConfigCli` en `arka-infra` (los procesos aparte con
  `GitRunner::spawn_detached`). Tests de integración con `HOME` y `GIT_CONFIG_GLOBAL` temporales.

```gherkin
Escenario: Cambiar pull.rebase sin reiniciar
  Dado que estoy en Ajustes → Configuración de git con un repositorio abierto
  Cuando elijo "true" en el atajo pull.rebase de la pestaña Local
  Entonces se ejecuta git config --local pull.rebase true
  Y el valor efectivo pasa a "true (Local)"

Escenario: Valor sensible
  Dado que la configuración global tiene gitlab.token
  Cuando abro la pestaña Global
  Entonces veo el valor redactado y ningún secreto llega a la interfaz
  Y para editarlo tengo que escribir un valor nuevo

Escenario: Herramienta externa no disponible
  Dado que no hay diff.tool ni merge.tool configurados
  Cuando pulso "Abrir en herramienta externa" en un diff
  Entonces veo un aviso que me lleva a Ajustes → Configuración de git
```

## F-40 · Sparse checkout y clonado parcial para monorepos — P2

Issue #207. Hacer usable Arka con monorepos grandes: clonar solo lo necesario, trabajar con un subconjunto de
carpetas y cambiarlo sin reclonar. Solo se gestionan **patrones cono** (carpetas): cada carpeta incluye todo su
contenido y los archivos sueltos de sus carpetas padre; los archivos de la raíz siempre están presentes.

### F-40.1 Clonar con filtro parcial y sparse (wizard de F-01.4) — implementado
- En «Opciones avanzadas» del paso **Destino**: clonado parcial **Completo** / `--filter=blob:none` /
  `--filter=tree:0` y casilla **Sparse checkout** con la lista de carpetas (una por línea o separadas por comas).
- El paso de destino resume el modo elegido (filtro y carpetas) y la vista previa del comando:
  `git clone --filter=… --sparse -- <url> <ruta> && git sparse-checkout set --cone -- <carpetas>`.
- `CloneRepository` añade `filter` (`blob-none` | `tree-zero`) y `sparse` (`null` = sin sparse; `[]` = solo la
  raíz). Las carpetas se validan antes de clonar (`sparse.invalid-path`): relativas, sin `.`/`..`, sin comodines,
  negaciones ni `#`, sin empezar por `-`; se normalizan (`apps/web/` → `apps/web`) y se deduplican.
- Tras `git clone --sparse`, `git sparse-checkout set --cone -- <carpetas>` con el mismo progreso y cancelación.

### F-40.2 Modo del worktree — implementado
- `vc.sparse` (Query) devuelve el modo (`full`, `partial`, `sparse`, `partial-sparse`), `core.sparseCheckout`,
  `core.sparseCheckoutCone`, el primer `remote.<r>.partialclonefilter`, las carpetas (`git sparse-checkout list`) y
  las carpetas de primer nivel de `HEAD`.
- Tarjeta **«Rutas del worktree»** al final del panel **Salud** (a todo el ancho) con el modo y el filtro, las
  carpetas incluidas y qué carpetas de primer nivel están en disco o fuera.
- La **barra de estado** muestra el modo del worktree activo cuando no es completo.

### F-40.3 Añadir y quitar rutas — implementado
- **Añadir** (`vc.sparse.add`, `git sparse-checkout add`): no quita nada ni toca los cambios locales; se aplica sin
  wizard. Exige sparse activo (`sparse.not-enabled`).
- **Quitar** (`vc.sparse.set` con el resto, `git sparse-checkout set --cone`): wizard con la vista previa
  (`vc.sparse.preview`) de las carpetas de primer nivel que **aparecen** o **desaparecen** y de los archivos con
  cambios sin commit (incluidos los sin seguimiento) que quedarían fuera.
- Si hay cambios fuera, el wizard exige marcar «Entiendo…» y el handler rechaza la orden sin `confirmed`
  (`sparse.dirty-paths`). git los deja en disco: nunca se pierden.
- Un sparse con patrones no cono se muestra con un aviso y solo se puede desactivar (`sparse.non-cone`).

### F-40.4 Activar y desactivar — implementado
- **Activar** (`vc.sparse.setEnabled { enabled: true }`): equivale a `git sparse-checkout init --cone` pero con
  `git sparse-checkout set --cone` vacío, para no recuperar patrones de una sesión anterior; deja solo la raíz. Wizard
  con vista previa y la misma confirmación si hay cambios fuera de la raíz.
- **Desactivar** (`git sparse-checkout disable`): wizard con las carpetas que vuelven; no necesita confirmación
  porque no deja nada fuera. En un clonado parcial git descarga los contenidos que falten.

### F-40.5 Indexador de Memoria (F-21) — comprobado
- El indexador recorre el working tree del disco (`MemoryRepoSource::list_files`), así que las rutas fuera del
  sparse set no existen y no se indexan. Lo cubre un test de integración con un clon sparse.

### Diferido (fuera del MVP)
- «Materializar» bajo demanda un archivo o carpeta fuera del conjunto.
- Estimación de tamaño antes de clonar.
- Patrones no cono y edición manual de `info/sparse-checkout`; sparse index.
- Avisar al cambiar de worktree o hacer checkout si una operación requiere ampliar rutas.
- Submódulos sparse (se apoya en F-26).

```gherkin
Escenario: Clonar un monorepo con sparse checkout
  Dado un remoto que permite filtros
  Cuando clono con "--filter=blob:none" y las carpetas "apps/web" y "libs"
  Entonces solo esas carpetas y los archivos de la raíz están en disco
  Y el modo del worktree es "Parcial + sparse"

Escenario: Añadir una ruta
  Dado un worktree sparse con cambios locales en "apps/web"
  Cuando añado "docs"
  Entonces "docs" aparece en disco y los cambios locales siguen intactos

Escenario: Quitar una ruta con cambios sin commit
  Dado un worktree sparse con cambios sin commit en "libs"
  Cuando quito "libs"
  Entonces veo que "libs" desaparece y la lista de archivos con cambios
  Y no se aplica hasta que confirme explícitamente

Escenario: Desactivar sparse checkout
  Dado un worktree sparse
  Cuando lo desactivo
  Entonces todas las carpetas vuelven al disco
```

## F-41 · Mejoras de código con IA y estimación de código generado por IA — P2

Issue #192. Pide a la IA mejoras concretas y accionables de un commit, una PR, una rama o una comparación, y estima
qué bloques parecen generados por una IA para revisarlos con más cuidado. Reutiliza la revisión de F-33 (borradores,
rangos con merge base), el proveedor activo de F-12 (`Completion`, clave en el llavero) y la memoria de F-21/F-22 como
contexto. Nunca se aplica ni se publica nada sin confirmación.

### F-41.1 Puntos de entrada y objetivo
- **Historial**: «Analizar mejoras con IA…» en el menú contextual de un commit (`ImprovementTargetDto::Commit`; el diff
  es `git show --format= -M <hash>`, también para el commit raíz).
- **Revisión** (F-33): botón «Mejoras con IA» junto a «Revisar con IA», sobre la PR o rama abierta
  (`ImprovementTargetDto::Range`, diff desde el merge base como en F-33.1).
- **Comparar** (F-30): botón «Mejoras con IA» en la barra de acciones (base…comparada; deshabilitado si son idénticas).
- Una ref que no existe en local devuelve `review.unknown-ref` con la indicación de hacer fetch.

### F-41.2 Estimación y presupuesto antes de enviar
- Query `review.improvements.plan` → `ImprovementsPlanDto`: archivos y líneas cambiadas que se envían, caracteres y
  **tokens aproximados** (~4 caracteres por token), **proveedor y modelo** activos, archivos omitidos, archivos
  recortados y si se adjunta memoria. No llama al modelo; sin proveedor responde `ai.not-configured` sin leer el repo.
- **Política de secretos**: nunca se envían archivos que bloquea `SecretsPolicy::is_denied_path` (la misma de
  `read_file` del agente y del índice F-21.30: `.env*`, claves, credenciales…), ni lockfiles ni binarios; el resto del
  diff pasa por `SecretsPolicy::scrub`. Se listan como «No se envían».
- **Presupuesto**: 48 000 caracteres de diff numerado (`R<n>`/`L<n>`) repartidos por archivo (mínimo 1 500); un
  archivo que no cabe se corta por líneas completas con el marcador `[… N more lines of this file were NOT analyzed
  (budget)]` y los que no caben se listan como «Recortados por presupuesto», también en el prompt.
- **Contexto** (máx. 10 000 caracteres, redactado): el primero de `CLAUDE.md`, `AGENTS.md` o `CONTRIBUTING.md` y, si hay
  memoria indexada, el repo map y extractos de convenciones, consumidores y tests de los archivos cambiados.
- El usuario confirma con «Analizar (≈ N tokens)»; hasta entonces no se envía nada.

### F-41.3 Hallazgos
- Query `review.improvements.analyze` (`AnalyzeImprovements { repo, target, detectAi }`) → `ImprovementsReportDto`.
  Se emite en streaming y se cancela con el flag de cancelación existente (`ai.cancelled`).
- El prompt pide **JSON estricto**: `{"findings":[{category, severity, path, startLine, endLine, message, basis,
  suggestedDiff?}]}` con categorías *simplification, readability, performance, errors, security, tests,
  architecture*, severidad *important/minor/nit* y `basis` *evidence* (visible en el diff o el contexto) o
  *inference*. Si no hay nada relevante, `{"findings":[]}`.
- **Parser tolerante** (puro): acepta texto alrededor, bloques ```` ``` ````, arrays sueltos, saltos de línea literales
  en cadenas, sinónimos de categoría y severidad y ubicaciones `ruta:12-15`; descarta categorías desconocidas, rutas
  fuera del cambio, líneas 0, mensajes vacíos y duplicados; ordena por severidad (máx. 40). De un JSON cortado se
  aprovechan los hallazgos que llegaron enteros (nunca se inventan) y el informe se marca `incomplete`: la UI avisa de
  que pueden faltar, en vez de decir que no hay mejoras.
- UI: resumen «N mejoras en M archivos», grupos por severidad, filtros por severidad (con recuento) y categoría, e
  insignias de categoría y evidencia/inferencia. Sin hallazgos se dice explícitamente.
- Acciones por hallazgo: **Copiar** (Markdown), **Descartar**, **A borrador** (solo PR/rama: `review.saveDraft` de
  F-33 en `startLine`, lado derecho, sobre el head analizado) y **Aplicar diff…** (F-41.4).

### F-41.4 Aplicar un diff sugerido
- El diff sugerido se normaliza (sin vallas, cabeceras `--- a/` `+++ b/` si faltan, líneas de contexto vacías) y solo se
  acepta si toca archivos del cambio y contiene cambios.
- **Wizard** *Vista previa → Resumen*: muestra el diff, ejecuta `review.patch.check` (`git apply --check --recount -`
  con el diff por stdin) y solo deja continuar si encaja; el resumen indica los archivos, que no se hace commit ni se
  toca el índice y cómo deshacerlo. «Aplicar al working tree» ejecuta `review.patch.apply`, que vuelve a comprobar
  (`review.patch-conflict` si ya no encaja) y aplica con `git apply --recount -`.
- Validación: diff unificado no vacío, máx. 200 KB, rutas relativas seguras (`review.invalid-patch`).

### F-41.5 Código probablemente generado por IA (heurística)
- Opción «Estimar código probablemente generado por IA» (activada por defecto) en la estimación. Desactivada, no se
  pide al modelo ni se calcula ni se muestra.
- **Metadatos**: trailers y marcas de herramientas de IA en los mensajes de los commits analizados
  (`Co-Authored-By: Claude…`, «Generated with…», Copilot, Cursor…) marcan cada archivo como «IA probable (metadatos)»
  con confianza **alta**.
- **Juicio del modelo**: `aiLikelihood` por archivo o bloque con sus señales; nunca pasa de **media** sin metadatos y
  se descarta si no da señales.
- Se muestra como insignia discreta («IA posible», «IA probable») con las señales en el título, una sección
  plegable con todas las estimaciones, el filtro «Revisar con más cuidado» y el aviso visible de que es una estimación
  heurística, no una prueba ni un juicio sobre quién escribió el código.

### F-41.6 Coste, seguridad y contrato
- Las claves siguen solo en el llavero; sin proveedor no se lee el repositorio. Si tras la política de secretos no
  queda nada, no se llama al modelo.
- Mensajes: queries `review.improvements.plan`, `review.improvements.analyze`, `review.patch.check`
  (→ `SuggestedPatchCheckDto { ok, files, message? }`) y command `review.patch.apply`.
- Puertos: `ReviewGitReader` gana `commit_diff` y `commit_messages`; nuevo `SuggestedPatchGateway` (`check`, `apply`),
  implementados por `GitReview` con args en array y tests contra repos temporales
  (`crates/arka-infra/tests/improvements.rs`).
- **MVP implementado**: F-41.1–F-41.6. **Diferido**: análisis de una selección o un archivo dentro del diff, historial y
  caché de análisis en `DocumentStore`, configuración de reglas por repositorio, activar/desactivar la detección de IA
  en Ajustes (hoy es por análisis), exportar a Markdown todo el informe y porcentaje de líneas probablemente IA.

```gherkin
Escenario: Analizar un commit
  Dado un commit del Historial y un proveedor de IA configurado
  Cuando elijo «Analizar mejoras con IA…», reviso la estimación y pulso «Analizar»
  Entonces veo hallazgos agrupados por severidad con ubicación, explicación y diff sugerido
  Y si no hay nada relevante se indica explícitamente

Escenario: Aplicar un diff sugerido
  Dado un hallazgo con diff sugerido
  Cuando pulso «Aplicar diff…», la comprobación pasa y confirmo
  Entonces solo cambia el working tree: no hay commit ni cambios en el índice

Escenario: Trailer de IA
  Dado un commit con el trailer «Co-Authored-By: Claude»
  Cuando lo analizo con la estimación activada
  Entonces sus archivos aparecen como «IA probable (metadatos)» con confianza alta
  Y un commit sin señales no muestra marcas de confianza alta

Escenario: Secretos
  Dado un cambio que incluye .env
  Cuando veo la estimación
  Entonces .env aparece en «No se envían» y su contenido no llega al proveedor
```

## F-42 · Seguir en segundo plano y restaurar el estado — P2

Issue #258. Relacionado con F-08.1 (fetch automático), F-18 (terminal), F-19.5, F-21.3 (indexación) y F-28
(notificaciones). Al cerrar la ventana, Arka puede seguir trabajando en segundo plano; al volver, se ve como se dejó.

### F-42.1 Ajuste «Al cerrar la ventana»
- Ajustes → General: «Seguir en segundo plano» (por defecto) o «Salir». Se guarda en `AppSettingsDto.closeBehavior`
  (`background` | `quit`) con `settings.update`; los ajustes antiguos sin el campo leen `background`.
- La primera vez que la ventana se oculta, una notificación del sistema explica que Arka sigue en la bandeja (se
  recuerda con un marcador en la carpeta de datos).

### F-42.2 Bandeja del sistema
- Icono (el de la app) con «Abrir Arka», una línea de estado «N tareas en curso» (streams activos) y «Salir». Clic
  izquierdo o «Abrir Arka» muestran y enfocan la ventana.
- Linux: hay bandeja si está la librería de AppIndicator (`libayatana-appindicator3` / `libappindicator3`) y un host
  StatusNotifier en el bus de sesión. Sin ella, «segundo plano» cae a «salir»; la UI avisa una vez (toast) y el ajuste
  lo explica. `ARKA_NO_TRAY=1` fuerza ese modo.

### F-42.3 Cerrar, salir y confirmación
Decisión pura `decide_close(trigger, ajuste, bandeja, operaciones en curso)` (`arka-core::settings::domain`):

| Disparador | Ajuste / bandeja | Sin trabajo | Con trabajo en curso |
|---|---|---|---|
| Botón cerrar | segundo plano + bandeja | Ocultar | Ocultar |
| Botón cerrar | salir, o sin bandeja | Salir | Confirmar |
| «Salir» (bandeja, Cmd/Ctrl+Q, menú de macOS) | cualquiera | Salir | Confirmar |

- «Trabajo en curso» = streams con cancelación abiertos (push, clone, indexación, IA…) y commands sin streaming
  (commit, merge, rebase…). Las queries no cuentan. La línea de la bandeja (F-42.2) solo cuenta los streams.
- Confirmar = la ventana se muestra con el diálogo «¿Salir de Arka?» («Seguir en Arka» / «Salir igualmente»).
- En macOS, «Salir de Arka Git» del menú de la app es una entrada propia: la estándar termina el proceso sin poder
  confirmar. «Salir» desde el Dock y el cierre de sesión siguen sin preguntar (límite de Tauri/tao).
- Las ventanas del asistente (`assistant-*`) se cierran como siempre. Salir desde la ventana principal termina la app
  aunque haya alguna abierta.

### F-42.4 Lo que sigue en segundo plano
- Ocultar no es cerrar: el WASM, los PTY de las terminales y las tareas siguen vivos; solo `RunEvent::Exit` cierra
  las terminales. La ventana desactiva el throttling del webview (`backgroundThrottling: disabled`).
- El fetch automático no se pausa con la ventana oculta en la bandeja (sí con la ventana minimizada, como hasta
  ahora). Las notificaciones del sistema (F-28) se envían porque oculta nunca cuenta como «delante».

### F-42.5 Una sola instancia y restaurar el estado
- `tauri-plugin-single-instance`: abrir Arka de nuevo muestra la ventana existente. En macOS, el Dock
  (`RunEvent::Reopen`) también.
- `tauri-plugin-window-state`: posición, tamaño y maximizado de la ventana principal (nunca su visibilidad).
- La UI guarda en `localStorage` (`arka.session`, versionado, pequeño) la pestaña activa y, por repositorio abierto:
  vista, worktree, commit seleccionado, filtros del Historial, panel del asistente y conversación, panel de terminal y
  terminales (carpeta, rama, color; máx. 8). Los anchos de paneles ya se guardaban (#173). Datos ausentes, antiguos,
  corruptos o de una versión futura vuelven al estado por defecto; una pestaña ilegible no afecta a las demás.
- Tras salir del todo y relanzar, las terminales se reabren en la misma carpeta con un shell nuevo y se avisa.

### F-42.6 Scroll del Historial y atajo de salir (#260)
- El desplazamiento vertical del Historial se guarda por repositorio (`historyScroll`, px redondeados; negativo o no
  finito vuelve a 0) y se restaura una vez al montar el Historial con filas tras relanzar.
- `Cmd/Ctrl+Q` («Salir de Arka») está en el registro de atajos F-53, aparece en la ayuda (grupo General) y funciona
  también con el foco en un campo de texto.

### F-42.7 Borrador del asistente (#260)
- El texto sin enviar del asistente vive en el store por repositorio, se guarda (`assistantDraft`, máx. 8000
  caracteres) y vuelve al relanzar. Enviar o empezar una conversación nueva lo vacía.
- Las escrituras del estado de la sesión se agrupan (300 ms) para no escribir en cada tecla o paso de scroll.

### F-42.8 Arrancar con el sistema (#260)
- Ajustes → General: «Arrancar con el sistema», desactivado por defecto (`AppSettingsDto.launchAtLogin`). El command
  `settings.setLaunchAtLogin { enabled }` registra o quita Arka del inicio de sesión del SO
  (`tauri-plugin-autostart`: LaunchAgent en macOS, registro en Windows, `.desktop` en Linux) y solo si funciona guarda
  el ajuste; si falla, el ajuste no cambia y se muestra el error.
- El SO lanza Arka con `--autostart`. La ventana principal nace oculta y se muestra al arrancar salvo
  `starts_hidden(lanzada por el sistema, ajuste activo, bandeja disponible)`: arrancada por el sistema, con el ajuste y
  con bandeja, se queda en la bandeja. Sin bandeja, siempre visible (el ajuste lo explica).

### F-42.9 Idioma de la bandeja (#260)
- Al guardar los ajustes, «Abrir Arka», «Salir» y la línea de tareas de la bandeja, y «Salir de Arka Git» del menú de
  macOS, cambian de idioma al momento, sin reiniciar.

### Alcance implementado y diferido
- Implementado: F-42.1–F-42.9. La bandeja, los eventos reales de ventana, la instancia única y el registro de
  autostart son capa fina en `src-tauri/src/background.rs`; no se pueden probar en Playwright y se prueban sus
  funciones puras y el handler con un puerto falso.
- Diferido: deep links.

```gherkin
Escenario: Cerrar con «seguir en segundo plano»
  Dado el ajuste "Seguir en segundo plano" y bandeja disponible
  Cuando cierro la ventana
  Entonces el proceso sigue, el fetch automático continúa y al reabrir el estado es idéntico

Escenario: Salir con trabajo en curso
  Dado un push en curso
  Cuando elijo "Salir" en la bandeja
  Entonces veo "¿Salir de Arka?" y no se sale hasta que confirmo

Escenario: Una sola instancia
  Dado Arka en segundo plano
  Cuando abro Arka otra vez
  Entonces se muestra la ventana existente

Escenario: Relanzar con «salir»
  Dado el ajuste "Salir" y dos repositorios abiertos con el asistente y una terminal
  Cuando salgo y vuelvo a abrir Arka
  Entonces vuelven las pestañas, las vistas, el asistente, la ventana y la terminal con un shell nuevo

Escenario: Linux sin bandeja
  Dado un escritorio sin StatusNotifier
  Cuando arranco Arka con "Seguir en segundo plano"
  Entonces se avisa una vez y cerrar la ventana sale de la app

Escenario: Arrancar con el sistema
  Dado "Arrancar con el sistema" activado y bandeja disponible
  Cuando inicio sesión en el sistema
  Entonces Arka arranca oculto en la bandeja y el fetch automático funciona

Escenario: Relanzar con un borrador y el Historial desplazado
  Dado un borrador sin enviar en el asistente y el Historial desplazado
  Cuando salgo y vuelvo a abrir Arka
  Entonces vuelven el borrador y la misma posición del Historial
```

## F-43 · Software de terceros — P1

Ajustes → **Software de terceros** muestra las herramientas externas de las que depende Arka, si están instaladas y
cómo instalarlas. Hoy: `git` (obligatoria), `gh` (GitHub) y `engram` (memoria de agentes, F-44).

- Cada herramienta muestra nombre, para qué la usa Arka, si es obligatoria u opcional, estado (instalada o no), versión
  detectada y ruta del binario. La detección busca en `PATH` y en las ubicaciones habituales del sistema (igual que
  `resolve_program`), sin pasar por un shell.
- Para las no instaladas se listan los métodos de instalación del sistema operativo actual (Homebrew, `go install`,
  `winget`, gestor de paquetes…), cada uno con su comando exacto copiable y un enlace a la documentación oficial.
- Un método es **automático** cuando su instalador (p. ej. `brew`, `go` o `winget`) está disponible y no requiere
  privilegios (`sudo`). Solo esos ofrecen el botón «Instalar»; el resto se muestran como instrucciones.
- Instalar es un wizard de confirmación que muestra el comando exacto antes de ejecutarlo. El comando se lanza como
  programa con argumentos en array (nunca a través de un shell) y la salida o el error se muestran al terminar. Después se
  vuelve a detectar el estado.
- Un método que no existe para la herramienta o el sistema, o cuyo instalador ya no está, se rechaza con un error claro.

```gherkin
Escenario: Ver qué falta
  Dado engram no instalado y gh instalado
  Cuando abro Ajustes → Software de terceros
  Entonces veo gh "Instalada" con su versión y engram "No instalada" con sus métodos de instalación

Escenario: Instalar con Homebrew
  Dado macOS con brew disponible y engram no instalado
  Cuando pulso "Instalar" en el método Homebrew de engram y confirmo
  Entonces se ejecuta "brew install gentleman-programming/tap/engram" y engram aparece "Instalada"

Escenario: Solo instrucciones
  Dado Linux sin brew ni go
  Cuando miro engram
  Entonces veo los comandos para copiar y el enlace a la documentación, sin botón "Instalar"
```

## F-44 · Memoria de agentes con Engram — P1

[Engram](https://github.com/Gentleman-Programming/engram) es una memoria persistente para agentes de IA (decisiones,
bugs, descubrimientos…). Arka la integra en dos sitios, sin exigirla: sin Engram todo funciona igual.

### F-44.1 Herramientas → Engram

- El menú «Herramientas» del repositorio incluye **Engram**: una vista con buscador (Enter), selector «Este proyecto /
  Todos los proyectos», botón de refrescar, lista de observaciones (tipo, título y fecha, más recientes primero) y
  detalle de la seleccionada.
- El detalle muestra título, `#id`, tipo, ámbito, `topic_key`, número de revisiones y el contenido, con las secciones
  `**What**`, `**Why**`, `**Where**` y `**Learned**` como bloques «Qué», «Por qué», «Dónde» y «Aprendido»; el resto se
  muestra como Markdown.
- El proyecto se resuelve como lo hace Engram para la carpeta del repositorio (`/project/current?cwd=`). La ruta solo
  se envía a un Engram local; con uno remoto se usa el nombre de la carpeta.
- Arka habla con el servicio HTTP local de Engram (`127.0.0.1:7437`, `ENGRAM_PORT` o `ENGRAM_HTTP_URL`); nunca abre su
  SQLite. Si Engram está instalado pero el servicio no responde, la vista ofrece «Iniciar Engram» (`engram run -d`).
- Sin Engram instalado, la vista explica qué es y enlaza a Ajustes → Software de terceros.
- Un proyecto en el que aún no se ha guardado nada (Engram responde 404 `unknown_project`) se muestra como una lista
  vacía, no como un error. Cualquier otro fallo sí es un error: la causa es legible y la respuesta original de Engram
  queda en «Detalle técnico».
- La vista es de solo lectura: quien escribe en la memoria son los agentes (F-44.2).

### F-44.2 MCP de Arka con la memoria de Engram incluida

- Si Engram está instalado, el servidor MCP de Arka (F-21) expone también las herramientas `mem_*` del perfil `agent`
  de Engram (`mem_save`, `mem_search`, `mem_context`, `mem_session_summary`…), con sus mismos nombres y esquemas. Un
  cliente que configura el MCP de Arka no necesita configurar Engram aparte.
- Las llamadas `mem_*` se reenvían a `engram mcp --tools=agent` (proceso hijo por stdio, sin shell) con el último
  repositorio configurado como directorio de trabajo, para que Engram resuelva el proyecto igual que si lo usara el
  agente directamente.
- Las `instructions` del MCP piden al agente guardar con `mem_save` lo que descubra (decisiones, bugs corregidos,
  patrones, configuración) y consultar `mem_search`/`mem_context` antes de empezar.
- Sin Engram, `tools/list` no cambia y llamar a una herramienta `mem_*` devuelve un error claro (no un fallo del
  servidor). Un fallo o timeout de Engram se devuelve como `isError` sin afectar al resto de herramientas.
- Las herramientas propias de Arka siguen siendo de solo lectura; F-21.25 sigue sin escribir en Engram por su cuenta.
  La única escritura de Arka es la publicación opcional de las notas de commits (F-21.34), que el usuario activa por
  repositorio y que reutiliza el mismo cliente HTTP.

```gherkin
Escenario: Un agente guarda un descubrimiento a través del MCP de Arka
  Dado Engram instalado y un cliente configurado con el MCP de Arka para el repositorio "arka-git"
  Cuando el agente llama a "mem_save" con título y contenido
  Entonces la observación aparece en Herramientas → Engram para el proyecto "arka-git"

Escenario: Sin Engram
  Dado Engram no instalado
  Cuando un cliente pide "tools/list" al MCP de Arka
  Entonces recibe solo las herramientas de Arka

Escenario: Explorar la memoria
  Dado observaciones de Engram en el proyecto del repositorio
  Cuando abro Herramientas → Engram y busco "worktree"
  Entonces veo las coincidencias y al elegir una su detalle con "Qué", "Por qué" y "Dónde"
```
