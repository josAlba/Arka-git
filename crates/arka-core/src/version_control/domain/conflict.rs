//! Parser y escritor de archivos con conflictos de merge (F-07.2, F-07.5).
//!
//! Soporta los marcadores de dos vías (`<<<<<<<` / `=======` / `>>>>>>>`) y de tres vías
//! (`|||||||`), que es lo que deja git con `merge.conflictStyle=diff3`. El parser conserva
//! el texto original byte a byte para no alterar finales de línea ni contenido fuera de los
//! bloques. Solo la resolución explícita sustituye un bloque.

/// Mínimo de caracteres repetidos que git usa para un marcador.
pub const MARKER_LEN: usize = 7;

/// Qué hacer con un bloque en conflicto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictChoice {
    /// Conservar el lado de la rama actual.
    Ours,
    /// Conservar el lado de la rama que se integra.
    Theirs,
    /// Nuestro contenido primero y después el suyo.
    BothOursFirst,
    /// Su contenido primero y después el nuestro.
    BothTheirsFirst,
    /// Texto escrito por el usuario.
    Custom(String),
}

/// Resolución concreta de un bloque identificado por su índice (base 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockResolution {
    pub index: usize,
    pub choice: ConflictChoice,
}

impl BlockResolution {
    pub fn new(index: usize, choice: ConflictChoice) -> Self {
        Self { index, choice }
    }
}

/// Marcadores que pueden quedar en un archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictMarkerKind {
    Ours,
    Base,
    Separator,
    Theirs,
}

/// Un bloque delimitado por marcadores de git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictBlock {
    index: usize,
    ours: String,
    theirs: String,
    base: Option<String>,
    ours_label: String,
    theirs_label: String,
    base_label: Option<String>,
    start_line: u32,
    end_line: u32,
    raw: String,
}

impl ConflictBlock {
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn ours(&self) -> &str {
        &self.ours
    }

    pub fn theirs(&self) -> &str {
        &self.theirs
    }

    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    pub fn ours_label(&self) -> &str {
        &self.ours_label
    }

    pub fn theirs_label(&self) -> &str {
        &self.theirs_label
    }

    pub fn base_label(&self) -> Option<&str> {
        self.base_label.as_deref()
    }

    pub fn start_line(&self) -> u32 {
        self.start_line
    }

    pub fn end_line(&self) -> u32 {
        self.end_line
    }

    /// Texto original del bloque, con sus marcadores.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Texto que se escribiría para la elección dada.
    pub fn resolve(&self, choice: &ConflictChoice) -> String {
        match choice {
            ConflictChoice::Ours => self.ours.clone(),
            ConflictChoice::Theirs => self.theirs.clone(),
            ConflictChoice::BothOursFirst => join_sides(&self.ours, &self.theirs),
            ConflictChoice::BothTheirsFirst => join_sides(&self.theirs, &self.ours),
            ConflictChoice::Custom(text) => text.clone(),
        }
    }
}

/// Une dos fragmentos sin pegar la última línea de uno con la primera del otro.
fn join_sides(first: &str, second: &str) -> String {
    let mut out = first.to_string();
    if !out.is_empty() && !out.ends_with('\n') && !second.is_empty() {
        out.push('\n');
    }
    out.push_str(second);
    out
}

/// Segmento del archivo: texto normal o un bloque en conflicto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictSegment {
    Text(String),
    Block(ConflictBlock),
}

/// Archivo completo con sus bloques.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictFile {
    segments: Vec<ConflictSegment>,
}

fn line_without_eol(raw: &str) -> &str {
    raw.trim_end_matches(['\n', '\r'])
}

