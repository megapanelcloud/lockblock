#!/usr/bin/env bash
# Plays the live tests of LockBlock on a server of its own and stops it again.
#
#   SOULSHALE_BIN=/path/to/soulshale scripts/e2e.sh [filter]     run the scenarios
#   SOULSHALE_BIN=/path/to/soulshale scripts/e2e.sh --bench [s]  measure ticks under load
#
# Environment:
#   SOULSHALE_BIN            the server program (required)
#   LOCKBLOCK_E2E_DIR        server folder (default: ${TMPDIR:-/tmp}/lockblock-e2e). It is kept, so
#                            that the server unpacks Minecraft's data only once; each run gets a
#                            new world.
#   LOCKBLOCK_E2E_TIMEOUT    seconds a run may take (default 240)
#   LOCKBLOCK_E2E_NO_PLUGIN  1: without LockBlock (vanilla.* and probe.* must pass, most others fail)
#   LOCKBLOCK_E2E_LIB        the plugin's library (default: target/release/liblockblock.so)
#   LOCKBLOCK_E2E_PLUGINS    more packages (.soul) to install, separated by spaces, for example
#                            soulshale-placeholders
#   LOCKBLOCK_E2E_LOG        server log level (default info)
#   CARGO_TARGET_DIR         where the test kit is built (default: testkit/target)
#
# Starting the server accepts Minecraft's EULA (https://aka.ms/MinecraftEULA) for this test server.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
bin=${SOULSHALE_BIN:?set SOULSHALE_BIN to the Soulshale server program}
bin=$(realpath "$bin")
dir=${LOCKBLOCK_E2E_DIR:-${TMPDIR:-/tmp}/lockblock-e2e}
lib=${LOCKBLOCK_E2E_LIB:-$root/target/release/liblockblock.so}
kit_target=${CARGO_TARGET_DIR:-$root/testkit/target}

line="lbtest run"
if [[ ${1:-} == --bench ]]; then
    line="lbtest bench ${2:-10}"
elif [[ -n ${1:-} ]]; then
    line="lbtest run $1"
fi

CARGO_TARGET_DIR=$kit_target cargo build --release --quiet --manifest-path "$root/testkit/Cargo.toml"

mkdir -p "$dir"
dir=$(realpath "$dir")
exec 9>"$dir/.lock"
flock -n 9 || { echo "another run uses $dir" >&2; exit 2; }

# Everything of the last run but the unpacked game data. The marker says that this folder is ours.
if [[ -n $(ls -A "$dir" | grep -vx .lock || true) && ! -e $dir/.lockblock-e2e ]]; then
    echo "$dir holds something else; set LOCKBLOCK_E2E_DIR to an empty folder" >&2
    exit 2
fi
touch "$dir/.lockblock-e2e"
rm -rf "$dir"/world-* "$dir/plugins" "$dir/control.sock"

install_plugin() { # folder, plugin.toml, library
    mkdir -p "$dir/plugins/$1"
    cp "$2" "$dir/plugins/$1/plugin.toml"
    cp "$3" "$dir/plugins/$1/"
}
install_plugin lockblock-testkit "$root/testkit/plugin.toml" \
    "$kit_target/release/liblockblock_testkit.so"
if [[ ${LOCKBLOCK_E2E_NO_PLUGIN:-0} != 1 ]]; then
    install_plugin lockblock "$root/plugin.toml" "$lib"
    [[ -d $root/lang ]] && cp -r "$root/lang" "$dir/plugins/lockblock/"
fi
for package in ${LOCKBLOCK_E2E_PLUGINS:-}; do
    cp "$package" "$dir/plugins/"
done

port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
cat >"$dir/server.properties" <<EOF
server-ip=127.0.0.1
server-port=$port
online-mode=false
white-list=false
level-name=world-$(date +%s)
level-type=minecraft:flat
level-seed=1
generate-structures=false
gamemode=survival
difficulty=normal
spawn-protection=0
view-distance=5
simulation-distance=5
allow-flight=true
max-players=100
EOF
cat >"$dir/soulshale.toml" <<EOF
profile = "balanced"
[admin]
control-socket = "control.sock"
[updates]
check = false
EOF

