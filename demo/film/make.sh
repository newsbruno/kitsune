#!/bin/sh
# make.sh WORKTREE OUT.mp4 [dark]: one film, two builds (a CRM, then a project tracker)
K="$(cd "$(dirname "$0")" && pwd)"; W="$1"; OUT="$2"
python3 "$K/apps.py" "$K/../apps" >/dev/null
python3 - "$K/../apps" > "$K/../both.json" <<'P'
import json,sys
d=sys.argv[1]
a=json.load(open(f'{d}/crm.json')); b=json.load(open(f'{d}/projects.json'))
json.dump({'apps':[a,b]},sys.stdout,ensure_ascii=False)
P
R1=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["apps"][0]["request"])' "$K/../both.json")
R2=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["apps"][1]["request"])' "$K/../both.json")
PLAY="wait:4.6;move:640,420;wait:0.7;click:640,345;wait:0.5;write:$R1;wait:0.7;key:enter;wait:0.8;move:1235,430;wait:2;until:idle;wait:3.6;tap:fold;wait:1.1;move:1238,554;wait:0.6;click:1238,554;wait:0.7;move:1197,93;wait:0.7;click:1197,93;wait:1.6;click:1197,93;wait:1.8;move:1050,93;wait:0.5;click:1050,93;wait:0.4;write:labs;wait:2.6;move:363,763;wait:0.7;click:363,763;wait:1.6;move:640,420;wait:0.5;click:640,345;wait:0.5;write:$R2;wait:0.7;key:enter;wait:0.8;move:1235,430;wait:2;until:idle;wait:3.8;move:1238,554;wait:0.6;click:1238,554;wait:0.7;move:1187,93;wait:0.7;click:1187,93;wait:1.8;move:900,520;wait:3;quit"
SIM_APP="$K/../both.json" "$K/film.sh" "$W" "$K/../both.json" "$K/../raw.mp4" "$PLAY" "$3"
ffmpeg -y -loglevel error -i "$K/../raw.mp4" -vf "scale=1920:-2:flags=lanczos" -c:v libx264 -preset slow -crf 20 -pix_fmt yuv420p -movflags +faststart "$OUT"
ffprobe -v error -show_entries format=duration,size -of default=nw=1 "$OUT"
