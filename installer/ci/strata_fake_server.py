"""CI's stand-in for the Strata Terminal's `serve\\server.py` (PLAN.md step 38, S10e): no engine,
no model, no GPU. It takes the command line the manager's Windows launch gives the real server,
serves /health on the address it is told, and ends when the pipe of `--owner-fd 0` closes, as the
real one does (installer/ci/strata_contract.py checks that of the real one)."""
import argparse
import json
import os
import re
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


def say(text):
    print(text, flush=True)


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--engine", required=True, choices=["strata"])
    parser.add_argument("--config", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--port", required=True, type=int)
    parser.add_argument("--offline", required=True, action="store_true")
    parser.add_argument("--shutdown-timeout", required=True, type=int)
    parser.add_argument("--owner-fd", required=True, type=int, choices=[0])
    args, extra = parser.parse_known_args()
    say(f"[ci-fake] args: {' '.join(sys.argv[1:])}")
    say(f"[ci-fake] arguments it does not know: {extra}")
    if not re.fullmatch("[0-9a-f]{64}", os.environ.get("STRATA_OWNER_ATTEST_KEY", "")):
        sys.exit("[ci-fake] --owner-fd without a STRATA_OWNER_ATTEST_KEY of 64 hex digits")
    for name, wanted in (("STRATA_NO_ACQUIRE", "1"), ("PYTHONUTF8", "1"), ("STRATA_R9700_Q4_EXACT", "1")):
        if os.environ.get(name) != wanted:
            sys.exit(f"[ci-fake] {name} is {os.environ.get(name)!r}, expected {wanted!r}")
    config = json.loads(Path(args.config).read_text(encoding="utf-8"))
    # the account's home, which the launch points into the instance's own state folder
    (Path(os.environ["LOCALAPPDATA"]) / "ci-fake.txt").write_text("written", encoding="utf-8")
    say(f"[ci-fake] home written: {os.environ['LOCALAPPDATA']}")

    # GW8a: an engine that never listens, so its instance stays loading.
    if Path(__file__).with_name("ci-hold").exists():
        say("[ci-fake] holding back: no listener")
        while os.read(args.owner_fd, 4096):
            pass
        say("[ci-fake] the owner's pipe closed")
        say("[strata] stopped")
        return

    class Health(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != "/health":
                self.send_error(404)
                return
            body = json.dumps({"loaded": True, "model": config["model_name"], "pid": os.getpid()}).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    server = ThreadingHTTPServer((args.host, args.port), Health)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    say(f"[ci-fake] serving on {args.host} port {args.port}")
    while os.read(args.owner_fd, 4096):
        pass
    say("[ci-fake] the owner's pipe closed")
    server.shutdown()
    server.server_close()
    say("[strata] stopped")


if __name__ == "__main__":
    main()
