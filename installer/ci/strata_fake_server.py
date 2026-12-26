"""CI's stand-in for the Strata Terminal's `serve\\server.py` (PLAN.md step 38, S10e): no engine,
no model, no GPU. It takes the command line the manager's Windows launch gives the real server,
serves /health on the address it is told, and ends when the pipe of `--owner-fd 0` closes, as the
real one does (installer/ci/strata_contract.py checks that of the real one).

GW8b: the process the service starts only launches the server, as a venv's python.exe may: its child
listens, and that child starts a straggler which a clean stop leaves running, for the job object to
end."""
import argparse
import json
import os
import re
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


def say(text):
    print(text, flush=True)


def launch():
    """The launcher: the server runs as its child, on the same standard handles."""
    child = subprocess.Popen(
        [sys.executable, "-I", "-B", __file__, *sys.argv[1:]],
        env={**os.environ, "CI_FAKE_CHILD": "1"},
        stdin=0,
        stdout=1,
        stderr=2,
    )
    sys.exit(child.wait())


def main():
    if os.environ.get("CI_FAKE_CHILD") != "1":
        launch()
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
    for name, wanted in (("STRATA_NO_ACQUIRE", "1"), ("PYTHONUTF8", "1")):
        if os.environ.get(name) != wanted:
            sys.exit(f"[ci-fake] {name} is {os.environ.get(name)!r}, expected {wanted!r}")
    config = json.loads(Path(args.config).read_text(encoding="utf-8"))
    # the account's home, which the launch points into the instance's own state folder
    (Path(os.environ["LOCALAPPDATA"]) / "ci-fake.txt").write_text("written", encoding="utf-8")
    say(f"[ci-fake] home written: {os.environ['LOCALAPPDATA']}")

    # KF4: as the real Terminal, a folder of its home closed to all but its own account, with the
    # Terminal's own code (this file is its serve\server.py; -I adds no folder to sys.path).
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    from strata_control.private_files import restrict_to_current_user

    closed = Path(os.environ["LOCALAPPDATA"]) / "Strata"
    found = closed.exists()
    closed.mkdir(exist_ok=True)
    restrict_to_current_user(closed, directory=True)
    (closed / "ci-fake.txt").write_text("written", encoding="utf-8")
    say(f"[ci-fake] closed home\\Strata, {'found there' if found else 'made'}")

    # GW8a: an engine that never listens, so its instance stays loading.
    if Path(__file__).with_name("ci-hold").exists():
        say("[ci-fake] holding back: no listener")
        while os.read(args.owner_fd, 4096):
            pass
        say("[ci-fake] the owner's pipe closed")
        say("[strata] stopped")
        return

    # On no pipe of the service's: only the job ends it.
    straggler = subprocess.Popen(
        [sys.executable, "-I", "-B", "-c", "import time; time.sleep(600)"],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )

    class Health(BaseHTTPRequestHandler):
        def answer(self, value):
            body = json.dumps(value).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path == "/health":
                self.answer({"loaded": True, "model": config["model_name"], "pid": os.getpid(), "straggler": straggler.pid})
            elif self.path == "/v1/models":
                self.answer({"object": "list", "data": [{"id": config["model_name"], "object": "model"}]})
            else:
                self.send_error(404)

        # GW8h: what a client asks through the gateway.
        def do_POST(self):
            self.rfile.read(int(self.headers.get("Content-Length", 0)))
            if self.path == "/v1/chat/completions":
                message = {"role": "assistant", "content": "ci-fake says hello"}
                self.answer({"object": "chat.completion", "model": config["model_name"], "choices": [{"index": 0, "message": message, "finish_reason": "stop"}]})
            else:
                self.send_error(404)

        def log_message(self, *_):
            pass

    server = ThreadingHTTPServer((args.host, args.port), Health)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    say(f"[ci-fake] serving on {args.host} port {args.port}")
    while os.read(args.owner_fd, 4096):
        pass
    say("[ci-fake] the owner's pipe closed")
    # GW8b: a stop long enough for a second Restart to meet it.
    if Path(__file__).with_name("ci-slow-stop").exists():
        time.sleep(20)
    server.shutdown()
    server.server_close()
    say("[strata] stopped")


if __name__ == "__main__":
    main()
