//! F-21.34: publica las notas de commits en Engram (ADR-0015).
//!
//! Reutiliza [`EngramHttp`] (F-44) para el endpoint, `/health` y `/project/current`; aquí solo
//! están la sesión y la observación. Solo se usa si el usuario activa la publicación, y sin
//! Engram el estado es «no detectado» sin ningún error.

use std::collections::HashMap;
use std::sync::Mutex;

use arka_core::agent_memory::application::ports::EngramGateway;
use arka_core::memory::application::ports::{KnowledgeSink, SinkStatus};
use arka_core::memory::domain::external_note::{ExternalNote, canonical_project};
use arka_core::shared::AppResult;
use async_trait::async_trait;
use serde_json::{Value, json};

use crate::engram_gateway::EngramHttp;

/// Destino Engram del puerto [`KnowledgeSink`].
#[derive(Debug)]
pub struct EngramSink {
    http: EngramHttp,
    /// Proyecto de Engram por repositorio.
    projects: Mutex<HashMap<String, String>>,
    /// Sesión por (proyecto, día).
    sessions: Mutex<HashMap<(String, String), String>>,
}

impl EngramSink {
    pub fn new(http: EngramHttp) -> Self {
        Self {
            http,
            projects: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    /// El mismo proyecto que usan los agentes de Engram en ese repositorio.
    async fn project(&self, repo: &str) -> String {
        if let Some(project) = self
            .projects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(repo)
        {
            return project.clone();
        }
        let resolved = if self.http.is_loopback() {
            self.http
                .project_for(repo)
                .await
                .ok()
                .flatten()
                .and_then(|p| canonical_project(&p))
        } else {
            None
        };
        // Sin respuesta (o Engram remoto): el nombre de la carpeta, como hace Engram al final.
        let project = resolved.unwrap_or_else(|| {
            std::path::Path::new(repo)
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(canonical_project)
                .unwrap_or_else(|| "unknown".into())
        });
        self.projects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(repo.to_string(), project.clone());
        project
    }

    /// `POST /observations` exige una sesión existente: una por proyecto y día.
    async fn session(&self, project: &str) -> AppResult<String> {
        let day = chrono::Utc::now().format("%Y%m%d").to_string();
        let key = (project.to_string(), day.clone());
        if let Some(id) = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
        {
            return Ok(id.clone());
        }
        let id = format!("arka-{project}-{day}");
        // `resume` también reabre una sesión cerrada (sin él, Engram responde 409).
        let reply = self
            .http
            .post(
                "/sessions",
                &json!({ "id": id, "project": project, "resume": true }),
            )
            .await?;
        let effective = reply
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&id)
            .to_string();
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, effective.clone());
        Ok(effective)
    }
}

#[async_trait]
impl KnowledgeSink for EngramSink {
    async fn status(&self) -> SinkStatus {
        let host = self.http.host();
        match self.http.health().await {
            Some(_) => SinkStatus::Available { host },
            None if self.http.configured() => SinkStatus::Unreachable {
                host,
                reason: "no responde".into(),
            },
            None => SinkStatus::NotDetected,
        }
    }

