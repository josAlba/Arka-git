# ADR-0010 · Repositorios remotos por SSH (cliente `ssh` del sistema)

- **Estado**: Aceptado
- **Fecha**: 2026-12-08

## Contexto
F-24 pide trabajar con repositorios que viven en otra máquina: dar de alta conexiones, explorar carpetas remotas,
buscar y clonar repositorios allí y abrir una terminal en ellos. Hay que decidir dónde vive el modelo (contexto DDD),
cómo se habla con el servidor y cómo se gestionan credenciales y claves de host.

## Decisión
1. **Nuevo bounded context `ssh`** (`arka-core/src/ssh`), separado de `workspace`: su agregado es la *conexión*
   (`SshConnection`: host, puerto, usuario, autenticación) y una lista de `SshRepository` (conexión + ruta remota).
   `workspace` sigue modelando repos **locales** (rutas del disco, inspector y git locales); mezclar ambos obligaría a
   que cada query de `workspace` distinguiera local/remoto. La UI muestra los remotos dentro de *Repositorios* con la
   insignia de su conexión, pero el modelo es independiente.
2. **Cliente `ssh` del sistema (OpenSSH) por proceso**, no una librería SSH embebida: reutiliza `~/.ssh/config`,
   ssh-agent, claves, `known_hosts`, ProxyJump, etc. sin reimplementarlos. Se lanza con `tokio::process::Command` y
   argumentos en array (constitución VII), nunca a través de un shell local.
   - Opciones fijas: `-o BatchMode=yes` (nunca pregunta: sin contraseñas que gestionar), `-o ConnectTimeout=10`,
     `-o StrictHostKeyChecking=accept-new`, `-p`, `-l`, `-i … -o IdentitiesOnly=yes` según la conexión, y `--` antes
     del destino.
   - El **comando remoto** es una sola cadena que interpreta el shell del servidor. Toda pieza variable (rutas, URL,
     rama, nombre) se entrecomilla con comillas simples POSIX (`'` → `'\''`); `~` y `~/x` se traducen a `"$HOME"` y
     `"$HOME"/'x'`. Los value objects del dominio (`SshHost`, `SshUser`, `RemotePath`) rechazan antes `-` inicial,
     espacios, saltos de línea y NUL. Las funciones que construyen argumentos y comandos son puras y tienen tests.
3. **Terminal remota sobre el PTY existente** (ADR-0007): `terminal_open_ssh` en `src-tauri` resuelve la conexión
   guardada y lanza `ssh -t … -- destino 'cd <ruta> && exec "$SHELL" -l'` con `PtySession` (ahora admite argumentos).
   Aquí **no** se usa `BatchMode`: es interactiva y `ssh` puede pedir passphrase/contraseña dentro de la terminal; Arka
   no las ve ni las guarda. La UI solo envía el id de la conexión y la ruta, nunca un programa ni argumentos.
4. **Sin secretos en Arka**: ni JSON, ni llavero, ni logs. Si en el futuro se gestionan passphrases irán al llavero
   (`SecretStore`) como las claves de IA.

## Consecuencias
- (+) Compatibilidad total con la configuración SSH del usuario; superficie de código pequeña y testeable sin servidor
  (tests de construcción de argumentos y parsers; uno de integración real queda `#[ignore]`).
- (+) Los adaptadores de git remoto (`ssh host git -C <ruta> …`) siguen el mismo patrón si se amplía el alcance.
- (−) Requiere OpenSSH en el `PATH` (en Windows, el cliente opcional de OpenSSH) y un shell remoto POSIX (sh, bash,
  zsh, también fish para los comandos usados).
- (−) TOFU: la primera conexión acepta la clave del host sin mostrar la huella. Una clave **cambiada** se rechaza
  siempre (`ssh.host-key-changed`). Mostrar/confirmar la huella queda como mejora.
- (−) Cancelar un clonado mata el `ssh` local; sin TTY el `git` remoto puede tardar en enterarse (SIGPIPE al escribir).
- (−) Nombres de archivo con salto de línea no se listan en el explorador (el formato es por líneas).

## Alternativas consideradas
- **Crate SSH embebido (`russh`/`ssh2`)**: más control y sin dependencia externa, pero obliga a reimplementar
  `~/.ssh/config`, agente, `known_hosts` y ProxyJump, y a gestionar credenciales en la app. Descartado para el MVP.
- **Meter los remotos en `workspace`** (recientes con prefijo `ssh://`): rompe snapshots, grupos y escaneo, que
  asumen rutas locales. Descartado.
- **SFTP para el explorador**: requiere subsistema sftp y un cliente aparte; `find`/`pwd` por SSH basta.
