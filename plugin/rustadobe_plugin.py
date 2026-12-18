"""Pure helpers for the rustadobe Hermes plugin (stdlib only, no Hermes import).

Every surface (slash `/adobe`, `hermes rustadobe`, dashboard routes) maps through fixed
allowlists to argv for the local `craft-bridge` binary. No shell, no arbitrary commands.
"""

from __future__ import annotations

import json
import os
import shutil
from pathlib import Path

BIN_NAME = "craft-bridge"

# Apps are validated against this list so a body/slash arg cannot smuggle a path or flag.
APPS = (
    "anicraft",
    "cadcraft",
    "craft-anything",
    "deckcraft",
    "designcraft",
    "effectcraft",
    "figcraft",
    "filmcraft",
    "gridcraft",
    "lightcraft",
    "mailcraft",
    "materialcraft",
    "pdfcraft",
    "photocraft",
    "solidcraft",
    "soundcraft",
    "texturecraft",
    "vectorcraft",
    "wordcraft",
)
ALIASES = {
    "ani": "anicraft",
    "cad": "cadcraft",
    "craft": "craft-anything",
    "deck": "deckcraft",
    "design": "designcraft",
    "effect": "effectcraft",
    "fx": "effectcraft",
    "fig": "figcraft",
    "film": "filmcraft",
    "grid": "gridcraft",
    "light": "lightcraft",
    "mail": "mailcraft",
    "material": "materialcraft",
    "mat": "materialcraft",
    "pdf": "pdfcraft",
    "photo": "photocraft",
    "solid": "solidcraft",
    "sound": "soundcraft",
    "texture": "texturecraft",
    "tex": "texturecraft",
    "vector": "vectorcraft",
    "vec": "vectorcraft",
    "word": "wordcraft",
}

AUTH_SHAPES = ("auto", "token", "key", "frame", "challenge", "none")

USAGE = (
    "Usage: /adobe <command>\n"
    "  apps                                  inventory: version, path, control, auth shape\n"
    "  methods <app>                         list control methods (or -cli commands)\n"
    "  call <app> <method> [--params JSON]   one control call on the live window\n"
    "  open <app> [--port N] [--display :0]  launch the AppImage with --control\n"
    "  run <app> <command-id> [--args JSON]  run an app command (command.run / engine.execute)\n"
    "  shot <app> --out FILE.png             save ui.screenshot\n"
    "  cli <app> -- <args...>                headless <app>-cli inside the AppImage\n"
    "The bridge only talks to 127.0.0.1 and reads token files (0600) it already owns.\n"
    "Prefer `cli` for file work; --control needs a display and a live window."
)

MAX_METHOD_LEN = 120
MAX_JSON_LEN = 16000
MAX_OUTPUT = 8000


def find_binary() -> Path | None:
    """Locate the craft-bridge binary: env override, PATH, then ~/.local/bin."""
    override = os.environ.get("CRAFT_BRIDGE_BIN")
    if override:
        p = Path(override).expanduser()
        return p if p.is_file() else None
    found = shutil.which(BIN_NAME)
    if found:
        return Path(found)
    candidate = Path.home() / ".local" / "bin" / BIN_NAME
    return candidate if candidate.is_file() else None


def normalize_app(raw: object) -> str:
    """Validate an app name or alias; raise ValueError when unknown."""
    if not isinstance(raw, str) or not raw.strip():
        raise ValueError("app is required")
    name = raw.strip().lower()
    name = ALIASES.get(name, name)
    if name not in APPS:
        raise ValueError(f"unknown app `{raw}`; known: {', '.join(APPS)}")
    return name


def _check_method(raw: object) -> str:
    if not isinstance(raw, str):
        raise ValueError("method is required")
    method = raw.strip()
    if not method or len(method) > MAX_METHOD_LEN:
        raise ValueError("method must be 1..120 characters")
    allowed = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-")
    if any(ch not in allowed for ch in method):
        raise ValueError("method may only contain letters, digits, dot, underscore and dash")
    return method


def _check_json(raw: object, what: str) -> str:
    """Accept a JSON object/array as a dict/list or as a JSON string; return compact text."""
    if raw is None:
        return "{}"
    if isinstance(raw, str):
        text = raw.strip() or "{}"
        try:
            parsed = json.loads(text)
        except ValueError as exc:
            raise ValueError(f"{what} is not valid JSON: {exc}") from exc
    else:
        parsed = raw
        text = json.dumps(parsed)
    if not isinstance(parsed, (dict, list)):
        raise ValueError(f"{what} must be a JSON object or array")
    if len(text) > MAX_JSON_LEN:
        raise ValueError(f"{what} is too large (max {MAX_JSON_LEN} characters)")
    return text