    async fn publish(&self, repo: &str, note: &ExternalNote) -> AppResult<()> {
        let project = self.project(repo).await;
        let session = self.session(&project).await?;
        let body = json!({
            "session_id": session,
            "type": note.kind,
            "title": note.title,
            "content": note.content,
            "project": project,
            "scope": "project",
            "topic_key": note.key,
            "tool_name": "arka",
            "capture_prompt": false,
        });
        match self.http.post("/observations", &body).await {
            Ok(_) => Ok(()),
            Err(e) => {
                if e.code == "engram.not-found" {
                    // La sesión pudo borrarse: la próxima vez se abre otra.
                    self.sessions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .retain(|(p, _), _| p != &project);
                }
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// Petición recibida por el Engram falso.
    #[derive(Debug, Clone)]
    struct Seen {
        method: String,
        target: String,
        auth: Option<String>,
        body: Value,
    }

    type Route = fn(&str, &str) -> (u16, String);

    /// Engram falso: responde según método y ruta, y guarda lo recibido.
    async fn fake_engram(route: Route) -> (String, Arc<Mutex<Vec<Seen>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let log = log.clone();
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut buffer = [0u8; 4096];
                    let (head, body) = loop {
                        let Ok(n) = socket.read(&mut buffer).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        raw.extend_from_slice(&buffer[..n]);
                        if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&raw[..end]).to_string();
                            let length = head
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length")
                                        .then(|| v.trim().parse::<usize>().ok())?
                                })
                                .unwrap_or(0);
                            while raw.len() < end + 4 + length {
                                let Ok(n) = socket.read(&mut buffer).await else {
                                    return;
                                };
                                if n == 0 {
                                    break;
                                }
                                raw.extend_from_slice(&buffer[..n]);
                            }
                            break (head, raw[end + 4..].to_vec());
                        }
                    };
                    let mut first = head.lines().next().unwrap_or("").split_whitespace();
                    let method = first.next().unwrap_or("").to_string();
                    let target = first.next().unwrap_or("").to_string();
                    let auth = head.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("authorization")
                            .then(|| v.trim().to_string())
                    });
                    let path = target.split('?').next().unwrap_or("").to_string();
                    let (status, reply) = route(&method, &path);
                    log.lock().unwrap().push(Seen {
                        method,
                        target,
                        auth,
                        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
                    });
                    let response = format!(
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                        reply.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                });
            }
        });
        (format!("http://{address}"), seen)
    }

    fn engram_ok(method: &str, path: &str) -> (u16, String) {
        match (method, path) {
            ("GET", "/health") => (
                200,
                r#"{"status":"ok","service":"engram","version":"3.7.2"}"#.into(),
            ),
            ("GET", "/project/current") => (200, r#"{"project":"arka-git"}"#.into()),
            ("POST", "/sessions") => (201, r#"{"id":"arka-arka-git-x","status":"created"}"#.into()),
            ("POST", "/observations") => (201, r#"{"id":7,"status":"saved"}"#.into()),
            _ => (404, r#"{"error":"not found"}"#.into()),
        }
    }

    fn note() -> ExternalNote {
        ExternalNote {
            sha: "abc".into(),
            key: "arka/commit/abc".into(),
            kind: "decision".into(),
            title: "abc feat".into(),
            content: "Resumen\n\nINFERRED · commit:abc".into(),
        }
    }

    /// Puerto local sin nadie escuchando.
    async fn closed_port() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        format!("http://{address}")
    }

    #[tokio::test]
    async fn f_21_34_sin_engram_en_el_puerto_por_defecto_es_no_detectado() {
        let sink = EngramSink::new(EngramHttp::new(closed_port().await));
        assert_eq!(sink.status().await, SinkStatus::NotDetected);
    }

    #[tokio::test]
    async fn f_21_34_configurado_pero_parado_es_no_disponible() {
        let sink = EngramSink::new(EngramHttp::new(closed_port().await).with_auth(None, true));
        match sink.status().await {
            SinkStatus::Unreachable { host, reason } => {
                assert!(host.unwrap().starts_with("127.0.0.1:"));
                assert_eq!(reason, "no responde");
            }
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn f_21_34_otro_servicio_en_el_puerto_no_cuenta_como_engram() {
        fn route(_: &str, _: &str) -> (u16, String) {
            (200, r#"{"status":"ok"}"#.into())
        }
        let (endpoint, _) = fake_engram(route).await;
        let sink = EngramSink::new(EngramHttp::new(endpoint));
        assert_eq!(sink.status().await, SinkStatus::NotDetected);
    }

    #[tokio::test]
    async fn f_21_34_detecta_engram_y_publica_con_sesion_proyecto_y_topic_key() {
        let (endpoint, seen) = fake_engram(engram_ok).await;
        let sink =
            EngramSink::new(EngramHttp::new(endpoint).with_auth(Some("secreto".into()), false));
        assert!(sink.status().await.is_available());
        sink.publish("/srv/Arka-git", &note()).await.unwrap();
        sink.publish("/srv/Arka-git", &note()).await.unwrap();

        let seen = seen.lock().unwrap().clone();
        let paths: Vec<_> = seen
            .iter()
            .map(|s| format!("{} {}", s.method, s.target.split('?').next().unwrap()))
            .collect();
        // Proyecto y sesión se resuelven una vez; cada nota es una observación.
        assert_eq!(
            paths,
            [
                "GET /health",
                "GET /project/current",
                "POST /sessions",
                "POST /observations",
                "POST /observations"
            ]
        );
        assert!(seen[1].target.contains("cwd=%2Fsrv%2FArka-git"));
        assert_eq!(seen[2].body["project"], "arka-git");
        assert_eq!(seen[2].body["resume"], true);
        let obs = &seen[3].body;
        assert_eq!(obs["session_id"], "arka-arka-git-x");
        assert_eq!(obs["project"], "arka-git");
        assert_eq!(obs["type"], "decision");
        assert_eq!(obs["topic_key"], "arka/commit/abc");
        assert_eq!(obs["scope"], "project");
        assert_eq!(obs["capture_prompt"], false);
        assert!(!obs.to_string().contains("/srv/"), "sin rutas absolutas");
        assert!(
            seen.iter()
                .all(|s| s.auth.as_deref() == Some("Bearer secreto"))
        );
    }

    #[tokio::test]
    async fn f_21_34_un_error_de_engram_se_devuelve_legible_y_sin_token() {
        fn route(method: &str, path: &str) -> (u16, String) {
            match (method, path) {
                ("POST", "/observations") => (500, r#"{"error":"database is locked"}"#.into()),
                _ => engram_ok(method, path),
            }
        }
        let (endpoint, _) = fake_engram(route).await;
        let http = EngramHttp::new(endpoint).with_auth(Some("secreto".into()), true);
        assert!(
            !format!("{http:?}").contains("secreto"),
            "el Debug oculta el token"
        );
        let sink = EngramSink::new(http);
        let err = sink.publish("/srv/repo", &note()).await.unwrap_err();
        assert_eq!(err.code, "engram.http");
        assert!(err.message.contains("HTTP 500"));
        assert!(err.message.contains("database is locked"));
        assert!(!err.message.contains("secreto"));
    }

    #[tokio::test]
    async fn f_21_34_engram_parado_al_publicar_da_error_de_red() {
        let sink = EngramSink::new(EngramHttp::new(closed_port().await).with_auth(None, true));
        let err = sink.publish("/srv/repo", &note()).await.unwrap_err();
        assert_eq!(err.code, "engram.not-running");
    }

    #[test]
    fn f_21_34_host_sin_credenciales_y_loopback() {
        let remote = EngramHttp::new("http://user:pass@engram.local:9000/api");
        assert_eq!(remote.host().as_deref(), Some("engram.local:9000"));
        assert!(!remote.is_loopback());
        assert!(EngramHttp::new("http://127.0.0.1:7437").is_loopback());
    }
}
