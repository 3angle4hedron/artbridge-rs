# Demiurge integration note (prepared, not wired)

Status: **next step, documented only**. The old Python demiurge is not edited. `demiurge-rs`
is a separate repository; nothing here imports it and it imports nothing from here.

## Shape of a `craft` kind in demiurge-rs

A `craft` job kind should shell out to the `craft-bridge` binary (fixed argv, no shell),
never link this crate's internals and never import Hermes-Agent-Rs. The bridge CLI is the
only contract between the three repos:

- **File artifacts (default):** `craft-bridge cli <app> -- <args>` after
  `craft-bridge apps --json` confirms the app and version. One process per job; engines hold
  document state in-process, so batch commands into a single `cli` call where the dialect
  allows it (e.g. `run`, script/exec verbs).
- **Live window (only when a job needs the UI):** `craft-bridge open <app> --port N --display :D
  --read-root JOB --write-root JOB --wait 20`, then `craft-bridge call <app> <method> --params JSON
  --json`, `craft-bridge run <app> <cmd> --args JSON --json`, `craft-bridge shot <app> --out F`.
  Close by pid from the `open` JSON (or the app's quit method when one exists).
- **Verification stays file-based:** PNG IHDR, pdfinfo, ffprobe, STL parse — the same checks
  the existing skills use. The bridge never claims success on its own.

Suggested kind → app mapping (from the research pass):

| kind | app | kind | app |
|---|---|---|---|
| `cad` | cadcraft | `photo` | photocraft |
| `texture` | texturecraft | `vector` | vectorcraft |
| `deck` | deckcraft | `design` | designcraft |
| `document` | wordcraft | `workbook` | gridcraft |
| `video` | filmcraft | `motion` | effectcraft |
| `sound` | soundcraft | `pdf` | pdfcraft |
| `material` | materialcraft | `ani` | anicraft |
| `solid` | solidcraft | `fig` | figcraft |
| `mail` | mailcraft | investigation | craft-anything (no product bay) |

## Guardrails for the kind runner

- Localhost only; the bridge refuses non-loopback hosts.
- Never put tokens in job args, logs or reports; the bridge reads 0600 files itself.
- One control window per app port; serialize calls per window (60 s reply timeout).
- Pass `--read-root`/`--write-root` pointing at the job folder on every `open`; reject `..`
  outside it client-side too.
- Pin the app version from `craft-bridge apps --json` (or the launcher's
  `installed.json`); fail loudly on an unknown version instead of guessing methods.
- Prefer `-cli`; `--control` needs a display and can time out on screenshots under Xvfb.

## Repo boundary (unchanged)

`demiurge-rs`, `Hermes-Agent-Rs` and `craft-bridge-rs` stay separate repos. No imports
between them; integration happens only through the `craft-bridge` CLI/JSON and the Hermes
plugin HTTP routes (`/api/plugins/rustadobe/*`).
