"""Los workflows solo usan acciones fijadas por SHA: un tag se puede mover a otro código."""
from pathlib import Path
import re
import unittest


WORKFLOWS = Path(__file__).resolve().parents[3] / ".github" / "workflows"
PINNED = re.compile(r"^[\w.-]+/[\w./-]+@[0-9a-f]{40} # \S+$")


class PinnedActionsTest(unittest.TestCase):
    def test_acciones_fijadas_por_sha_con_su_version(self):
        loose = [
            f"{path.name}: {action}"
            for path in sorted(WORKFLOWS.glob("*.yml"))
            for action in re.findall(r"^\s*(?:- )?uses: (.+?)\s*$", path.read_text("utf-8"), re.M)
            if not action.startswith("./") and not PINNED.match(action)
        ]
        self.assertEqual(loose, [])


if __name__ == "__main__":
    unittest.main()
