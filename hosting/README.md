# Apps to host

`./medium host APP` writes an app here as `APP.medium.json`. The container built from
`packaging/host/Dockerfile` takes every app file in this folder with it and opens each one the first time
it starts. The files are yours and are not kept in git. See `docs/hosting.md`.