def _check_port(raw: object) -> str | None:
    if raw is None or raw == "":
        return None
    try:
        port = int(raw)
    except (TypeError, ValueError) as exc:
        raise ValueError("port must be an integer 1..65535") from exc
    if not 1 <= port <= 65535:
        raise ValueError("port must be an integer 1..65535")
    return str(port)


def _check_auth(raw: object) -> str | None:
    if raw is None or raw == "":
        return None
    value = str(raw).strip().lower()
    if value not in AUTH_SHAPES:
        raise ValueError(f"auth must be one of {', '.join(AUTH_SHAPES)}")
    return value


def apps_argv(as_json: bool = True) -> list[str]:
    return ["apps", "--json"] if as_json else ["apps"]


def methods_argv(app: object, port: object = None, auth: object = None) -> list[str]:
    argv = ["methods", normalize_app(app)]
    p = _check_port(port)
    if p:
        argv += ["--port", p]
    a = _check_auth(auth)
    if a:
        argv += ["--auth", a]
    return argv


def call_argv(
    app: object,
    method: object,
    params: object = None,
    port: object = None,
    auth: object = None,
    timeout: object = None,
) -> list[str]:
    argv = ["call", normalize_app(app), _check_method(method)]
    if params is not None:
        argv += ["--params", _check_json(params, "params")]
    p = _check_port(port)
    if p:
        argv += ["--port", p]
    a = _check_auth(auth)
    if a:
        argv += ["--auth", a]
    if timeout is not None and timeout != "":
        try:
            secs = int(timeout)
        except (TypeError, ValueError) as exc:
            raise ValueError("timeout must be an integer 1..300") from exc
        if not 1 <= secs <= 300:
            raise ValueError("timeout must be an integer 1..300")
        argv += ["--timeout", str(secs)]
    argv.append("--json")
    return argv


def open_argv(
    app: object,
    port: object = None,
    display: object = None,
    read_root: object = None,
    write_root: object = None,
    wait: object = None,
) -> list[str]:
    argv = ["open", normalize_app(app)]
    p = _check_port(port)
    if p:
        argv += ["--port", p]
    if display:
        d = str(display).strip()
        # X display like :97 or :0.0
        if len(d) > 16 or not d.startswith(":") or any(c not in "0123456789.:" for c in d):
            raise ValueError("display must look like :0 or :97")
        argv += ["--display", d]
    for flag, val in (("--read-root", read_root), ("--write-root", write_root)):
        if val:
            argv += [flag, str(Path(str(val)).expanduser())]
    if wait is not None and wait != "":
        try:
            secs = int(wait)
        except (TypeError, ValueError) as exc:
            raise ValueError("wait must be an integer 0..120") from exc
        if not 0 <= secs <= 120:
            raise ValueError("wait must be an integer 0..120")
        argv += ["--wait", str(secs)]
    return argv


def run_argv(app: object, command: object, args: object = None, port: object = None) -> list[str]:
    cmd = _check_method(command)
    argv = ["run", normalize_app(app), cmd]
    if args is not None:
        argv += ["--args", _check_json(args, "args")]
    p = _check_port(port)
    if p:
        argv += ["--port", p]
    argv.append("--json")
    return argv


def shot_argv(app: object, out: object, port: object = None) -> list[str]:
    if not isinstance(out, str) or not out.strip():
        raise ValueError("out is required (a .png path)")
    path = Path(out.strip()).expanduser()
    if path.suffix.lower() != ".png":
        raise ValueError("out must end with .png")
    if str(path).startswith(("/etc", "/usr", "/bin", "/sbin", "/boot", "/sys", "/proc")):
        raise ValueError("refusing to write under a system directory")
    argv = ["shot", normalize_app(app), "--out", str(path)]
    p = _check_port(port)
    if p:
        argv += ["--port", p]
    return argv


def cli_argv(app: object, args: list[str]) -> list[str]:
    name = normalize_app(app)
    cleaned = [str(a) for a in args]
    if not cleaned:
        raise ValueError("cli needs arguments after `--` (e.g. info, commands, run)")
    return ["cli", name, "--", *cleaned]


def argv_from_body(action: str, body: dict | None) -> list[str]:
    """Map a dashboard POST body to fixed argv."""
    b = body or {}
    if not isinstance(b, dict):
        raise ValueError("body must be a JSON object")
    if action == "call":
        return call_argv(
            b.get("app"),
            b.get("method"),
            b.get("params"),
            b.get("port"),
            b.get("auth"),
            b.get("timeout"),
        )
    if action == "open":
        return open_argv(
            b.get("app"),
            b.get("port"),
            b.get("display"),
            b.get("read_root"),
            b.get("write_root"),
            b.get("wait"),
        )
    raise ValueError(f"unknown action {action}")