server=
stop_server() {
    [[ -n $server ]] || return 0
    if kill -0 "$server" 2>/dev/null; then
        kill -TERM "$server" 2>/dev/null || true
        for _ in $(seq 100); do
            kill -0 "$server" 2>/dev/null || break
            sleep 0.1
        done
        kill -KILL "$server" 2>/dev/null || true
    fi
    wait "$server" 2>/dev/null || true
    server=
}
trap stop_server EXIT
trap 'exit 130' INT TERM

(cd "$dir" && SOULSHALE_EULA=true SOULSHALE_COLOR=never SOULSHALE_LOG=${LOCKBLOCK_E2E_LOG:-info} \
    exec "$bin" >"$dir/server.log" 2>&1 </dev/null 9>&-) &
server=$!

# Talks to the server: starts the run, prints its lines, asks for the plugins' times while a
# measurement goes on, and stops the server when the run is over.
result=0
python3 -I - "$dir" "$server" "$line" "${LOCKBLOCK_E2E_TIMEOUT:-240}" <<'PY' || result=$?
import json, os, re, socket, sys, time

folder, server, line, patience = sys.argv[1], int(sys.argv[2]), sys.argv[3], float(sys.argv[4])
until = time.monotonic() + patience


def give_up(why):
    print(f"e2e: {why}; see {folder}/server.log", file=sys.stderr)
    sys.exit(1)


def alive():
    try:
        with open(f"/proc/{server}/stat") as stat:
            return stat.read().rsplit(")", 1)[1].split()[0] != "Z"
    except OSError:
        return False


def memory():
    with open(f"/proc/{server}/status") as status:
        return int(re.search(r"VmRSS:\s+(\d+)", status.read())[1]) // 1024


# A socket's path may have about 100 bytes: go there.
os.chdir(folder)
link = None
while link is None:
    if not alive():
        give_up("the server ended while it started")
    if time.monotonic() > until:
        give_up("the server did not start in time")
    try:
        link = socket.socket(socket.AF_UNIX)
        link.connect("control.sock")
    except OSError:
        link = None
        time.sleep(0.1)

link.settimeout(1)
buffered, answers, serial = b"", {}, 0


def send(**request):
    global serial
    serial += 1
    link.sendall(json.dumps({"id": serial, **request}).encode() + b"\n")
    return serial


def lines():
    """The next messages of the server; nothing after a second of silence."""
    global buffered
    try:
        data = link.recv(65536)
    except socket.timeout:
        return
    if not data:
        give_up("the server closed the connection")
    buffered += data
    *whole, buffered = buffered.split(b"\n")
    for one in whole:
        yield json.loads(one)


start = send(op="run", line=line)
failed, done, questions = 0, False, {}
while not done:
    if time.monotonic() > until:
        give_up("the run took too long")
    if not alive():
        give_up("the server ended during the run")
    for message in lines():
        if message.get("event") == "log":
            text = message["line"]
            found = re.search(r"\b(LBTEST|LBBENCH) .*", text)
            if found:
                print(found[0], flush=True)
                if found[0].startswith("LBTEST DONE"):
                    done, failed = True, int(re.search(r"failed=(\d+)", found[0])[1])
                elif found[0].startswith("LBBENCH DONE"):
                    done = True
                elif found[0].startswith("LBBENCH LOOK"):
                    print(f"LBBENCH memory={memory()} MiB", flush=True)
                    questions[send(op="run", line="soulshale lag plugins")] = 1
            elif re.search(r"/(ERROR|WARN)\]", text) and "lockblock" in text.lower():
                print(text, flush=True)
        elif message.get("id") == start:
            # The answer of the command itself is a log line; feedback here means it is unknown.
            said = " ".join(message.get("feedback", []))
            if not message.get("ok") or (said and "started" not in said):
                give_up(f"the run did not start: {message}")
        elif message.get("id") in questions:
            for feedback in message.get("feedback", [message.get("error", "")]):
                print("LBBENCH   " + feedback.replace("\n", "\nLBBENCH   "), flush=True)
send(op="stop")
while alive() and time.monotonic() < until + 20:
    time.sleep(0.1)
sys.exit(1 if failed else 0)
PY
stop_server
exit "$result"