/// Si la línea es un marcador de `ch`, devuelve su tamaño y su etiqueta.
///
/// git escribe 7 caracteres (más con `conflict-marker-size` o en la base de un merge recursivo)
/// seguidos de fin de línea o de un espacio y la etiqueta; otra cosa es contenido.
fn marker(line: &str, ch: char) -> Option<(usize, &str)> {
    let text = line_without_eol(line);
    let rest = text.trim_start_matches(ch);
    let size = (text.len() - rest.len()) / ch.len_utf8();
    if size < MARKER_LEN || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    Some((size, rest.trim_start()))
}

/// Etiqueta del marcador de `ch` si tiene exactamente el tamaño del bloque.
fn marker_of_size(line: &str, ch: char, size: usize) -> Option<&str> {
    marker(line, ch)
        .filter(|(found, _)| *found == size)
        .map(|(_, label)| label)
}

/// El separador nunca lleva etiqueta.
fn is_separator(line: &str, size: usize) -> bool {
    marker_of_size(line, '=', size).is_some_and(str::is_empty)
}

fn label_or(raw: &str, fallback: &str) -> String {
    if raw.is_empty() {
        fallback.to_string()
    } else {
        raw.to_string()
    }
}

fn marker_kind(line: &str) -> Option<ConflictMarkerKind> {
    if marker(line, '<').is_some() {
        Some(ConflictMarkerKind::Ours)
    } else if marker(line, '|').is_some() {
        Some(ConflictMarkerKind::Base)
    } else if marker(line, '=').is_some_and(|(_, label)| label.is_empty()) {
        Some(ConflictMarkerKind::Separator)
    } else if marker(line, '>').is_some() {
        Some(ConflictMarkerKind::Theirs)
    } else {
        None
    }
}

fn join_lines(lines: &[&str]) -> String {
    lines.concat()
}

impl ConflictFile {
    /// Parsea el contenido de un archivo. Nunca falla: un marcador incompleto se conserva como texto.
    pub fn parse(raw: &str) -> Self {
        let lines: Vec<&str> = raw.split_inclusive('\n').collect();
        let mut segments = Vec::new();
        let mut text_start = 0usize;
        let mut i = 0usize;
        let mut block_index = 0usize;
        while i < lines.len() {
            if marker(lines[i], '<').is_none() {
                i += 1;
                continue;
            }
            let Some((block, next)) = parse_block(&lines, i, block_index) else {
                // Marcador roto: se deja como texto literal y se sigue buscando.
                i += 1;
                continue;
            };
            if text_start < i {
                segments.push(ConflictSegment::Text(join_lines(&lines[text_start..i])));
            }
            segments.push(ConflictSegment::Block(block));
            block_index += 1;
            i = next;
            text_start = next;
        }
        if text_start < lines.len() {
            segments.push(ConflictSegment::Text(join_lines(&lines[text_start..])));
        }
        if segments.is_empty() && !raw.is_empty() {
            segments.push(ConflictSegment::Text(raw.to_string()));
        }
        Self { segments }
    }

    pub fn blocks(&self) -> Vec<&ConflictBlock> {
        self.segments
            .iter()
            .filter_map(|s| match s {
                ConflictSegment::Block(b) => Some(b),
                _ => None,
            })
            .collect()
    }

    pub fn block(&self, index: usize) -> Option<&ConflictBlock> {
        self.blocks().into_iter().find(|b| b.index == index)
    }

    pub fn block_count(&self) -> usize {
        self.blocks().len()
    }

    pub fn segments(&self) -> &[ConflictSegment] {
        &self.segments
    }

    pub fn is_diff3(&self) -> bool {
        self.blocks().iter().any(|b| b.base.is_some())
    }

