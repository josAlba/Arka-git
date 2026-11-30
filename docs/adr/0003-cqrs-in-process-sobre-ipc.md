# ADR-0003 · CQRS en proceso con contrato IPC tipado

- **Estado**: Aceptado (implementación actualizada en [ADR-0008](0008-migracion-a-rust-tauri-leptos.md): mensajes tipados en Rust y comando Tauri `dispatch`) · **Fecha**: 2026-11-29

## Decisión
- `CommandBus` y `QueryBus` en memoria dentro del proceso main.
- El renderer envía `{type, payload}` por dos canales IPC (`arka:command`, `arka:query`) y un tercero para streaming.
- `src/shared/contract.ts` declara `CommandMap`/`QueryMap` y se importa en ambos lados → tipado extremo a extremo.
- Resultados como `Result` serializable (`{ok:true,value}` | `{ok:false,error:{code,message}}`): sin excepciones a través de IPC.

## Consecuencias
- (+) La UI no conoce git ni la infraestructura: solo mensajes. Facilita tests y futuras UIs (CLI, web).
- (+) Middlewares transversales (auditoría F-15, tiempos, errores) en un único punto.
- (−) Algo de ceremonia por caso de uso; aceptable a cambio de SRP y testabilidad.