def _split_args(raw: str) -> list[str]:
    """Split slash arguments, keeping JSON literals ({...} / [...]) verbatim with their quotes."""
    tokens: list[str] = []
    i, n = 0, len(raw)
    while i < n:
        while i < n and raw[i].isspace():
            i += 1
        if i >= n:
            break
        buf: list[str] = []
        quote = None
        while i < n:
            ch = raw[i]
            if quote:
                if ch == quote:
                    quote = None
                    i += 1
                    continue
                buf.append(ch)
                i += 1
                continue
            if ch in "'\"":
                quote = ch
                i += 1
                continue
            if ch.isspace():
                break
            if ch in "{[":
                closer = "}" if ch == "{" else "]"
                depth = 0
                in_str = False
                esc = False
                while i < n:
                    c = raw[i]
                    buf.append(c)
                    i += 1
                    if in_str:
                        if esc:
                            esc = False
                        elif c == "\\":
                            esc = True
                        elif c == '"':
                            in_str = False
                    else:
                        if c == '"':
                            in_str = True
                        elif c == ch:
                            depth += 1
                        elif c == closer:
                            depth -= 1
                            if depth == 0:
                                break
                continue
            buf.append(ch)
            i += 1
        if quote:
            raise ValueError("unterminated quote in arguments")
        tokens.append("".join(buf))
    return tokens


def parse_slash(raw_args: str = "") -> list[str]:
    """Parse `/adobe ...` text into argv for craft-bridge. Raises ValueError on bad input."""
    tokens = _split_args(raw_args)
    if not tokens:
        raise ValueError(USAGE)
    verb, rest = tokens[0].lower(), tokens[1:]
    if verb in ("help", "-h", "--help"):
        raise ValueError(USAGE)
    if verb == "apps":
        if rest:
            raise ValueError("apps takes no arguments")
        return apps_argv()
    if verb == "methods":
        if len(rest) != 1:
            raise ValueError("usage: /adobe methods <app>")
        return methods_argv(rest[0])
    if verb == "call":
        if len(rest) < 2:
            raise ValueError("usage: /adobe call <app> <method> [--params JSON]")
        params = None
        port = None
        if "--params" in rest:
            i = rest.index("--params")
            if i + 1 >= len(rest):
                raise ValueError("--params needs a JSON value")
            params = rest[i + 1]
        if "--port" in rest:
            i = rest.index("--port")
            if i + 1 >= len(rest):
                raise ValueError("--port needs a number")
            port = rest[i + 1]
        return call_argv(rest[0], rest[1], params, port)
    if verb == "open":
        if not rest:
            raise ValueError("usage: /adobe open <app> [--port N] [--display :0]")
        port = display = read_root = write_root = None
        i = 1
        while i < len(rest):
            flag = rest[i]
            if flag in ("--port", "--display", "--read-root", "--write-root") and i + 1 < len(rest):
                val = rest[i + 1]
                if flag == "--port":
                    port = val
                elif flag == "--display":
                    display = val
                elif flag == "--read-root":
                    read_root = val
                else:
                    write_root = val
                i += 2
            else:
                raise ValueError(f"unexpected argument `{flag}` for open")
        return open_argv(rest[0], port, display, read_root, write_root)
    if verb == "run":
        if len(rest) < 2:
            raise ValueError("usage: /adobe run <app> <command-id> [--args JSON]")
        args = None
        if "--args" in rest:
            i = rest.index("--args")
            if i + 1 >= len(rest):
                raise ValueError("--args needs a JSON value")
            args = rest[i + 1]
        return run_argv(rest[0], rest[1], args)
    if verb == "shot":
        if len(rest) < 3 or "--out" not in rest:
            raise ValueError("usage: /adobe shot <app> --out FILE.png")
        i = rest.index("--out")
        if i + 1 >= len(rest):
            raise ValueError("--out needs a path")
        return shot_argv(rest[0], rest[i + 1])
    if verb == "cli":
        if len(rest) < 2:
            raise ValueError("usage: /adobe cli <app> -- <args...>")
        args = rest[1:]
        if args and args[0] == "--":
            args = args[1:]
        return cli_argv(rest[0], args)
    raise ValueError(f"unknown command `{verb}`\n{USAGE}")


def truncate(text: str, limit: int = MAX_OUTPUT) -> str:
    if len(text) <= limit:
        return text
    return text[:limit] + f"\n… truncated ({len(text) - limit} more characters)"
