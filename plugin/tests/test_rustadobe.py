"""Unit tests for the rustadobe plugin's pure logic (stdlib only)."""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

_PLUGIN_DIR = Path(__file__).resolve().parent.parent


def _load_logic():
    name = "rustadobe_plugin_test"
    if name in sys.modules:
        return sys.modules[name]
    spec = importlib.util.spec_from_file_location(name, _PLUGIN_DIR / "rustadobe_plugin.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("rustadobe: rustadobe_plugin.py not found")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


logic = _load_logic()


class AppValidationTests(unittest.TestCase):
    def test_all_19_apps_known(self):
        self.assertEqual(len(logic.APPS), 19)
        for app in logic.APPS:
            self.assertEqual(logic.normalize_app(app), app)

    def test_aliases_resolve(self):
        self.assertEqual(logic.normalize_app("cad"), "cadcraft")
        self.assertEqual(logic.normalize_app("TEXTURE"), "texturecraft")
        self.assertEqual(logic.normalize_app("craft"), "craft-anything")

    def test_unknown_or_flag_like_app_rejected(self):
        for bad in ("nope", "--help", "", "cadcraft;rm", None):
            with self.assertRaises(ValueError):
                logic.normalize_app(bad)


class SlashParsingTests(unittest.TestCase):
    def test_apps(self):
        self.assertEqual(logic.parse_slash("apps"), ["apps", "--json"])

    def test_methods(self):
        self.assertEqual(logic.parse_slash("methods texture"), ["methods", "texturecraft"])

    def test_call_with_params(self):
        self.assertEqual(
            logic.parse_slash('call photo engine.execute --params {"command":"file.new"}'),
            ["call", "photocraft", "engine.execute", "--params", '{"command":"file.new"}', "--json"],
        )

    def test_call_bare(self):
        self.assertEqual(logic.parse_slash("call cad ping"), ["call", "cadcraft", "ping", "--json"])

    def test_run(self):
        self.assertEqual(
            logic.parse_slash('run texture project.inspect --args {"a":1}'),
            ["run", "texturecraft", "project.inspect", "--args", '{"a":1}', "--json"],
        )

    def test_open(self):
        self.assertEqual(
            logic.parse_slash("open texture --port 4630 --display :97 --write-root /tmp/out"),
            ["open", "texturecraft", "--port", "4630", "--display", ":97", "--write-root", "/tmp/out"],
        )

    def test_shot(self):
        self.assertEqual(
            logic.parse_slash("shot texture --out /tmp/shot.png"),
            ["shot", "texturecraft", "--out", "/tmp/shot.png"],
        )
        with self.assertRaises(ValueError):
            logic.parse_slash("shot texture --out /etc/passwd")

    def test_cli(self):
        self.assertEqual(
            logic.parse_slash("cli pdfcraft -- info doc.pdf"),
            ["cli", "pdfcraft", "--", "info", "doc.pdf"],
        )

    def test_bad_inputs_raise(self):
        for raw in ("", "help", "bogus", "call cad", "methods", "open", "run cad"):
            with self.assertRaises(ValueError):
                logic.parse_slash(raw)

    def test_shell_metacharacters_stay_in_argv(self):
        argv = logic.parse_slash('call cad cmdline.input --params {"text":"x; rm -rf /"}')
        self.assertEqual(argv[1], "cadcraft")
        self.assertIn('{"text":"x; rm -rf /"}', argv)


class BodyMappingTests(unittest.TestCase):
    def test_call_body(self):
        argv = logic.argv_from_body(
            "call", {"app": "texturecraft", "method": "ping", "params": {"x": 1}, "port": 4630}
        )
        self.assertEqual(
            argv,
            ["call", "texturecraft", "ping", "--params", '{"x": 1}', "--port", "4630", "--json"],
        )

    def test_call_body_defaults_and_json_string(self):
        argv = logic.argv_from_body("call", {"app": "cad", "method": "ping", "params": '{"a": 2}'})
        self.assertEqual(argv, ["call", "cadcraft", "ping", "--params", '{"a": 2}', "--json"])

    def test_open_body(self):
        argv = logic.argv_from_body("open", {"app": "photo", "port": 4700, "display": ":0"})
        self.assertEqual(argv, ["open", "photocraft", "--port", "4700", "--display", ":0"])

    def test_bad_body_rejected(self):
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad"})  # no method
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad", "method": "ping", "params": "not json"})
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad", "method": "ping", "port": "70000"})
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad", "method": "ping", "auth": "magic"})
        with self.assertRaises(ValueError):
            logic.argv_from_body("open", {"app": "cad", "display": "$(id)"})
        with self.assertRaises(ValueError):
            logic.argv_from_body("other", {})

    def test_timeout_bounds(self):
        argv = logic.argv_from_body("call", {"app": "cad", "method": "ping", "timeout": 30})
        self.assertIn("--timeout", argv)
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad", "method": "ping", "timeout": 0})


class MethodSafetyTests(unittest.TestCase):
    def test_method_charset_enforced(self):
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad", "method": "ping; id"})
        with self.assertRaises(ValueError):
            logic.argv_from_body("call", {"app": "cad", "method": "x" * 200})
        self.assertEqual(
            logic.argv_from_body("call", {"app": "cad", "method": "control.methods"}),
            ["call", "cadcraft", "control.methods", "--json"],
        )

    def test_truncate(self):
        self.assertEqual(logic.truncate("abc", 10), "abc")
        self.assertIn("truncated", logic.truncate("x" * 100, 10))


if __name__ == "__main__":
    unittest.main()