    /// Marcadores que siguen presentes (bloques sin resolver o texto con marcadores sueltos).
    ///
    /// Una línea de `=` sin ningún otro marcador suelto es el subrayado de un título (Markdown,
    /// reStructuredText), no un separador olvidado.
    pub fn remaining_markers(&self) -> Vec<ConflictMarkerKind> {
        let only_underlines = !self.segments.iter().any(|segment| match segment {
            ConflictSegment::Block(_) => false,
            ConflictSegment::Text(text) => text
                .split_inclusive('\n')
                .filter_map(marker_kind)
                .any(|kind| kind != ConflictMarkerKind::Separator),
        });
        let mut found = Vec::new();
        for segment in &self.segments {
            match segment {
                ConflictSegment::Block(block) => {
                    found.push(ConflictMarkerKind::Ours);
                    if block.base.is_some() {
                        found.push(ConflictMarkerKind::Base);
                    }
                    found.push(ConflictMarkerKind::Separator);
                    found.push(ConflictMarkerKind::Theirs);
                }
                ConflictSegment::Text(text) => {
                    for line in text.split_inclusive('\n') {
                        if let Some(kind) = marker_kind(line)
                            && !(only_underlines && kind == ConflictMarkerKind::Separator)
                        {
                            found.push(kind);
                        }
                    }
                }
            }
        }
        found
    }

    /// `true` si aún hay cualquier marcador (incluido `|||||||`).
    pub fn has_markers(&self) -> bool {
        !self.remaining_markers().is_empty()
    }

    /// Aplica las resoluciones indicadas. Los bloques sin resolución conservan sus marcadores.
    pub fn render(&self, resolutions: &[BlockResolution]) -> String {
        let mut out = String::new();
        for segment in &self.segments {
            match segment {
                ConflictSegment::Text(text) => out.push_str(text),
                ConflictSegment::Block(block) => {
                    match resolutions.iter().find(|r| r.index == block.index) {
                        Some(r) => out.push_str(&block.resolve(&r.choice)),
                        None => out.push_str(&block.raw),
                    }
                }
            }
        }
        out
    }
}

