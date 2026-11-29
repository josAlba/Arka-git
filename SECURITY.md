# Política de seguridad

## Versiones soportadas
Se corrigen vulnerabilidades en la última versión publicada.

## Informar de una vulnerabilidad
**No abras una issue pública.** Usa *Security → Report a vulnerability* (GitHub Private Vulnerability Reporting)
en este repositorio. Responderemos en un plazo de 7 días.

## Medidas actuales
- Renderer con `contextIsolation`, `sandbox`, sin `nodeIntegration` y con CSP estricta.
- IPC limitado a un contrato tipado y a la ventana propia.
- Procesos externos sin shell y con argumentos en array; rutas validadas dentro del repositorio.
- Claves de IA cifradas con `safeStorage` (llavero del sistema) y nunca expuestas a la interfaz.
- Archivos sensibles (`.env`, claves privadas) excluidos del contexto enviado a la IA.
