#!/usr/bin/env python3
"""C18: loopback mock of the OpenRouter-compatible chat endpoint.

Stands in for the model provider so the local cloud demo (C18) can show
the provider contract without a real token:

- OpenAI-shaped chat completions endpoint (POST .../chat/completions).
- Checks that an Authorization header is present but NEVER prints, logs
  or echoes its value (the app's real key never goes near this mock; the
  demo drives it with an obviously fake key).
- Returns a valid gist reply: choices[0].message.content is the JSON the
  summary@3 prompt asks for ({"summary": "...", "timeline": "NONE"}),
  grounded on the first sentence of the supplied story text when it can
  find one, with a fixed fictional fallback otherwise.
- Parses a bounded request body only; the request body and every header
  stay out of the log (one safe line per request: count, method, path,
  status, auth present/missing).

Loopback only: binds 127.0.0.1 and refuses any other bind address. The
cloud binary itself never talks to this mock - the provider allowlist
(C04/C07) accepts only the exact https OpenRouter endpoint, and that is
a security property this script never weakens.

Usage:
    python3 scripts/mock_openrouter.py --port 8199

Writes nothing to disk. Ctrl-C stops it (exit 0).
"""
import argparse
import json
import re
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Bounds (the real adapter caps responses too; the mock caps requests).
MAX_BODY_BYTES = 2 * 1024 * 1024
MAX_GIST_CHARS = 240

# Fictional fallback gist: clearly synthetic, never real article text.
FALLBACK_GIST = (
    "A fictional fixture gist written by the local mock provider for the "
    "demo corpus, with no real reporting behind it."
)

# The chat-completions paths the app's endpoint shape could carry. The
# app posts to <endpoint>/chat/completions with endpoint
# https://openrouter.ai/api/v1; the mock accepts the same suffix under
# its loopback paths so the contract demo mirrors the real shape.
CHAT_PATHS = {"/v1/chat/completions", "/api/v1/chat/completions", "/chat/completions"}

_request_count = 0


def _log(line: str) -> None:
    # One safe line per request: never a header, a body or the key.
    print(f"mock_openrouter: {line}", file=sys.stderr, flush=True)


def _gist_from_request(body: dict) -> str:
    """The gist the mock returns: the first sentence of the supplied text.

    The app's user message carries "Text:\\n<body>"; echo its opening
    sentences back (capped) so the demo shows a round trip. Anything
    unparseable or too thin falls back to the fixed fictional gist -
    never invented facts, never real text.
    """
    try:
        messages = body.get("messages") or []
        user = ""
        for m in messages:
            if isinstance(m, dict) and m.get("role") == "user":
                content = m.get("content")
                if isinstance(content, str):
                    user = content
        marker = user.rfind("Text:\n")
        text = user[marker + len("Text:\n"):] if marker >= 0 else user
        text = text.strip()
        if len(text) < 40:
            return FALLBACK_GIST
        # Opening sentences until the gist is meaty enough, then the cap.
        out = ""
        for sentence in re.split(r"(?<=[.!?])\s+", text):
            out = f"{out} {sentence}".strip() if out else sentence
            if len(out) >= 80:
                break
        if len(out) < 40:
            return FALLBACK_GIST
        return out[:MAX_GIST_CHARS]
    except Exception:
        return FALLBACK_GIST


class Handler(BaseHTTPRequestHandler):
    # Never log to stdout/stderr beyond the safe line above: the default
    # log_message would carry the request line and nothing else useful,
    # and we want one controlled shape instead.
    def log_message(self, fmt, *args):  # noqa: D102 (suppressed on purpose)
        pass

    def _send_json(self, status: int, obj: dict) -> None:
        data = json.dumps(obj).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _auth_present(self) -> bool:
        # Presence only. The value is never printed, logged, stored or
        # echoed back in an error.
        v = self.headers.get("Authorization")
        return bool(v) and v.strip() != ""

    def do_GET(self):  # noqa: N802 (http.server naming)
        global _request_count
        _request_count += 1
        if self.path == "/healthz":
            self._send_json(200, {"ok": True, "mock": "openrouter"})
            _log(f"#{_request_count} GET {self.path} -> 200")
            return
        self._send_json(404, {"error": {"message": "not found", "type": "not_found"}})
        _log(f"#{_request_count} GET {self.path} -> 404")

    def do_POST(self):  # noqa: N802 (http.server naming)
        global _request_count
        _request_count += 1
        auth = self._auth_present()
        if self.path not in CHAT_PATHS:
            self._send_json(404, {"error": {"message": "not found", "type": "not_found"}})
            _log(f"#{_request_count} POST {self.path} -> 404 auth={'present' if auth else 'missing'}")
            return
        if not auth:
            # The real adapter always sends the Bearer header; the mock
            # proves the check without ever seeing a real key.
            self._send_json(
                401,
                {"error": {"message": "missing Authorization header", "type": "authentication_error"}},
            )
            _log(f"#{_request_count} POST {self.path} -> 401 auth=missing")
            return
        length_header = self.headers.get("Content-Length")
        try:
            length = int(length_header or "0")
        except ValueError:
            length = -1
        if length < 0 or length > MAX_BODY_BYTES:
            self._send_json(413, {"error": {"message": "request too large", "type": "too_large"}})
            _log(f"#{_request_count} POST {self.path} -> 413 auth=present")
            return
        raw = self.rfile.read(length) if length else b""
        try:
            body = json.loads(raw.decode("utf-8"))
            if not isinstance(body, dict):
                raise ValueError("not an object")
        except Exception:
            self._send_json(400, {"error": {"message": "invalid JSON body", "type": "invalid_request"}})
            _log(f"#{_request_count} POST {self.path} -> 400 auth=present")
            return
        gist = _gist_from_request(body)
        content = json.dumps({"summary": gist, "timeline": "NONE"})
        model = body.get("model") if isinstance(body.get("model"), str) else "mock-model"
        reply = {
            "id": f"chatcmpl-mock-{_request_count}",
            "object": "chat.completion",
            "created": int(time.time()),
            "model": model,
            "choices": [
                {
                    "index": 0,
                    "message": {"role": "assistant", "content": content},
                    "finish_reason": "stop",
                }
            ],
            "usage": {
                "prompt_tokens": max(1, len(raw) // 4),
                "completion_tokens": max(1, len(content) // 4),
            },
        }
        self._send_json(200, reply)
        # auth=present says the header was checked; the value never does.
        _log(f"#{_request_count} POST {self.path} -> 200 auth=present")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--port", type=int, required=True, help="loopback port to bind")
    args = ap.parse_args()
    # Loopback only, by construction: the mock is a local demo tool, and
    # a network-bound mock would be a provider-shaped open relay.
    try:
        server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    except OSError as e:
        print(f"mock_openrouter: cannot bind 127.0.0.1:{args.port}: {e}", file=sys.stderr)
        return 1
    server.daemon_threads = True
    print(
        f"mock_openrouter: listening on 127.0.0.1:{args.port} "
        "(loopback mock; Authorization checked, never printed)",
        file=sys.stderr,
        flush=True,
    )
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    sys.exit(main())