/// Devuelve el bloque que empieza en `start` y el índice de la línea siguiente.
///
/// `None` si está incompleto o si hay más de un separador posible (un título subrayado con tantos
/// `=` como el marcador): adivinar cuál es borraría parte de un lado, así que se deja como texto
/// para editarlo a mano.
fn parse_block(lines: &[&str], start: usize, index: usize) -> Option<(ConflictBlock, usize)> {
    let (size, ours_label) = marker(lines[start], '<')?;
    let mut base_start = None;
    let mut separator = None;
    let mut end = start + 1;
    let theirs_label = loop {
        let line = lines.get(end)?;
        if let Some(label) = marker_of_size(line, '>', size) {
            break label;
        }
        if marker_of_size(line, '<', size).is_some() {
            return None;
        }
        if is_separator(line, size) {
            if separator.replace(end).is_some() {
                return None;
            }
        } else if separator.is_none()
            && base_start.is_none()
            && marker_of_size(line, '|', size).is_some()
        {
            base_start = Some(end);
        }
        end += 1;
    };
    let separator = separator?;
    let ours = join_lines(&lines[start + 1..base_start.unwrap_or(separator)]);
    let (base, base_label) = match base_start {
        Some(b) => (
            Some(join_lines(&lines[b + 1..separator])),
            Some(label_or(marker_of_size(lines[b], '|', size)?, "base")),
        ),
        None => (None, None),
    };
    let theirs = join_lines(&lines[separator + 1..end]);
    let raw = join_lines(&lines[start..=end]);
    Some((
        ConflictBlock {
            index,
            ours,
            theirs,
            base,
            ours_label: label_or(ours_label, "ours"),
            theirs_label: label_or(theirs_label, "theirs"),
            base_label,
            start_line: start as u32 + 1,
            end_line: end as u32 + 1,
            raw,
        },
        end + 1,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_WAY: &str =
        "linea 1\n<<<<<<< HEAD\nnuestro\n=======\nsuyo\n>>>>>>> feature\nlinea 2\n";

    #[test]
    fn f_07_2_parsea_un_bloque_de_dos_vias_y_conserva_el_contexto() {
        let file = ConflictFile::parse(TWO_WAY);
        assert_eq!(file.block_count(), 1);
        let block = &file.blocks()[0];
        assert_eq!(block.ours(), "nuestro\n");
        assert_eq!(block.theirs(), "suyo\n");
        assert_eq!(block.base(), None);
        assert_eq!(block.ours_label(), "HEAD");
        assert_eq!(block.theirs_label(), "feature");
        assert_eq!((block.start_line(), block.end_line()), (2, 6));
        assert!(!file.is_diff3());
        assert!(file.has_markers());
        assert_eq!(
            file.segments()[0],
            ConflictSegment::Text("linea 1\n".into())
        );
        assert_eq!(
            file.segments()[2],
            ConflictSegment::Text("linea 2\n".into())
        );
        assert_eq!(file.render(&[]), TWO_WAY);
    }

    #[test]
    fn f_07_2_parsea_diff3_con_base() {
        let raw = "<<<<<<< HEAD\nuno\n||||||| base\ncero\n=======\ndos\n>>>>>>> rama\n";
        let file = ConflictFile::parse(raw);
        let block = &file.blocks()[0];
        assert_eq!(block.ours(), "uno\n");
        assert_eq!(block.base(), Some("cero\n"));
        assert_eq!(block.theirs(), "dos\n");
        assert_eq!(block.base_label(), Some("base"));
        assert!(file.is_diff3());
        assert!(file.remaining_markers().contains(&ConflictMarkerKind::Base));
    }

    #[test]
    fn f_07_2_resuelve_aceptando_un_lado_ambos_o_texto() {
        let file = ConflictFile::parse(TWO_WAY);
        let render = |choice| file.render(&[BlockResolution::new(0, choice)]);
        assert_eq!(render(ConflictChoice::Ours), "linea 1\nnuestro\nlinea 2\n");
        assert_eq!(render(ConflictChoice::Theirs), "linea 1\nsuyo\nlinea 2\n");
        assert_eq!(
            render(ConflictChoice::BothOursFirst),
            "linea 1\nnuestro\nsuyo\nlinea 2\n"
        );
        assert_eq!(
            render(ConflictChoice::BothTheirsFirst),
            "linea 1\nsuyo\nnuestro\nlinea 2\n"
        );
        assert_eq!(
            render(ConflictChoice::Custom("elegido\n".into())),
            "linea 1\nelegido\nlinea 2\n"
        );
    }

    #[test]
    fn f_07_2_varios_bloques_y_resoluciones_parciales() {
        let raw = "a\n<<<<<<< HEAD\n1\n=======\n2\n>>>>>>> x\nb\n<<<<<<< HEAD\n3\n=======\n4\n>>>>>>> x\nc\n";
        let file = ConflictFile::parse(raw);
        assert_eq!(file.block_count(), 2);
        assert_eq!(file.blocks()[1].index(), 1);
        let out = file.render(&[BlockResolution::new(1, ConflictChoice::Theirs)]);
        assert!(out.contains("<<<<<<< HEAD\n1\n======="));
        assert!(out.contains("b\n4\nc\n"));
        assert!(file.has_markers());
        let all = file.render(&[
            BlockResolution::new(0, ConflictChoice::Ours),
            BlockResolution::new(1, ConflictChoice::Theirs),
        ]);
        assert_eq!(all, "a\n1\nb\n4\nc\n");
        assert!(!ConflictFile::parse(&all).has_markers());
    }

    #[test]
    fn f_07_2_un_marcador_roto_se_conserva_como_texto() {
        let raw = "a\n<<<<<<< HEAD\nsin cierre\n";
        let file = ConflictFile::parse(raw);
        assert_eq!(file.block_count(), 0);
        assert_eq!(file.render(&[]), raw);
        assert!(file.has_markers());
    }

    #[test]
    fn f_07_2_detecta_marcadores_sueltos_incluso_sin_bloques() {
        let file = ConflictFile::parse("a\n=======\nb\n>>>>>>> rama\n");
        assert!(file.blocks().is_empty());
        assert!(file.has_markers());
        assert_eq!(
            file.remaining_markers(),
            vec![ConflictMarkerKind::Separator, ConflictMarkerKind::Theirs]
        );
    }

    #[test]
    fn f_07_2_un_subrayado_dentro_del_bloque_no_es_el_separador() {
        let raw = "Intro\n<<<<<<< HEAD\nTitulo A\n==========\ntexto nuestro\n=======\n\
                   Titulo B\n==========\ntexto suyo\n>>>>>>> feat\nfin\n";
        let file = ConflictFile::parse(raw);
        let render = |choice| file.render(&[BlockResolution::new(0, choice)]);
        assert_eq!(
            render(ConflictChoice::Ours),
            "Intro\nTitulo A\n==========\ntexto nuestro\nfin\n"
        );
        assert_eq!(
            render(ConflictChoice::Theirs),
            "Intro\nTitulo B\n==========\ntexto suyo\nfin\n"
        );
    }

    #[test]
    fn f_07_5_un_titulo_subrayado_no_impide_marcar_el_archivo_resuelto() {
        for raw in [
            "Titulo\n========\ntexto\n",
            "Install\n=======\ntexto\n",
            "Cita\n>>>>>>>>texto\n",
        ] {
            assert!(!ConflictFile::parse(raw).has_markers(), "{raw}");
        }
    }

    #[test]
    fn f_07_2_dos_separadores_posibles_no_se_adivinan() {
        // «Install» subrayado con siete `=`: no se sabe cuál separa; elegir mal borraría texto.
        let raw = "<<<<<<< HEAD\nInstall\n=======\nnuestro\n=======\nsuyo\n>>>>>>> x\n";
        let file = ConflictFile::parse(raw);
        assert_eq!(file.block_count(), 0);
        assert!(file.has_markers());
        assert_eq!(file.render(&[]), raw);
    }

    #[test]
    fn f_07_2_respeta_el_tamano_de_marcador_del_repositorio() {
        // `conflict-marker-size=10` en `.gitattributes`.
        let raw = "<<<<<<<<<< HEAD\nInstall\n=======\nnuestro\n==========\nsuyo\n>>>>>>>>>> x\n";
        let file = ConflictFile::parse(raw);
        assert_eq!(file.block_count(), 1);
        assert_eq!(file.blocks()[0].ours(), "Install\n=======\nnuestro\n");
        assert_eq!(file.blocks()[0].theirs(), "suyo\n");
    }

    #[test]
    fn f_07_2_conserva_crlf_y_ficheros_sin_salto_final() {
        let raw = "a\r\n<<<<<<< HEAD\r\nuno\r\n=======\r\ndos\r\n>>>>>>> x\r\nfin";
        let file = ConflictFile::parse(raw);
        let out = file.render(&[BlockResolution::new(0, ConflictChoice::Ours)]);
        assert_eq!(out, "a\r\nuno\r\nfin");
        assert_eq!(file.render(&[]), raw);
    }

    #[test]
    fn f_07_2_sin_conflictos_no_hay_marcadores() {
        let file = ConflictFile::parse("hola\nmundo\n");
        assert_eq!(file.block_count(), 0);
        assert!(!file.has_markers());
        assert_eq!(file.render(&[]), "hola\nmundo\n");
        assert_eq!(
            file.segments(),
            &[ConflictSegment::Text("hola\nmundo\n".into())]
        );
    }

    #[test]
    fn f_07_2_ambos_lados_sin_salto_final_no_se_pegan() {
        let block = ConflictBlock {
            index: 0,
            ours: "uno".into(),
            theirs: "dos".into(),
            base: None,
            ours_label: "o".into(),
            theirs_label: "t".into(),
            base_label: None,
            start_line: 1,
            end_line: 4,
            raw: String::new(),
        };
        assert_eq!(
            block.resolve(&ConflictChoice::BothOursFirst),
            "uno\ndos".to_string()
        );
    }
}
