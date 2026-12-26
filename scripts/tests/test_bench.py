"""bench.sh borra al terminar los clones que ha creado, nunca los que ya estaban."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "bench.sh"
GIT = '''#!/usr/bin/env bash
if [ "$1" = clone ]; then mkdir -p "${@: -1}/.git"; fi
'''


class BenchTest(unittest.TestCase):
    def bench(self, repos, **env):
        """Ejecuta una copia del script con git, cargo y arka-bench simulados."""
        root = repos.parent / "arka"
        (root / "scripts").mkdir(parents=True)
        shutil.copy(SCRIPT, root / "scripts")
        (root / "Cargo.toml").write_text('version = "1.0.0"\n')
        mocks = repos.parent / "bin"
        mocks.mkdir()
        target = repos.parent / "target" / "release"
        target.mkdir(parents=True)
        for path, body in (
            (mocks / "git", GIT), (mocks / "cargo", "#!/bin/sh\n"),
            (mocks / "rustc", "#!/bin/sh\n"), (mocks / "hyperfine", "#!/bin/sh\n"),
            (target / "arka-bench", "#!/bin/sh\necho tabla\n"),
        ):
            path.write_text(body)
            path.chmod(0o755)
        return subprocess.run(
            ["bash", root / "scripts" / "bench.sh", repos],
            env={
                **os.environ, "PATH": f"{mocks}{os.pathsep}{os.environ['PATH']}",
                "CARGO_TARGET_DIR": str(target.parent), "BENCH_REPOS": "git rust", **env,
            },
            capture_output=True, text=True, check=False,
        )

    def test_conserva_los_repositorios_que_ya_existian(self):
        with tempfile.TemporaryDirectory() as tmp:
            repos = Path(tmp) / "src"
            (repos / "git" / ".git").mkdir(parents=True)
            (repos / "git" / "trabajo.txt").write_text("sin commit")

            result = self.bench(repos)

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((repos / "git" / "trabajo.txt").exists())
            self.assertFalse((repos / "rust").exists(), "el clon propio sí se borra")

    def test_keep_repos_conserva_todo(self):
        with tempfile.TemporaryDirectory() as tmp:
            repos = Path(tmp) / "src"
            result = self.bench(repos, KEEP_REPOS="1")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((repos / "rust").exists())


if __name__ == "__main__":
    unittest.main()
