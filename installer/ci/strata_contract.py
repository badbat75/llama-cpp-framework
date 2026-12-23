"""The launch and stop contract of ARCHITECTURE.md, "Strata as the second engine", section (12), decisions
4 and 6 (PLAN.md step 38, S10a), checked against a real Strata Terminal with its mock engine.

    python strata_contract.py <terminal folder> <work folder>

One PASS or FAIL line per expectation; exit 1 when one fails, with the end of the server's output."""
import json
import os
import re
import secrets
import socket
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

WINDOWS = os.name == "nt"
START_S, STOP_S, DRAIN_S = 90, 40, 10
LIVE_PORTS = {8580, *range(23600, 23623)}   # a developer's own node
MODEL = "ci-mock"
failed = []


def expect(name, ok, detail):
    print(f"{'PASS' if ok else 'FAIL'} {name}: {detail}", flush=True)
    if not ok:
        failed.append(name)
    return ok


def free_port():
    while True:
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        if port not in LIVE_PORTS:
            return port


def health(port):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(f"http://127.0.0.1:{port}/health", timeout=5) as r:
            return json.load(r)
    except (OSError, ValueError):
        return None


def refused(port):
    with socket.socket() as s:
        s.settimeout(5)
        return s.connect_ex(("127.0.0.1", port)) != 0


def left_over(pid, terminal):
    """Processes the server left: its children (its process group on Linux), or anything run from its folder."""
    if WINDOWS:
        query = ("Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,ExecutablePath"
                 " | ConvertTo-Json -Compress")
        out = subprocess.run(["powershell", "-NoProfile", "-Command", query], capture_output=True, text=True,
                             timeout=60, check=True).stdout
        folder = str(terminal).lower() + "\\"
        return [f"{p['Name']} ({p['ProcessId']})" for p in json.loads(out)
                if p["ProcessId"] != os.getpid()
                and (p["ParentProcessId"] == pid or (p["ExecutablePath"] or "").lower().startswith(folder))]
    left = []
    for stat in Path("/proc").glob("[0-9]*/stat"):
        try:
            fields = stat.read_text().rsplit(")", 1)[1].split()
        except OSError:
            continue
        if fields[0] != "Z" and int(fields[2]) == pid:
            left.append(stat.parent.name)
    return left


def files(folders):
    return {str(p) for f in folders if f.exists() for p in f.rglob("*") if p.is_file()}


def main():
    terminal, work = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    state = work / "state" / "ci"
    home = state / "home"
    home.mkdir(parents=True, exist_ok=True)
    config = state / "run@ci.json"
    config.write_text(json.dumps({"model_name": MODEL}), encoding="utf-8")
    log = work / "strata@ci.log"
    port = free_port()
    python = str(terminal / "python" / "python.exe") if WINDOWS else sys.executable

    # where the server would write if it ignored the folders it is given
    if WINDOWS:
        own = [Path(os.environ[k]) / "Strata" for k in ("LOCALAPPDATA", "APPDATA")]
    else:
        own = [Path.home() / p / "strata" for p in (".local/state", ".local/share", ".cache", ".config")]
    before = files(own)

    env = dict(os.environ)
    for key in ("PYTHONHOME", "PYTHONPATH", "STRATA_API_KEY"):
        env.pop(key, None)
    env.update(PYTHONUTF8="1", PYTHONNOUSERSITE="1", STRATA_NO_ACQUIRE="1",
               # `--owner-fd` is refused without it
               STRATA_OWNER_ATTEST_KEY=secrets.token_hex(32),
               LOCALAPPDATA=str(home), APPDATA=str(home))
    if not WINDOWS:
        env.update(HOME=str(home), XDG_STATE_HOME=str(home), XDG_DATA_HOME=str(home),
                   XDG_CACHE_HOME=str(home), XDG_CONFIG_HOME=str(home))
    command = [python, "-m", "serve.server", "--engine", "mock", "--config", str(config),
               "--host", "127.0.0.1", "--port", str(port), "--offline",
               "--shutdown-timeout", str(DRAIN_S), "--owner-fd", "0"]
    print("launch: " + subprocess.list2cmdline(command), flush=True)
    flags = {"creationflags": subprocess.CREATE_NO_WINDOW} if WINDOWS else {"start_new_session": True}

    log.write_bytes(b"")
    for run in ("first", "second"):
        seen = log.stat().st_size
        with log.open("ab") as out:
            began = time.monotonic()
            server = subprocess.Popen(command, cwd=terminal, env=env, stdin=subprocess.PIPE, stdout=out,
                                      stderr=subprocess.STDOUT, **flags)
        try:
            answer = None
            while server.poll() is None and time.monotonic() - began < START_S:
                answer = health(port)
                if answer and answer.get("loaded") is True:
                    break
                time.sleep(0.2)
            up = bool(answer) and answer.get("loaded") is True and answer.get("model") == MODEL
            if not expect(f"{run} start", up, f"/health on port {port} after {time.monotonic() - began:.1f} s:"
                          f" {answer}, exit code {server.poll()}"):
                break
            # an exit code 0 means nothing from a server that was already on its way out
            time.sleep(2)
            expect(f"{run} serves while the pipe is open", server.poll() is None and health(port) is not None,
                   f"exit code {server.poll()}")
            closed = time.monotonic()
            server.stdin.close()
            try:
                code = server.wait(STOP_S)
            except subprocess.TimeoutExpired:
                code = None
            said = "[strata] stopped" in log.read_bytes()[seen:].decode("utf-8", "replace")
            expect(f"{run} stop on a closed pipe", code == 0 and said,
                   f"exit code {code} after {time.monotonic() - closed:.1f} s, clean stop logged: {said}")
            left = left_over(server.pid, terminal)
            expect(f"{run} no process left", code is not None and not left, ", ".join(left) or "none")
            expect(f"{run} port free", refused(port), f"port {port}")
        finally:
            if server.poll() is None:
                server.kill()
                server.wait(30)

    new = sorted(files(own) - before)
    expect("nothing written to the account's own Strata folders", not new, ", ".join(new) or "none")
    kept = sorted(str(p.relative_to(state)) for p in state.rglob("*") if p.is_file())
    print(f"files under the instance's state folder: {', '.join(kept)}", flush=True)

    if failed:
        tail = "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-60:])
        tail = re.sub(r"[0-9a-fA-F]{32,}|(?i:(?:api[_-]?key|token|bearer)[\"' :=]+)\S+", "***", tail)
        print(f"--- the server's last output ---\n{tail}", flush=True)
        sys.exit(f"{len(failed)} expectation(s) not met")


if __name__ == "__main__":
    main()
