//! Ignorar desde Cambios y editor de reglas (F-27).

use serde::{Deserialize, Serialize};

/// F-27: qué regla generar a partir de una ruta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IgnoreKindDto {
    /// Solo ese archivo o carpeta (`/ruta`).
    File,
    /// Todos los `*.ext` del repositorio.
    Extension,
    /// La carpeta que lo contiene (`/carpeta/`).
    Folder,
}

/// F-27: dónde se escribe la regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IgnoreTargetDto {
    /// `.gitignore` de la raíz (se comparte con el equipo al hacer commit).
    Gitignore,
    /// `.git/info/exclude` (solo en este clon).
    Exclude,
    /// F-27.2: `.gitignore` de la carpeta que contiene lo que se ignora (regla relativa a ella).
    FolderGitignore,
}

/// F-27.2: regla que ya ignora una ruta (`git check-ignore -v`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreRuleDto {
    /// Archivo de la regla (`.gitignore`, `web/.gitignore`, `.git/info/exclude`, global…).
    pub file: String,
    pub line: u32,
    pub pattern: String,
}

/// F-27: vista previa de la regla antes de confirmar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnorePreviewDto {
    /// Línea que se añadirá.
    pub pattern: String,
    /// Archivo destino relativo a la raíz (`.gitignore`, `.git/info/exclude`).
    pub file: String,
    /// La regla ya existe: no se añade nada.
    pub already_present: bool,
    /// La ruta ya está bajo seguimiento: ignorarla no basta sin `git rm --cached`.
    pub tracked: bool,
    /// Ruta a la que se aplicaría `git rm --cached -r` (el archivo o la carpeta).
    pub affected: String,
    /// F-27.2: la ruta ya está ignorada por esta regla.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_by: Option<IgnoreRuleDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcIgnorePreview {
    pub repo: String,
    pub path: String,
    pub kind: IgnoreKindDto,
    pub target: IgnoreTargetDto,
}
message!(
    VcIgnorePreview,
    "vc.ignore.preview",
    Query,
    IgnorePreviewDto
);

/// F-27: añade la regla (si no estaba) y, con `untrack`, `git rm --cached -r -- <ruta>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IgnorePath {
    pub repo: String,
    pub path: String,
    pub kind: IgnoreKindDto,
    pub target: IgnoreTargetDto,
    #[serde(default)]
    pub untrack: bool,
}
message!(IgnorePath, "vc.ignore.add", Command, ());

/// F-27.3: contenido de un `.gitignore` / `.gitattributes` para el editor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesFileDto {
    /// Ruta relativa a la raíz.
    pub file: String,
    /// Texto exacto (comentarios y líneas en blanco incluidos); vacío si no existe.
    pub content: String,
    /// El archivo existe; si no, guardarlo lo crea.
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRulesFile {
    pub repo: String,
    /// `.gitignore`, `web/.gitignore`, `.gitattributes`…
    pub file: String,
}
message!(VcRulesFile, "vc.rules.file", Query, RulesFileDto);

/// F-27.3: guarda exactamente el texto escrito (crea el archivo si falta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRulesFile {
    pub repo: String,
    pub file: String,
    pub content: String,
}
message!(SaveRulesFile, "vc.rules.save", Command, ());

/// F-27.3: archivos a los que se aplica un patrón del editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulePreviewDto {
    /// Número de línea (desde 1).
    pub line: u32,
    pub pattern: String,
    /// `!patrón` (vuelve a incluir).
    #[serde(default)]
    pub negated: bool,
    /// Archivos (con seguimiento o no) que casan, relativos a la raíz.
    #[serde(default)]
    pub matches: Vec<String>,
    /// Hay más archivos de los que se listan.
    #[serde(default)]
    pub more: bool,
}

/// F-27.3: vista previa del texto del editor (aún sin guardar).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRulesPreview {
    pub repo: String,
    pub file: String,
    pub content: String,
}
message!(
    VcRulesPreview,
    "vc.rules.preview",
    Query,
    Vec<RulePreviewDto>
);

/// F-27.4: archivos con seguimiento que las reglas actuales ignoran.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedIgnoredDto {
    pub paths: Vec<String>,
    #[serde(default)]
    pub more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcTrackedIgnored {
    pub repo: String,
}
message!(
    VcTrackedIgnored,
    "vc.ignore.trackedIgnored",
    Query,
    TrackedIgnoredDto
);

/// F-27.4: `git rm --cached -r -- <rutas>` (deja de seguirlas sin borrarlas del disco).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackPaths {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(UntrackPaths, "vc.ignore.untrack", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_27_ignorar_serializa_en_camel_case() {
        let preview = IgnorePreviewDto {
            pattern: "*.log".into(),
            file: ".git/info/exclude".into(),
            already_present: false,
            tracked: true,
            affected: "logs/a.log".into(),
            ignored_by: Some(IgnoreRuleDto {
                file: "web/.gitignore".into(),
                line: 3,
                pattern: "*.log".into(),
            }),
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(json["alreadyPresent"], false);
        assert_eq!(json["tracked"], true);
        assert_eq!(json["ignoredBy"]["file"], "web/.gitignore");
        let folder: IgnoreTargetDto = serde_json::from_str(r#""folder-gitignore""#).unwrap();
        assert_eq!(folder, IgnoreTargetDto::FolderGitignore);
        let rule = RulePreviewDto {
            line: 2,
            pattern: "dist/".into(),
            negated: false,
            matches: vec!["dist/app.js".into()],
            more: true,
        };
        assert_eq!(serde_json::to_value(&rule).unwrap()["more"], true);
        let untrack: UntrackPaths =
            serde_json::from_str(r#"{"repo":"/r","paths":["a","b"]}"#).unwrap();
        assert_eq!(untrack.paths.len(), 2);
        assert_eq!(VcTrackedIgnored::TYPE, "vc.ignore.trackedIgnored");
        let add: IgnorePath = serde_json::from_str(
            r#"{"repo":"/r","path":"a.log","kind":"extension","target":"exclude"}"#,
        )
        .unwrap();
        assert_eq!(add.kind, IgnoreKindDto::Extension);
        assert_eq!(add.target, IgnoreTargetDto::Exclude);
        assert!(!add.untrack);
    }
}
