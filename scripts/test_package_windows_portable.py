"""Run on any host with Python: python scripts/test_package_windows_portable.py."""
import importlib.util
import io
import unittest
import zipfile
from pathlib import Path

spec = importlib.util.spec_from_file_location("portable", Path(__file__).with_name("package-windows-portable.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)


class PortableTest(unittest.TestCase):
    def test_deterministic_and_every_entry_is_readable(self):
        a = {"licenses/a/LICENSE": b"license", "apio-graph.exe": b"test"}
        mod.audit_content(a)
        payload = mod.archive(a)
        self.assertEqual(payload, mod.archive(dict(reversed(list(a.items())))))
        with zipfile.ZipFile(io.BytesIO(payload)) as z:
            self.assertEqual(a, {name: z.read(name) for name in z.namelist()})

    def test_rejects_unsafe_paths_and_case_collisions(self):
        for p in ("../secret", "/extra", "C:/path", "nested\\notes", ".env",
                  "x/AppData/x", "x/debug.pdb", ".git/config", "example.aph", "a//b", "CON.txt"):
            with self.subTest(path=p), self.assertRaises(ValueError):
                mod.audit_content({p: b"test"})
        with self.assertRaisesRegex(ValueError, "case-colliding"):
            mod.audit_content({"licenses/A": b"x", "licenses/a": b"x"})

    def test_redacts_diagnostic_content_for_path_or_credential_marker(self):
        for d in ("C:\\Users\\example\\AppData", "F:/ap154p/target", "ghp_"+"X"*36):
            for encoding in ("ascii", "utf-16le"):
                with self.subTest(encoding=encoding), self.assertRaises(ValueError) as e:
                    mod.audit_content({"apio-graph.exe": b"!" + d.encode(encoding)})
                self.assertNotIn(d, str(e.exception))
        mod.audit_content({"apio-graph.exe": b"/build-user/.cargo/registry;/apio-graph/src-tauri"})


if __name__ == "__main__":
    unittest.main()
