//! Clientes HTTP con credenciales (forjas e IA). Auditoría A4 (#413).
//!
//! reqwest solo quita `Authorization` y `Cookie` al seguir una redirección a otro host; cabeceras
//! como `PRIVATE-TOKEN` (GitLab) o `x-api-key` (Anthropic) viajarían al destino. Por eso estos
//! clientes solo siguen redirecciones dentro del mismo origen (esquema, host y puerto) y como mucho
//! [`MAX_REDIRECTS`]; ante otro origen se detienen y devuelven la respuesta de redirección.

use std::time::Duration;

use arka_core::shared::{AppResult, DomainError};
use reqwest::redirect::Policy;

/// Máximo de redirecciones encadenadas que se siguen.
pub const MAX_REDIRECTS: usize = 5;

/// Política de redirección: solo mismo origen y como mucho [`MAX_REDIRECTS`].
pub fn same_origin_redirects() -> Policy {
    Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_REDIRECTS {
            return attempt.error("demasiadas redirecciones");
        }
        let same_origin = attempt
            .previous()
            .first()
            .is_some_and(|first| first.origin() == attempt.url().origin());
        if same_origin {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

/// Construye un cliente con la política [`same_origin_redirects`] y el agente de Arka.
///
/// Si `configure` produce una configuración que no se puede construir, se reintenta con una
/// mínima (mismos límites de tiempo de conexión y total). Si tampoco se puede (p. ej. TLS no
/// disponible), devuelve el error en lugar de un cliente sin límites de tiempo.
pub fn build_client(
    configure: impl Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder,
    fallback_timeout: Duration,
) -> AppResult<reqwest::Client> {
    let base = || {
        reqwest::Client::builder()
            .redirect(same_origin_redirects())
            .user_agent(concat!("ArkaGit/", env!("CARGO_PKG_VERSION")))
    };
    configure(base())
        .build()
        .or_else(|_| {
            base()
                .connect_timeout(Duration::from_secs(15))
                .timeout(fallback_timeout)
                .build()
        })
        .map_err(|e| {
            DomainError::new(
                "http.client-unavailable",
                format!("No se pudo preparar el cliente HTTP: {e}"),
            )
        })
}

/// Código HTTP con el que responde `url`, sin credenciales ni leer el cuerpo.
pub async fn status_of(url: &str) -> AppResult<u16> {
    let timeout = Duration::from_secs(15);
    build_client(|b| b.timeout(timeout), timeout)?
        .get(url)
        .send()
        .await
        .map(|response| response.status().as_u16())
        .map_err(|e| DomainError::new("http.request", e.without_url().to_string()))
}

/// El cliente construido, o el error que impidió construirlo (se devuelve al usarlo).
pub fn require(client: &AppResult<reqwest::Client>) -> AppResult<&reqwest::Client> {
    client.as_ref().map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    /// Servidor local que responde a cada petición con `respond(path)` y guarda las peticiones.
    async fn server(
        respond: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 8192];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                log.lock().unwrap().push(req);
                let _ = socket.write_all(respond(&path).as_bytes()).await;
            }
        });
        (base, seen)
    }

    fn redirect(location: &str) -> String {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    }

    fn ok() -> String {
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into()
    }

    fn client() -> reqwest::Client {
        build_client(
            |b| b.timeout(Duration::from_secs(5)),
            Duration::from_secs(5),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn status_of_distingue_un_404_de_otros_errores_y_de_la_falta_de_red() {
        let (base, _) = server(|path| {
            let status = if path == "/falta" {
                "404 Not Found"
            } else {
                "503 Service Unavailable"
            };
            format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        })
        .await;
        assert_eq!(status_of(&format!("{base}/falta")).await.unwrap(), 404);
        assert_eq!(status_of(&format!("{base}/caido")).await.unwrap(), 503);
        // Puerto reservado y cerrado: no hay respuesta HTTP.
        assert!(status_of("http://127.0.0.1:1/").await.is_err());
    }

    #[tokio::test]
    async fn audit_a4_no_reenvia_las_cabeceras_secretas_a_otro_host() {
        let (other, other_seen) = server(|_| ok()).await;
        let target = format!("{other}/robado");
        let (base, _) = server(move |_| redirect(&target)).await;

        let resp = client()
            .get(format!("{base}/api"))
            .header("PRIVATE-TOKEN", "glpat-secreto")
            .header("x-api-key", "sk-ant-secreto")
            .send()
            .await
            .unwrap();

        assert_eq!(resp.status().as_u16(), 302);
        assert!(other_seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn audit_a4_sigue_redirecciones_del_mismo_origen_hasta_el_limite() {
        let (base, seen) = server(|path| match path {
            "/a" => redirect("/b"),
            "/bucle" => redirect("/bucle"),
            _ => ok(),
        })
        .await;
        let resp = client().get(format!("{base}/a")).send().await.unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        assert!(seen.lock().unwrap()[1].starts_with("GET /b "));

        let err = client().get(format!("{base}/bucle")).send().await;
        assert!(err.is_err());
    }
}
