#!/usr/bin/env python3
"""The stage editor's agent client: one serve command per call, the reply printed.

Starts a headless editor on the stage (`viewer STAGE --edit FILE --serve SOCKET --headless`), or attaches to a
running one, sends one JSON command and prints the reply line. With --keep the server stays up for the next call;
without it a started server is quit after the reply.

    scripts/track-maker/editor.py <stage>/track-1_M EDITS.json '{"cmd":"where","s":5100}'
    scripts/track-maker/editor.py <stage>/track-1_M EDITS.json '{"cmd":"map","s":5100,"span_m":400,"path":"/tmp/map.png"}' --keep
    scripts/track-maker/editor.py <stage>/track-1_M EDITS.json '{"cmd":"map","s":5100,"backdrop":"ortho","layers":["all","osm"],"path":"/tmp/ortho.png"}'
    scripts/track-maker/editor.py --socket /tmp/rbr-map.sock '{"cmd":"objects","at":[E,N],"radius":60,"kind":"tree"}'
    scripts/track-maker/editor.py --socket /tmp/rbr-map.sock '{"cmd":"edit","op":"add","list":"remove","item":{"e":E,"n":N,"r":5,"what":["trees"]}}'

With --backdrop NAME the map command draws that backdrop (stage, ortho, lidar, none) instead of the stage's render.
"""

import hashlib
import json
import os
import socket
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
VIEWER = os.environ.get("RBR_VIEWER", os.path.join(ROOT, "target", "release", "viewer"))
#: Extra viewer flags for the server editor.py starts (`RBR_VIEWER_ARGS="--clouds clear --time 43200"`).
VIEWER_ARGS = os.environ.get("RBR_VIEWER_ARGS", "").split()


def send(sock_path, command, timeout=600.0):
    """Send one JSON command dict to the socket, return the reply dict."""
    line = json.dumps(command)
    if len(line) > 8000 and command.get("cmd") == "map":
        pass
    end = time.time() + timeout
    while True:
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(10.0)
            s.connect(sock_path)
            break
        except OSError:
            if time.time() > end:
                raise RuntimeError(f"no server on {sock_path} after {timeout:.0f} s")
            time.sleep(0.2)
    with s:
        f = s.makefile("rw")
        f.write(line + "\n")
        f.flush()
        reply = f.readline()
    if not reply:
        raise RuntimeError("the server closed without a reply")
    return json.loads(reply)


def wait_ready(sock_path, timeout=600.0):
    end = time.time() + timeout
    while time.time() < end:
        if os.path.exists(sock_path):
            try:
                reply = send(sock_path, {"cmd": "state"}, timeout=5.0)
                if reply.get("ok"):
                    return
            except OSError:
                pass
        time.sleep(0.5)
    raise RuntimeError(f"the editor did not get ready on {sock_path}")


def main(argv):
    args = list(argv)
    sock = None
    keep = False
    backdrop = None
    rest = []
    i = 0
    while i < len(args):
        if args[i] == "--socket":
            sock = args[i + 1]
            i += 2
        elif args[i] == "--keep":
            keep = True
            i += 1
        elif args[i] == "--backdrop":
            if i + 1 >= len(args):
                print("editor.py: --backdrop needs stage, ortho, lidar or none", file=sys.stderr)
                return 2
            backdrop = args[i + 1]
            i += 2
        elif args[i].startswith("--"):
            print(f"editor.py: unknown {args[i]}", file=sys.stderr)
            return 2
        else:
            rest.append(args[i])
            i += 1
    args = rest
    if sock is not None:
        if len(args) != 1:
            print(__doc__, file=sys.stderr)
            return 2
        command = json.loads(args[0])
        if backdrop is not None:
            if command.get("cmd") != "map":
                print("editor.py: --backdrop goes with a map command", file=sys.stderr)
                return 2
            command["backdrop"] = backdrop
        print(json.dumps(send(sock, command)))
        return 0
    if len(args) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    stage, edits, command = args
    command = json.loads(command)
    if backdrop is not None:
        if command.get("cmd") != "map":
            print("editor.py: --backdrop goes with a map command", file=sys.stderr)
            return 2
        command["backdrop"] = backdrop
    digest = hashlib.md5(f"{stage}\0{edits}".encode()).hexdigest()[:12]
    sock = f"/tmp/rbr-editor-{digest}.sock"
    started = False
    if not os.path.exists(sock):
        log = sock + ".log"
        with open(log, "wb") as out:
            subprocess.Popen(
                [VIEWER, stage, "--edit", edits, "--serve", sock, "--headless"] + VIEWER_ARGS,
                stdin=subprocess.DEVNULL,
                stdout=out,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
        started = True
        wait_ready(sock)
    try:
        print(json.dumps(send(sock, command)))
    finally:
        if started and not keep:
            try:
                send(sock, {"cmd": "quit"}, timeout=10.0)
            except OSError:
                pass
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
