"""rustadobe Hermes plugin: drive the 19 RUST ADOBE (ArtCraft) apps via craft-bridge.

Surfaces:

* slash command ``/adobe <apps|methods|call|open|run|shot|cli> ...``
* CLI subcommand ``hermes rustadobe ...``
* dashboard routes supplied by ``dashboard/plugin_api.py``:
  ``GET /api/plugins/rustadobe/apps``, ``GET /api/plugins/rustadobe/methods?app=``,
  ``POST /api/plugins/rustadobe/call``, ``POST /api/plugins/rustadobe/open``

Everything runs the local ``craft-bridge`` binary with fixed argv (no shell) and talks to
127.0.0.1 only. Tokens stay in files the bridge owns; nothing is sent over the network.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from typing import Any

from . import rustadobe_plugin as logic


def run_cli(argv: list[str], timeout: int = 180) -> tuple[int, str]:
    binary = logic.find_binary()
    if binary is None:
        return 127, (
            "craft-bridge is not installed. Install craft-bridge-rs (sh install.sh) so the "
            "binary is on PATH or at ~/.local/bin/craft-bridge, or set CRAFT_BRIDGE_BIN."
        )
    try:
        proc = subprocess.run(
            [str(binary), *argv],
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return 124, f"craft-bridge {argv[0] if argv else ''} timed out after {timeout}s"
    except OSError as exc:
        return 126, f"could not run {binary}: {exc}"
    output = (proc.stdout or "") + (proc.stderr or "")
    return proc.returncode, output.strip() or "(no output)"


def _slash(raw_args: str = "") -> str:
    try:
        argv = logic.parse_slash(raw_args)
    except ValueError as exc:
        return str(exc)
    code, output = run_cli(argv)
    text = logic.truncate(output)
    return text if code == 0 else f"Failed (exit {code}): {text}"


def _cli_setup(parser: Any) -> None:
    parser.add_argument(
        "rest",
        nargs=argparse.REMAINDER,
        help="apps | methods | call | open | run | shot | cli (run `/adobe help` for flags)",
    )


def _cli_run(args: Any) -> None:
    tokens = [str(t) for t in (getattr(args, "rest", None) or [])]
    try:
        argv = logic.parse_slash(" ".join(tokens))
    except ValueError as exc:
        print(str(exc), file=sys.stderr)
        raise SystemExit(2)
    code, output = run_cli(argv)
    print(output)
    raise SystemExit(code)


def register(ctx: Any) -> None:
    ctx.register_command(
        "adobe",
        _slash,
        description="Drive the RUST ADOBE apps through craft-bridge (apps|methods|call|open|run|shot|cli)",
        args_hint="<apps|methods|call|open|run|shot|cli> ...",
    )
    ctx.register_cli_command(
        "rustadobe",
        "Drive the RUST ADOBE (ArtCraft) apps through craft-bridge",
        _cli_setup,
        _cli_run,
    )
