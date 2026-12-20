"""Dashboard backend for the rustadobe plugin.

GET  /api/plugins/rustadobe/apps            -> inventory of the 19 apps (craft-bridge apps --json)
GET  /api/plugins/rustadobe/methods?app=NAME -> control methods (or -cli commands) as JSON
POST /api/plugins/rustadobe/call             -> body {app, method, params?, port?, auth?, timeout?}
POST /api/plugins/rustadobe/open             -> body {app, port?, display?, read_root?, write_root?, wait?}

Every call runs the local `craft-bridge` binary with fixed, validated argv (no shell) and
talks to 127.0.0.1 only. Tokens are read from files the bridge owns, never from the body.
"""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

from fastapi import APIRouter, Body, HTTPException, Query

router = APIRouter()

_PLUGIN_DIR = Path(__file__).resolve().parent.parent
_LOGIC: Any = None


def _logic() -> Any:
    global _LOGIC
    if _LOGIC is not None:
        return _LOGIC
    name = "rustadobe_plugin_logic"
    cached = sys.modules.get(name)
    if cached is not None and getattr(cached, "_hermes_plugin_logic_loaded", False):
        _LOGIC = cached
        return _LOGIC
    sys.modules.pop(name, None)
    spec = importlib.util.spec_from_file_location(name, _PLUGIN_DIR / "rustadobe_plugin.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("rustadobe: rustadobe_plugin.py not found beside the dashboard dir")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    try:
        spec.loader.exec_module(mod)
    except Exception:
        sys.modules.pop(name, None)
        raise
    mod._hermes_plugin_logic_loaded = True
    _LOGIC = mod
    return _LOGIC


def _run(argv: list[str], timeout: int = 180) -> str:
    logic = _logic()
    binary = logic.find_binary()
    if binary is None:
        raise HTTPException(
            status_code=503,
            detail="craft-bridge is not installed (expected on PATH or ~/.local/bin; set CRAFT_BRIDGE_BIN)",
        )
    try:
        proc = subprocess.run(
            [str(binary), *argv],
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise HTTPException(status_code=504, detail=f"craft-bridge timed out after {timeout}s") from exc
    except OSError as exc:
        raise HTTPException(status_code=503, detail=f"could not run craft-bridge: {exc}") from exc
    if proc.returncode != 0:
        detail = ((proc.stderr or "") + (proc.stdout or "")).strip() or f"exit {proc.returncode}"
        raise HTTPException(status_code=502, detail=detail[:2000])
    return proc.stdout


def _parse_json(text: str) -> Any:
    try:
        return json.loads(text)
    except ValueError as exc:
        raise HTTPException(status_code=502, detail="craft-bridge returned invalid JSON") from exc


@router.get("/apps")
def rustadobe_apps() -> Any:
    """Inventory of the 19 RUST ADOBE apps: version, path, control support, auth shape."""
    logic = _logic()
    return _parse_json(_run(logic.apps_argv(True), timeout=60))


@router.get("/methods")
def rustadobe_methods(app: str = Query(..., min_length=1, max_length=64)) -> Any:
    """Control methods for one app (control.methods / command.list / engine.commands, else -cli commands)."""
    logic = _logic()
    try:
        argv = logic.methods_argv(app)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc
    return _parse_json(_run(argv))


@router.post("/call")
def rustadobe_call(body: dict[str, Any] | None = Body(default=None)) -> Any:
    """One control call against a live window: {app, method, params?, port?, auth?, timeout?}."""
    logic = _logic()
    try:
        argv = logic.argv_from_body("call", body)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc
    return _parse_json(_run(argv))


@router.post("/open")
def rustadobe_open(body: dict[str, Any] | None = Body(default=None)) -> Any:
    """Launch an app with --control and its token: {app, port?, display?, read_root?, write_root?, wait?}."""
    logic = _logic()
    try:
        argv = logic.argv_from_body("open", body)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc
    timeout = 120
    if isinstance(body, dict) and body.get("wait") not in (None, ""):
        try:
            timeout = max(30, int(body["wait"]) + 30)
        except (TypeError, ValueError):
            timeout = 120
    return _parse_json(_run(argv, timeout=timeout))
