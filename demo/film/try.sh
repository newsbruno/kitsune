#!/bin/sh
# try.sh APP.json "request": build once without a window, print the engine's report, and draw the result
K="$(cd "$(dirname "$0")" && pwd)"; W="$1"; APP="$2"; REQ="$3"; R="$K/../try"; rm -rf "$R"; mkdir -p "$R"; cd "$R"
env -i HOME="$R" PATH="$K/bin:/usr/bin:/bin" SIM_APP="$APP" SIM_PACE=0.05 SIM_LOG="$R/agent.log" MEDIUM_HOME="$R" MEDIUM_DB="$R/db" MEDIUM_SEED="$W/worlds/initial.json" MEDIUM_AGENT=claude KITSUNE_PARALLELISM=2 "$W/target/release/medium" ask "$REQ" > "$R/report.json" 2> "$R/err.txt"
python3 -c '
import json,sys
r=json.load(open(sys.argv[1]))
print({k:r.get(k) for k in ("space","regions","leaves","built","repairs","unbuilt","problems","layout_problems","controls","controls_not_working","seconds")})' "$R/report.json" || head -c 600 "$R/err.txt"
grep -c . "$R/agent.log"; grep 'TAIL' "$R/agent.log" | head -4 | cut -c1-1500
SP=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["space"])' "$R/report.json")
env -i HOME="$R" PATH="/usr/bin:/bin" MEDIUM_HOME="$R" MEDIUM_DB="$R/db" MEDIUM_SEED="$W/worlds/initial.json" "$W/target/release/medium" see "$SP" 2>&1 | tail -2
