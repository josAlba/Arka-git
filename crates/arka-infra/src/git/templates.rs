//! Plantillas de `.gitignore` y licencias para el asistente de nuevo repositorio (F-01).

use arka_contract::LicenseKind;

/// Plantillas de `.gitignore` disponibles (nombre → contenido).
pub const GITIGNORE_TEMPLATES: &[(&str, &str)] = &[
    (
        "Node",
        "node_modules/\ndist/\nbuild/\ncoverage/\n.env\n.env.*\n!.env.example\nnpm-debug.log*\n.DS_Store\n",
    ),
    (
        "Python",
        "__pycache__/\n*.py[cod]\n.venv/\nvenv/\n.env\ndist/\nbuild/\n*.egg-info/\n.pytest_cache/\n.DS_Store\n",
    ),
    (
        "Java",
        "target/\nbuild/\n.gradle/\n*.class\n*.jar\n.idea/\n*.iml\n.DS_Store\n",
    ),
    ("Go", "bin/\n*.exe\n*.test\n*.out\nvendor/\n.DS_Store\n"),
    ("Rust", "target/\n**/*.rs.bk\n.DS_Store\n"),
    ("PHP", "vendor/\n.env\n.phpunit.result.cache\n.DS_Store\n"),
    ("DotNet", "bin/\nobj/\n*.user\n.vs/\n.DS_Store\n"),
];

pub fn gitignore_template(name: &str) -> Option<&'static str> {
    GITIGNORE_TEMPLATES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

const MIT: &str = r#"MIT License

Copyright (c) {year} {author}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"#;

pub fn license_text(kind: LicenseKind, author: &str, year: i32) -> String {
    let (name, url) = match kind {
        LicenseKind::Mit => {
            return MIT
                .replace("{year}", &year.to_string())
                .replace("{author}", author);
        }
        LicenseKind::Apache2 => ("Apache-2.0", "https://www.apache.org/licenses/LICENSE-2.0"),
        LicenseKind::Gpl3 => ("GPL-3.0", "https://www.gnu.org/licenses/gpl-3.0.html"),
    };
    format!(
        "Copyright {year} {author}\n\nLicensed under the {name} license. See {url} for the full license text.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licencias_con_autor_y_anio() {
        let mit = license_text(LicenseKind::Mit, "Ana", 2026);
        assert!(mit.starts_with("MIT License\n\nCopyright (c) 2026 Ana\n"));
        assert_eq!(
            license_text(LicenseKind::Gpl3, "Ana", 2026),
            "Copyright 2026 Ana\n\nLicensed under the GPL-3.0 license. See https://www.gnu.org/licenses/gpl-3.0.html for the full license text.\n"
        );
    }

    #[test]
    fn plantillas_por_nombre() {
        assert!(gitignore_template("Rust").is_some_and(|t| t.contains("target/")));
        assert!(gitignore_template("Cobol").is_none());
    }
}
