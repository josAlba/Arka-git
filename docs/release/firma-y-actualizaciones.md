# Firma de código y actualizaciones automáticas

Guía para activar la firma de los instaladores (#55) y las actualizaciones automáticas firmadas (#56).
La decisión técnica está en [ADR-0011](../adr/0011-firma-y-actualizaciones.md).

**Sin ningún secreto, todo sigue como antes**: la app de macOS sale con firma ad-hoc, los instaladores de Windows sin
firmar, no se publica `latest.json` y en la app «Buscar actualizaciones» indica «Actualizaciones no configuradas».
Cada bloque de esta guía es independiente: puedes activar solo el updater, solo macOS o solo Windows.

| Bloque | Secretos (`gh secret set`) | Variables (`gh variable set`) |
|--------|----------------------------|-------------------------------|
| Updater (#56) | `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | `TAURI_UPDATER_PUBKEY` (o la clave en `tauri.conf.json`) |
| macOS: firma | `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` (opcional) | — |
| macOS: notarización | `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | — |
| Windows: certificado `.pfx` | `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD` | — |
| Windows: Azure Trusted Signing (alternativa) | `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID` | `AZURE_TRUSTED_SIGNING_ENDPOINT`, `AZURE_TRUSTED_SIGNING_ACCOUNT`, `AZURE_TRUSTED_SIGNING_PROFILE` |

Todos los comandos se ejecutan desde la raíz del repositorio con `gh` autenticado con permisos de administración del
repositorio. `gh secret set NOMBRE` pide el valor por teclado (no queda en el historial del shell); con
`< archivo` lo lee de un archivo.

> Los secretos nunca se imprimen en los logs. Borra los archivos temporales (`.p12`, `.pfx`, claves) cuando los
> hayas subido y guarda una copia cifrada en tu gestor de contraseñas.

---

## 1. Actualizaciones automáticas (#56)

### 1.1 Generar el par de claves del updater
No es un certificado de código: es una clave minisign propia de Tauri. Sirve para cualquier sistema operativo.

```bash
cargo tauri signer generate -w ~/.tauri/arka-git.key
```

- Pide una contraseña (recomendado). Genera `~/.tauri/arka-git.key` (privada) y `~/.tauri/arka-git.key.pub`
  (pública).
- **Guarda la clave privada y su contraseña fuera del equipo.** Si la pierdes, las instalaciones existentes no podrán
  verificar ninguna actualización nueva y habrá que reinstalar a mano.

### 1.2 Subir la clave privada y su contraseña

```bash
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/arka-git.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD   # escribe la contraseña de 1.1 (si no pusiste, omite este secreto)
```

### 1.3 Publicar la clave pública
La clave pública no es secreta. Elige **una** de estas dos opciones:

- **Recomendada: en el código.** Pega el contenido de `~/.tauri/arka-git.key.pub` (una sola línea en base64) en
  `src-tauri/tauri.conf.json`:
  ```json
  "plugins": { "updater": { "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6…", … } }
  ```
  y súbelo con una PR a `develop` (`chore(release): clave pública del updater`). Así también la tienen las
  compilaciones locales.
- **Sin tocar el código:** guárdala como variable del repositorio; el workflow la inyecta al compilar.
  ```bash
  gh variable set TAURI_UPDATER_PUBKEY < ~/.tauri/arka-git.key.pub
  ```
  Si existen las dos, manda la variable.

### 1.4 Qué cambia en la release
Con la clave privada **y** la pública, `release.yml`:
- activa `bundle.createUpdaterArtifacts` y añade a los instaladores:
  - macOS: `Arka-Git-<v>-mac-<arch>.app.tar.gz` y su `.sig`;
  - Windows: la firma `.exe.sig` del instalador NSIS;
  - Linux: la firma `.AppImage.sig` (los `.deb`/`.rpm` no se autoactualizan);
- y el job **Subir al borrador** genera `latest.json` con las notas de la versión del `CHANGELOG.md` y lo sube con todo
  lo demás. Si falta alguna de las seis firmas, el job falla y no sube nada.

Cuando publicas el draft, `https://github.com/josAlba/Arka-git/releases/latest/download/latest.json` apunta a él y
las apps instaladas lo ven en Ajustes → General → **Buscar actualizaciones** (y al arrancar, si «Comprobar al
iniciar» está activado).

> La primera versión que incluya la clave pública hay que instalarla a mano: las versiones anteriores no tienen con
> qué verificar la firma.

---

## 2. macOS: firma y notarización (#55)

Requiere una cuenta de pago del [Apple Developer Program](https://developer.apple.com/programs/).

### 2.1 Certificado «Developer ID Application»
1. En un Mac, abre **Acceso a Llaveros → Asistente para certificados → Solicitar un certificado de una autoridad
   de certificación…**, indica tu email, marca «Guardado en el disco» y guarda el `.certSigningRequest`.
2. En [developer.apple.com/account/resources/certificates](https://developer.apple.com/account/resources/certificates/list)
   pulsa **+**, elige **Developer ID Application**, sube el `.certSigningRequest` y descarga el `.cer`.
3. Haz doble clic en el `.cer` para añadirlo al llavero «inicio».
4. En Acceso a Llaveros → **Mis certificados**, despliega «Developer ID Application: Tu Nombre (TEAMID)», selecciona
   el certificado **y** su clave privada, clic derecho → **Exportar 2 elementos…** → formato `.p12`, con una
   contraseña.

### 2.2 Subir el certificado

```bash
base64 -i DeveloperID.p12 | tr -d '\n' | gh secret set APPLE_CERTIFICATE
gh secret set APPLE_CERTIFICATE_PASSWORD           # la contraseña del .p12
# Opcional: si no lo pones, se toma la identidad «Developer ID Application» del propio certificado.
security find-identity -v -p codesigning           # copia el texto entre comillas
gh secret set APPLE_SIGNING_IDENTITY               # p. ej. Developer ID Application: Tu Nombre (ABCDE12345)
```

### 2.3 Notarización con contraseña específica de app
1. En [account.apple.com](https://account.apple.com) → **Inicio de sesión y seguridad → Contraseñas específicas de
   apps**, crea una llamada «Arka Git CI».
2. Tu **Team ID** está en [developer.apple.com/account](https://developer.apple.com/account) → Membership details.

```bash
gh secret set APPLE_ID          # el email de tu Apple ID
gh secret set APPLE_PASSWORD    # la contraseña específica de app (xxxx-xxxx-xxxx-xxxx), no la de tu cuenta
gh secret set APPLE_TEAM_ID     # p. ej. ABCDE12345
```

### 2.4 Qué cambia en la release
- El job de macOS importa el certificado en un llavero temporal, Tauri firma la app con hardened runtime y, con las
  credenciales de 2.3, la notariza y le grapa el ticket.
- La DMG se limpia (`.VolumeIcon.icns`), se vuelve a firmar y, con credenciales, se notariza y se grapa.
- Sin las credenciales de 2.3 la app va firmada pero sin notarizar (el workflow lo avisa); sin 2.2 no se notariza
  nada aunque existan las de 2.3.

---

## 3. Windows: firma del instalador (#55)

Elige **una** opción. Si existen las dos, se usa el `.pfx`.

### Opción A · Certificado de firma de código (`.pfx`)
Un certificado OV de una CA (DigiCert, Sectigo, SSL.com…). Desde junio de 2023 las CA solo emiten certificados de
firma de código en **token hardware o HSM en la nube**: comprueba que tu proveedor permita exportar un `.pfx` o usa la
opción B. Un certificado EV elimina el aviso de SmartScreen desde el primer día; uno OV va ganando reputación con las
descargas.

```bash
base64 -i certificado.pfx | tr -d '\n' | gh secret set WINDOWS_CERTIFICATE   # Linux: base64 -w0 certificado.pfx
gh secret set WINDOWS_CERTIFICATE_PASSWORD
```

El job importa el `.pfx` en el almacén del usuario y Tauri firma la app y el instalador NSIS con `signtool`
(`certificateThumbprint`, SHA-256 y sello de tiempo RFC 3161 de DigiCert).

### Opción B · Azure Trusted Signing
Servicio de Microsoft (cuenta de Azure de pago y verificación de identidad).
1. En el portal de Azure crea una cuenta de **Trusted Signing**, valida tu identidad y crea un **perfil de
   certificado** «Public Trust».
2. Crea un registro de aplicación (Microsoft Entra ID) con un secreto de cliente y dale el rol **Trusted Signing
   Certificate Profile Signer** sobre la cuenta.

```bash
gh secret set AZURE_CLIENT_ID
gh secret set AZURE_CLIENT_SECRET
gh secret set AZURE_TENANT_ID
gh variable set AZURE_TRUSTED_SIGNING_ENDPOINT --body "https://weu.codesigning.azure.net"   # la de tu región
gh variable set AZURE_TRUSTED_SIGNING_ACCOUNT --body "<nombre de la cuenta>"
gh variable set AZURE_TRUSTED_SIGNING_PROFILE --body "<perfil de certificado>"
```

El job instala `trusted-signing-cli` y Tauri lo usa como `signCommand`.

---

## 4. Comprobar que funciona

1. Revisa qué hay configurado (solo muestra nombres, nunca valores):
   ```bash
   gh secret list
   gh variable list
   ```
2. Lanza una release de prueba sin publicar nada: **Actions → Release → Run workflow** sobre la rama
   `release/x.y.z` (con la versión ya subida en `Cargo.toml`). Crea o actualiza el **draft** `vX.Y.Z`; no lo publiques
   hasta revisarlo (y bórralo si quieres que la release real empiece de cero). Si la
   versión ya está publicada, el workflow falla sin tocarla. El commit necesita CI y E2E en verde: abre antes la PR
   de la rama. En cada compilación, el paso
   **Configuración de firma y actualizaciones** resume qué se ha activado:
   ```
   Updater (latest.json + .sig): sí
   Firma de macOS (Developer ID): sí
   ```
   El job **Subir al borrador** muestra el manifiesto generado.
3. Comprueba los artefactos descargados del draft:
   ```bash
   # macOS
   codesign -dv --verbose=2 "/Volumes/Arka Git/Arka Git.app" 2>&1 | grep Authority
   spctl -a -vv "/Volumes/Arka Git/Arka Git.app"        # «source=Notarized Developer ID»
   xcrun stapler validate Arka-Git-<v>-mac-arm64.dmg
   # Windows (PowerShell)
   Get-AuthenticodeSignature .\Arka-Git-<v>-win-setup-x64.exe | Format-List Status, SignerCertificate
   # Updater
   gh release download v<v> --pattern latest.json -O - | jq '.version, (.platforms | keys)'
   ```
4. Prueba la actualización de extremo a extremo: instala la versión anterior (ya con clave pública), publica la nueva
   y en la app abre Ajustes → General → **Buscar actualizaciones** → Continuar → **Descargar e instalar** →
   **Reiniciar**.

### Problemas frecuentes
- *«A public key has been found, but no private key»*: hay clave pública pero el secreto
  `TAURI_SIGNING_PRIVATE_KEY` no llega al build; revisa su nombre.
- *«The updater secret key … does not match the public key»*: la clave pública publicada no es la de la privada.
- *La app dice «La firma de la actualización no es válida»*: el `latest.json` o el artefacto no corresponden a la
  clave pública de esa instalación (o se firmó con otra clave). No se instala nada.
- *Notarización rechazada*: `xcrun notarytool log <id> --apple-id … --team-id …` muestra el motivo (normalmente un
  binario sin hardened runtime o sin sello de tiempo).

## 5. Rotar o revocar
- **Updater**: genera un par nuevo, publica una versión que incluya la clave pública nueva **firmada con la antigua**
  y, a partir de la siguiente, cambia los secretos.
- **Certificados**: sustituye el secreto (`gh secret set …`) y, si se comprometió, revócalo en Apple Developer o en tu
  CA. Para eliminar un secreto: `gh secret delete NOMBRE`.
