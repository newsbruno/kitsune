# The Kitsune engine on Linux: the command line and the server that shows apps in a browser.
# The Mac window is not part of it. Build from the repository root:
#   docker build -f packaging/host/Dockerfile -t kitsune-engine .
FROM rust:1-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends build-essential && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY crates crates
COPY docs/agent-guide.md docs/agent-guide.md
COPY worlds worlds
COPY demo/*.csv demo/*.json demo/*.md demo/
COPY hosting hosting
COPY packaging/host/start packaging/host/start
RUN cargo build --release --locked -p medium

FROM debian:bookworm-slim
# python3 and curl are what connector programs are written in; the fonts cover what the built-in faces lack
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates python3 curl fonts-dejavu-core && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home kitsune && mkdir /data && chown kitsune /data
COPY --from=build /src/target/release/medium /usr/local/bin/medium
COPY --from=build /src/worlds/initial.json /usr/share/kitsune/initial.json
COPY --from=build /src/hosting /app
COPY --from=build /src/packaging/host/start /usr/local/bin/kitsune-host
USER kitsune
WORKDIR /data
# everything that changes lives in /data: mount a volume there, or the apps and their records are lost on restart
ENV MEDIUM_DB=/data/world.db MEDIUM_SEED=/usr/share/kitsune/initial.json MEDIUM_NO_OPEN=1 PORT=8080 KITSUNE_OWNER=Owner
EXPOSE 8080
# the first start makes KITSUNE_OWNER the owner and prints their link in the log; later starts only serve
CMD ["kitsune-host"]
