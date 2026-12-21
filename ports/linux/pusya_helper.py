#!/usr/bin/python3 -I
import fcntl
import ipaddress
import os
from pathlib import Path
import select
import subprocess
import sys

CORE = "/usr/lib/pusyavpn/fptn-client-cli"
STATE = Path("/run/pusyavpn")
BLOCKED = STATE / "blocked"
NFT = "/usr/bin/nft"
OPTIONS = {
    "--sni", "--bypass-method", "--connection-strategy", "--enable-ad-block",
    "--enable-split-tunnel", "--split-tunnel-mode", "--split-tunnel-domains",
    "--preferred-server",
}
FIXED = {
    "--tun-interface-name": "PusyaVPN",
    "--tun-interface-ip": "10.0.0.1",
    "--tun-interface-ipv6": "fd00::1",
}


def rules(addresses):
    hosts = sorted({str(ipaddress.IPv4Address(ip)) for ip in addresses})
    if not hosts:
        raise ValueError("No resolved servers")
    return f"""add table inet pusyavpn
delete table inet pusyavpn
table inet pusyavpn {{
    chain output {{
        type filter hook output priority -10; policy drop;
        oifname {{ "lo", "PusyaVPN" }} accept
        meta skuid 0 ip daddr {{ {", ".join(hosts)} }} tcp accept
    }}
}}
"""


def firewall(action, addresses):
    with (STATE / "firewall.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if action == "engage":
            script = rules(addresses)
            BLOCKED.touch()
        else:
            script = "add table inet pusyavpn\ndelete table inet pusyavpn\n"
        subprocess.run([NFT, "-f", "-"], input=script, text=True, check=True)
        if action == "release":
            BLOCKED.unlink(missing_ok=True)


def command(args):
    opts = dict(zip(args[::2], args[1::2], strict=True))
    if len(opts) * 2 != len(args) or not FIXED.items() <= opts.items():
        raise ValueError("Invalid tunnel configuration")
    for key, value in opts.items():
        if key not in OPTIONS and key not in FIXED:
            raise ValueError("Unknown option")
        if value.startswith("-") or not value.isprintable():
            raise ValueError("Invalid option value")
    return [CORE, "--access-token-stdin", *args]


def run(args):
    cmd = command(args)
    stream = sys.stdin.buffer.raw
    token = stream.readline(131074)
    if not token.endswith(b"\n") or len(token) > 131073:
        return 1
    with (STATE / "core.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        with subprocess.Popen(cmd, stdin=subprocess.PIPE) as child:
            try:
                child.stdin.write(token)
                child.stdin.close()
                while child.poll() is None:
                    if select.select([stream], [], [], 0.25)[0]:
                        break
            finally:
                if child.poll() is None:
                    child.terminate()
                    try:
                        child.wait(timeout=8)
                    except subprocess.TimeoutExpired:
                        child.kill()
            return child.wait()


if __name__ == "__main__":
    if os.geteuid() != 0:
        sys.exit("Authentication required")
    os.environ.clear()
    os.environ.update(PATH="/usr/bin:/usr/sbin", HOME="/root", LANG="C.UTF-8")
    STATE.mkdir(mode=0o755, exist_ok=True)
    os.chdir(STATE)
    action, *params = sys.argv[1:]
    if action == "run":
        sys.exit(run(params))
    if action not in ("engage", "release"):
        sys.exit(2)
    firewall(action, params)
