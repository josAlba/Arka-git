//! #90: URL de Gravatar a partir del email del autor.
//!
//! Lógica pura (sin DOM) para poder probarla en nativo. Gravatar identifica una cuenta por el
//! MD5 del email normalizado (trim + minúsculas); nunca se envía el email en claro.

/// Solo GitHub público permite resolver el login en este dominio.
fn github_avatar(login: &str) -> Option<String> {
    (!login.is_empty()
        && login.len() <= 39
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    .then(|| format!("https://avatars.githubusercontent.com/{login}?s=80"))
}

/// El perfil del proveedor tiene prioridad. Nunca se deduce el correo del login.
pub fn profile_images(
    url: &str,
    login: &str,
    avatar: Option<&str>,
    email: Option<&str>,
) -> Vec<String> {
    let source = if url.starts_with("https://github.com/") {
        avatar
            .filter(|a| a.starts_with("https://avatars.githubusercontent.com/"))
            .map(str::to_owned)
            .or_else(|| github_avatar(login))
    } else if url.starts_with("https://gitlab.com/") {
        avatar
            .filter(|a| a.starts_with("https://gitlab.com/uploads/"))
            .map(str::to_owned)
    } else if url.starts_with("https://bitbucket.org/") {
        avatar
            .filter(|a| {
                a.starts_with(
                    "https://avatar-management--avatars.us-west-2.prod.public.atl-paas.net/",
                ) || a.starts_with("https://bitbucket.org/account/")
            })
            .map(str::to_owned)
    } else {
        None
    };
    source
        .into_iter()
        .chain(
            email
                .or_else(|| normalize_email(login).is_some().then_some(login))
                .and_then(|e| gravatar_url(e, 80)),
        )
        .collect()
}

/// Base pública de Gravatar (la CSP de Tauri limita los orígenes permitidos).
pub const GRAVATAR_BASE: &str = "https://www.gravatar.com/avatar/";

/// Normaliza el email como exige Gravatar: sin espacios alrededor y en minúsculas.
///
/// Devuelve `None` si no parece un email válido: así no se construye ninguna URL ni se envía
/// nada a la red por un dato incompleto.
pub fn normalize_email(email: &str) -> Option<String> {
    let normalized = email.trim().to_lowercase();
    crate::format::email_looks_valid(&normalized).then_some(normalized)
}

/// URL del avatar para un email, o `None` si el email no es utilizable.
///
/// `d=404` hace que Gravatar responda 404 cuando la cuenta no existe: la UI detecta el error
/// y cae a las iniciales sin mostrar una imagen rota.
pub fn gravatar_url(email: &str, size: u32) -> Option<String> {
    let normalized = normalize_email(email)?;
    let size = size.clamp(1, 2048);
    Some(format!(
        "{GRAVATAR_BASE}{}?s={size}&d=404",
        md5_hex(&normalized)
    ))
}

/// Tamaño (px, incluido el anillo) de la foto dentro de un nodo del grafo.
///
/// El nodo normal mide 12–16 px; el merge conserva un radio menor para seguir siendo
/// distinguible aunque la foto tape el círculo de color.
pub fn graph_node_avatar_size(parents: usize) -> u32 {
    if parents > 1 { 10 } else { 14 }
}

/// Decide si el nodo del grafo debe pedir/mostrar la foto de Gravatar.
///
/// `enabled` es el ajuste opt-in y `failed` recuerda un 404/error de red para no repetirlo
/// ni dejar una imagen rota. Con el ajuste apagado no se construye ninguna URL.
pub fn graph_node_avatar_visible(enabled: bool, email: &str, failed: bool) -> bool {
    enabled && !failed && normalize_email(email).is_some()
}

/// Clave estable para cachear fallos de avatar por hash de email (nunca el email en claro).
pub fn avatar_cache_key(email: &str) -> Option<String> {
    normalize_email(email).map(|normalized| md5_hex(&normalized))
}

/// MD5 en hexadecimal minúsculas (RFC 1321), suficiente para la huella pública de Gravatar.
///
/// Se implementa aquí para no añadir una dependencia de criptografía a la UI: no se usa para
/// seguridad, solo como identificador estable de 128 bits exigido por el servicio.
pub fn md5_hex(input: &str) -> String {
    let digest = md5(input.as_bytes());
    let mut out = String::with_capacity(32);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

const MD5_SHIFTS: [u32; 64] = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9,
    14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15,
    21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
];

const MD5_K: [u32; 64] = [
    0xd76a_a478,
    0xe8c7_b756,
    0x2420_70db,
    0xc1bd_ceee,
    0xf57c_0faf,
    0x4787_c62a,
    0xa830_4613,
    0xfd46_9501,
    0x6980_98d8,
    0x8b44_f7af,
    0xffff_5bb1,
    0x895c_d7be,
    0x6b90_1122,
    0xfd98_7193,
    0xa679_438e,
    0x49b4_0821,
    0xf61e_2562,
    0xc040_b340,
    0x265e_5a51,
    0xe9b6_c7aa,
    0xd62f_105d,
    0x0244_1453,
    0xd8a1_e681,
    0xe7d3_fbc8,
    0x21e1_cde6,
    0xc337_07d6,
    0xf4d5_0d87,
    0x455a_14ed,
    0xa9e3_e905,
    0xfcef_a3f8,
    0x676f_02d9,
    0x8d2a_4c8a,
    0xfffa_3942,
    0x8771_f681,
    0x6d9d_6122,
    0xfde5_380c,
    0xa4be_ea44,
    0x4bde_cfa9,
    0xf6bb_4b60,
    0xbebf_bc70,
    0x289b_7ec6,
    0xeaa1_27fa,
    0xd4ef_3085,
    0x0488_1d05,
    0xd9d4_d039,
    0xe6db_99e5,
    0x1fa2_7cf8,
    0xc4ac_5665,
    0xf429_2244,
    0x432a_ff97,
    0xab94_23a7,
    0xfc93_a039,
    0x655b_59c3,
    0x8f0c_cc92,
    0xffef_f47d,
    0x8584_5dd1,
    0x6fa8_7e4f,
    0xfe2c_e6e0,
    0xa301_4314,
    0x4e08_11a1,
    0xf753_7e82,
    0xbd3a_f235,
    0x2ad7_d2bb,
    0xeb86_d391,
];

fn md5(input: &[u8]) -> [u8; 16] {
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut message = input.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (
        0x6745_2301u32,
        0xefcd_ab89u32,
        0x98ba_dcfeu32,
        0x1032_5476u32,
    );
    for chunk in message.as_chunks::<64>().0 {
        let mut words = [0u32; 16];
        for (word, bytes) in words.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let mixed = f
                .wrapping_add(a)
                .wrapping_add(MD5_K[i])
                .wrapping_add(words[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(mixed.rotate_left(MD5_SHIFTS[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    for (i, word) in [a0, b0, c0, d0].into_iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_md5_rfc_1321_y_gravatar() {
        assert_eq!(md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex("abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex("The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
        // Vector publicado por Gravatar.
        assert_eq!(
            md5_hex("myemailaddress@example.com"),
            "0bc83cb571cd1c50ba6f3e8a78ef1346"
        );
        // Se hashean bytes UTF-8, no puntos de código.
        assert_eq!(
            md5_hex("josé@example.com"),
            "f3e3d6d619238617fee6765e45961da5"
        );
    }

    #[test]
    fn normaliza_el_email_con_trim_y_minusculas() {
        assert_eq!(
            normalize_email("  MyEmailAddress@Example.COM  ").as_deref(),
            Some("myemailaddress@example.com")
        );
        assert_eq!(normalize_email("sin-arroba"), None);
        assert_eq!(normalize_email("ana@example.c"), None);
        assert_eq!(normalize_email("   "), None);
    }

    #[test]
    fn construye_la_url_con_tamano_y_fallback_404() {
        assert_eq!(
            gravatar_url("  MyEmailAddress@Example.com  ", 40).unwrap(),
            "https://www.gravatar.com/avatar/0bc83cb571cd1c50ba6f3e8a78ef1346?s=40&d=404"
        );
        // Sin cuenta, Gravatar responde 404 y la UI cae a las iniciales.
        assert_eq!(
            gravatar_url("ana@example.com", 0).unwrap(),
            format!(
                "https://www.gravatar.com/avatar/{}?s=1&d=404",
                md5_hex("ana@example.com")
            )
        );
        let big = gravatar_url("ana@example.com", 9999).unwrap();
        assert!(big.contains("?s=2048&d=404"), "{big}");
        assert_eq!(gravatar_url("sin-arroba", 24), None);
    }

    #[test]
    fn decide_la_foto_dentro_del_nodo_del_grafo() {
        assert!(graph_node_avatar_visible(true, "ana@example.com", false));
        // Ajuste apagado: ni URL ni petición.
        assert!(!graph_node_avatar_visible(false, "ana@example.com", false));
        // Fallo recordado: se queda el círculo de color, sin imagen rota.
        assert!(!graph_node_avatar_visible(true, "ana@example.com", true));
        // Email inválido: no hay avatar que pedir.
        assert!(!graph_node_avatar_visible(true, "sin-arroba", false));
    }

    #[test]
    fn el_nodo_merge_conserva_un_avatar_mas_pequeno() {
        assert_eq!(graph_node_avatar_size(0), 14);
        assert_eq!(graph_node_avatar_size(1), 14);
        assert_eq!(graph_node_avatar_size(2), 10);
        assert_eq!(graph_node_avatar_size(3), 10);
    }

    #[test]
    fn cachea_los_fallos_por_hash_de_email() {
        assert_eq!(
            avatar_cache_key("  Ana@Example.com "),
            Some(md5_hex("ana@example.com"))
        );
        assert_eq!(avatar_cache_key("sin-arroba"), None);
    }
}
