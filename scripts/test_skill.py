import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class SkillGenerationTests(unittest.TestCase):
    def test_generated_skill_matches_source_and_drift_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for path in ["scripts", "rust/xyz-axi/src", "skills/xiaoyuzhou"]:
                (root / path).mkdir(parents=True)
            (root / "scripts/skill.py").write_bytes((ROOT / "scripts/skill.py").read_bytes())
            source = ROOT / "rust/xyz-axi/src/skill_guidance.md"
            (root / "rust/xyz-axi/src/skill_guidance.md").write_bytes(source.read_bytes())
            script = root / "scripts/skill.py"
            generate = subprocess.run([sys.executable, str(script)], capture_output=True)
            self.assertEqual(generate.returncode, 0, generate.stderr)
            target = root / "skills/xiaoyuzhou/SKILL.md"
            # The approved one-install Skill must use its own launcher.
            skill = target.read_text(encoding="utf-8")
            self.assertIn("`node <skill-dir>/scripts/run.mjs auth login --help`", skill)
            self.assertNotIn("`xyz-axi", skill)
            self.assertIn("`xyz-axi auth login --help`", source.read_text(encoding="utf-8"))
            check = subprocess.run([sys.executable, str(script), "--check"], capture_output=True)
            self.assertEqual(check.returncode, 0, check.stderr)
            target.write_bytes(target.read_bytes() + b"\ndrift\n")
            stale = subprocess.run([sys.executable, str(script), "--check"], capture_output=True)
            self.assertEqual(stale.returncode, 1)
            self.assertIn(b"Skill is stale", stale.stderr)


if __name__ == "__main__":
    unittest.main()
