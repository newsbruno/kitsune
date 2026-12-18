#!/bin/sh
# film.sh WORKTREE APP.json OUT.mp4 PLAY [dark]: opens the window on a fresh world with the stand-in agent and films it
K="$(cd "$(dirname "$0")" && pwd)"; W="$1"; APP="$2"; OUT="$3"; PLAY="$4"
H="$K/../home"; rm -rf "$H"; mkdir -p "$H"
printf '#!/bin/sh\nexec "%s/target/release/medium" "$@"\n' "$W" > "$H/medium"; chmod +x "$H/medium"
[ "$5" = dark ] && touch "$H/world.dark"
cd "$H" && env HOME="$H" PATH="$K/bin:/opt/homebrew/bin:/usr/bin:/bin" SIM_APP="$APP" SIM_PACE="${SIM_PACE:-1}" SIM_LOG="$H/agent.log" \
  MEDIUM_HOME="$H" MEDIUM_DB="$H/world.db" MEDIUM_SEED="$W/worlds/initial.json" MEDIUM_AGENT=claude KITSUNE_PARALLELISM=3 \
  MEDIUM_VIEW_SPLASH=1 MEDIUM_VIEW_RECORD="$OUT" MEDIUM_VIEW_PLAY="$PLAY" timeout 240 "$W/target/release/medium-view" 2>&1 | grep -iv '^play: \(wait\|move\|shot\|write\|click\|key\)' | head -20
