//! F-32.5: ayudante `SSH_ASKPASS` para pasar una passphrase a `ssh-keygen` y `ssh-add` sin
//! ponerla en la línea de órdenes (#235).
//!
//! OpenSSH (≥ 8.4) llama al programa de `SSH_ASKPASS` cuando `SSH_ASKPASS_REQUIRE=force`, con el
//! texto de la pregunta como único argumento, y lee la respuesta de su salida estándar. Arka se usa
//! a sí mismo como ese programa: el proceso hijo hereda la passphrase en una variable de entorno
//! (`/proc/<pid>/environ` solo lo lee el mismo usuario, a diferencia de `cmdline`) y el binario,
//! arrancado con [`MODE_ENV`], la imprime y termina sin abrir la interfaz.

use std::io::Write;

/// Activa el modo askpass del binario.
pub const MODE_ENV: &str = "ARKA_ASKPASS";
/// Passphrase que debe responder el ayudante.
pub const SECRET_ENV: &str = "ARKA_ASKPASS_SECRET";

/// Variables de entorno para que OpenSSH pida la passphrase a `program` y este responda `secret`.
pub fn askpass_env(program: &str, secret: &str) -> Vec<(String, String)> {
    vec![
        ("SSH_ASKPASS".into(), program.into()),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        (MODE_ENV.into(), "1".into()),
        (SECRET_ENV.into(), secret.into()),
    ]
}

/// Respuesta del ayudante a una pregunta de OpenSSH, o `None` para negarse (código 1).
///
/// - Sin passphrase no responde: OpenSSH lo trata como cancelado y no se queda esperando.
/// - Tras «Bad passphrase» se niega: `ssh-add` vuelve a preguntar con la misma passphrase sin fin.
/// - Las confirmaciones (`SSH_ASKPASS_PROMPT=confirm`/`none`) nunca se aceptan solas.
pub fn askpass_response(prompt: &str, secret: Option<&str>, hint: Option<&str>) -> Option<String> {
    let secret = secret.filter(|s| !s.is_empty())?;
    if matches!(hint, Some("confirm" | "none")) {
        return None;
    }
    if prompt.to_ascii_lowercase().contains("bad passphrase") {
        return None;
    }
    Some(secret.to_string())
}

/// Si el proceso se lanzó como ayudante askpass, responde y devuelve el código de salida.
pub fn run_if_requested() -> Option<i32> {
    if std::env::var_os(MODE_ENV).as_deref() != Some(std::ffi::OsStr::new("1")) {
        return None;
    }
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let secret = std::env::var(SECRET_ENV).ok();
    let hint = std::env::var("SSH_ASKPASS_PROMPT").ok();
    Some(
        match askpass_response(&prompt, secret.as_deref(), hint.as_deref()) {
            Some(answer) => {
                let mut out = std::io::stdout().lock();
                match writeln!(out, "{answer}").and_then(|()| out.flush()) {
                    Ok(()) => 0,
                    Err(_) => 1,
                }
            }
            None => 1,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_32_5_responde_la_passphrase_a_ssh_keygen_y_ssh_add() {
        for prompt in [
            "Enter passphrase for \"/home/ana/.ssh/id\" (empty for no passphrase): ",
            "Enter same passphrase again: ",
            "Enter passphrase for /home/ana/.ssh/id: ",
        ] {
            assert_eq!(
                askpass_response(prompt, Some("frase secreta"), None).as_deref(),
                Some("frase secreta")
            );
        }
    }

    #[test]
    fn f_32_6_se_niega_sin_passphrase_tras_un_fallo_o_ante_confirmaciones() {
        let prompt = "Enter passphrase for /home/ana/.ssh/id: ";
        assert_eq!(askpass_response(prompt, None, None), None);
        assert_eq!(askpass_response(prompt, Some(""), None), None);
        // Sin esto `ssh-add` repetiría la misma passphrase errónea sin fin.
        assert_eq!(
            askpass_response(
                "Bad passphrase, try again for /home/ana/.ssh/id: ",
                Some("mala"),
                None
            ),
            None
        );
        for hint in ["confirm", "none"] {
            assert_eq!(askpass_response(prompt, Some("x"), Some(hint)), None);
        }
    }

    #[test]
    fn f_32_5_entorno_del_ayudante() {
        let env = askpass_env("/opt/arka/arka-git", "frase");
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("SSH_ASKPASS"), Some("/opt/arka/arka-git"));
        assert_eq!(get("SSH_ASKPASS_REQUIRE"), Some("force"));
        assert_eq!(get(MODE_ENV), Some("1"));
        assert_eq!(get(SECRET_ENV), Some("frase"));
    }
}
