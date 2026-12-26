"""Decisiones de release.yml: versión, CI verde, borrador, artefactos y manifiesto del updater."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SCRIPTS = Path(__file__).resolve().parents[1]
INSTALLERS = [
    "Arka-Git-1.2.3-linux-aarch64.AppImage",
    "Arka-Git-1.2.3-linux-aarch64.rpm",
    "Arka-Git-1.2.3-linux-amd64.deb",
    "Arka-Git-1.2.3-linux-arm64.deb",
    "Arka-Git-1.2.3-linux-x86_64.AppImage",
    "Arka-Git-1.2.3-linux-x86_64.rpm",
    "Arka-Git-1.2.3-mac-arm64.dmg",
    "Arka-Git-1.2.3-mac-x64.dmg",
    "Arka-Git-1.2.3-win-setup-arm64.exe",
    "Arka-Git-1.2.3-win-setup-x64.exe",
]
UPDATER = [
    "Arka-Git-1.2.3-mac-arm64.app.tar.gz",
    "Arka-Git-1.2.3-mac-x64.app.tar.gz",
]
SIGNATURES = [
    "Arka-Git-1.2.3-linux-aarch64.AppImage.sig",
    "Arka-Git-1.2.3-linux-x86_64.AppImage.sig",
    "Arka-Git-1.2.3-mac-arm64.app.tar.gz.sig",
    "Arka-Git-1.2.3-mac-x64.app.tar.gz.sig",
    "Arka-Git-1.2.3-win-setup-arm64.exe.sig",
    "Arka-Git-1.2.3-win-setup-x64.exe.sig",
]


class ScriptTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.log = self.tmp / "calls"

    def run_script(self, name, *args, **env):
        return subprocess.run(
            ["bash", SCRIPTS / name, *map(str, args)],
            env={
                "PATH": str(self.tmp / "bin") + os.pathsep + os.environ["PATH"],
                "LOG": str(self.log),
                **env,
            },
            capture_output=True, text=True, check=False,
        )

    def mock_gh(self, body):
        (self.tmp / "bin").mkdir(exist_ok=True)
        gh = self.tmp / "bin" / "gh"
        gh.write_text('#!/usr/bin/env bash\necho "$*" >> "$LOG"\n' + body)
        gh.chmod(0o755)

    def calls(self):
        return self.log.read_text().splitlines() if self.log.exists() else []

    def files(self, names):
        folder = self.tmp / "dist"
        folder.mkdir(exist_ok=True)
        for name in names:
            (folder / name).write_text("contenido\n")
        return folder


class ReleaseVersionTest(ScriptTest):
    def version(self, ref_type, ref_name):
        cargo = self.tmp / "Cargo.toml"
        cargo.write_text('[workspace.package]\nversion = "1.2.3"\nedition = "2024"\n')
        return self.run_script("release-version.sh", ref_type, ref_name, cargo)

    def test_tag_de_la_misma_version(self):
        result = self.version("tag", "v1.2.3")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "tag=v1.2.3\nversion=1.2.3\n")

    def test_tag_que_no_coincide_con_cargo_falla(self):
        result = self.version("tag", "v1.3.0")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("1.2.3", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_lanzada_a_mano_sobre_una_rama_usa_la_version_de_cargo(self):
        for branch in ("release/1.2.3", "vieja-rama"):
            result = self.version("branch", branch)
            self.assertEqual(result.stdout, "tag=v1.2.3\nversion=1.2.3\n")


class EnsureDraftTest(ScriptTest):
    def ensure(self, view):
        self.mock_gh(f'if [ "$2" = view ]; then {view}; fi\n')
        return self.run_script("ensure-draft.sh", "v1.2.3", "1.2.3")

    def test_reutiliza_el_borrador(self):
        self.assertEqual(self.ensure("echo true").returncode, 0)
        self.assertEqual(len(self.calls()), 1)

    def test_no_toca_una_release_publicada(self):
        result = self.ensure("echo false")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("publicada", result.stderr)
        self.assertEqual(len(self.calls()), 1)

    def test_crea_el_borrador_si_no_existe(self):
        result = self.ensure('echo "release not found" >&2; exit 1')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertRegex(self.calls()[1], r"^release create v1\.2\.3 --draft ")

    def test_un_fallo_de_red_no_crea_otro_borrador(self):
        result = self.ensure('echo "HTTP 502" >&2; exit 1')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(self.calls()), 1)


class RequireCiTest(ScriptTest):
    def require(self, *responses, attempts="1"):
        """Cada respuesta es la lista de ejecuciones que devuelve la API en un sondeo."""
        for i, runs in enumerate(responses):
            (self.tmp / f"r{i}.json").write_text(json.dumps({"workflow_runs": runs}))
        last = len(responses) - 1
        self.mock_gh(
            f'n=$(($(wc -l < "$LOG") - 1)); [ "$n" -gt {last} ] && n={last}\n'
            f'cat "{self.tmp}/r$n.json"\n'
        )
        return self.run_script(
            "require-ci.sh", "o/r", "abc", "ci.yml", "e2e.yml",
            CI_POLL_SECONDS="0", CI_ATTEMPTS=attempts,
        )

    @staticmethod
    def run_of(workflow, conclusion, number=1, status="completed"):
        return {
            "path": f".github/workflows/{workflow}", "run_number": number,
            "status": status, "conclusion": conclusion, "html_url": "https://x",
        }

    def test_exige_todos_los_workflows_en_verde(self):
        ok = [self.run_of("ci.yml", "success"), self.run_of("e2e.yml", "success")]
        self.assertEqual(self.require(ok).returncode, 0)
        self.assertIn("head_sha=abc", self.calls()[0])

    def test_un_workflow_en_rojo_o_cancelado_falla_sin_esperar(self):
        for conclusion in ("failure", "cancelled", "timed_out"):
            self.log.unlink(missing_ok=True)
            runs = [self.run_of("ci.yml", "success"), self.run_of("e2e.yml", conclusion)]
            result = self.require(runs, attempts="5")
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("e2e.yml", result.stderr)
            self.assertEqual(len(self.calls()), 1)

    def test_cuenta_la_ejecucion_mas_reciente(self):
        runs = [
            self.run_of("ci.yml", "failure", 1), self.run_of("ci.yml", "success", 2),
            self.run_of("e2e.yml", "success"),
        ]
        self.assertEqual(self.require(runs).returncode, 0)

    def test_espera_a_que_terminen(self):
        ci = self.run_of("ci.yml", "success")
        running = self.run_of("e2e.yml", None, status="in_progress")
        done = self.run_of("e2e.yml", "success")
        self.assertEqual(self.require([ci, running], [ci, done], attempts="5").returncode, 0)
        self.assertEqual(len(self.calls()), 2)

    def test_sin_ejecuciones_agota_los_intentos_y_falla(self):
        result = self.require([self.run_of("ci.yml", "success")], attempts="3")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("e2e.yml", result.stderr)
        self.assertEqual(len(self.calls()), 3)


class CheckArtifactsTest(ScriptTest):
    def test_sin_updater_bastan_los_instaladores(self):
        folder = self.files(INSTALLERS)
        result = self.run_script("check-artifacts.sh", "1.2.3", folder, "0")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_con_updater_exige_todas_las_firmas(self):
        folder = self.files(INSTALLERS + UPDATER + SIGNATURES)
        self.assertEqual(self.run_script("check-artifacts.sh", "1.2.3", folder, "1").returncode, 0)
        for name in UPDATER + SIGNATURES:
            (folder / name).unlink()
            result = self.run_script("check-artifacts.sh", "1.2.3", folder, "1")
            self.assertNotEqual(result.returncode, 0, name)
            self.assertIn(name, result.stderr)
            (folder / name).write_text("contenido\n")

    def test_un_instalador_ausente_o_vacio_falla(self):
        folder = self.files(INSTALLERS)
        (folder / INSTALLERS[0]).write_text("")
        result = self.run_script("check-artifacts.sh", "1.2.3", folder, "0")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(INSTALLERS[0], result.stderr)


class UpdaterManifestTest(ScriptTest):
    def manifest(self, names):
        return self.run_script(
            "updater-manifest.sh", "1.2.3", "v1.2.3", "o/r", self.files(names))

    def test_todas_las_plataformas(self):
        result = self.manifest(SIGNATURES)
        self.assertEqual(result.returncode, 0, result.stderr)
        manifest = json.loads(result.stdout)
        self.assertEqual(manifest["version"], "1.2.3")
        self.assertEqual(len(manifest["platforms"]), 12)
        self.assertEqual(
            manifest["platforms"]["darwin-aarch64"]["url"],
            "https://github.com/o/r/releases/download/v1.2.3/Arka-Git-1.2.3-mac-arm64.app.tar.gz")

    def test_un_manifiesto_parcial_es_un_error(self):
        result = self.manifest(SIGNATURES[1:])
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertIn(SIGNATURES[0], result.stderr)

    def test_sin_firmas_sale_con_3(self):
        self.assertEqual(self.manifest([]).returncode, 3)


if __name__ == "__main__":
    unittest.main()
