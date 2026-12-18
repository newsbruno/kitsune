# Hosting an app

An app built in Kitsune can run on a Linux server, so people open it in a browser from anywhere. This
page is written for the AI agent doing the work and for the person checking it.

Kitsune does not host anything itself. It gives you a container that runs on any service that takes a
`Dockerfile` and keeps a folder between restarts: Fly.io, Railway, Render, a small virtual machine.

## What runs on the server

An app is not a website made of code. The server runs the Kitsune engine, which holds the app, draws each
screen and sends it to the browser. The Mac window is not part of it.

| Part | Where | Notes |
| --- | --- | --- |
| The engine | `/usr/local/bin/medium` | Built from this repository for Linux |
| The apps to open | `/app/*.medium.json` | Copied from `hosting/` when the container is built |
| Everything that changes | `/data` | The apps, their records and the members. **Must be a persistent volume** |

## Steps

1. **Write the app file.** From the repository root:

   ```
   ./medium host APP
   ```

   APP is the app's space name (`./medium discover` lists them). The file goes to
   `hosting/APP.medium.json`. Run it again for each app that should be on the same server.

2. **Ask the person which host they use.** Creating an account, a paid service or a public address is
   their decision. Never type their password or card. Use the host's own command line, signed in by them.

3. **Build and deploy** with the repository root as the build context and
   `packaging/host/Dockerfile` as the recipe. To check it on this machine first:

   ```
   docker build -f packaging/host/Dockerfile -t kitsune-engine .
   docker run --rm -p 8080:8080 -v kitsune-data:/data kitsune-engine
   ```

4. **Give it what it needs on the host:**

   | Setting | Value |
   | --- | --- |
   | Persistent volume | Mounted at `/data`. Without it every restart loses the records |
   | Port | The engine listens on `PORT` (8080 unless the host sets another) |
   | HTTPS | The host's own. The engine speaks plain HTTP behind it |
   | `MEDIUM_PUBLIC_URL` | The app's address, such as `https://my-app.example.com`, so members' links are written with it |
   | `KITSUNE_OWNER` | The owner's name, used once, on the first start |
   | Copies | **Exactly one.** The data is one file, so two copies would each have their own |

5. **Hand over the owner's link.** The first start prints `Yours: …/join/…` in the host's log. That link
   is a key: whoever opens it is the owner. Give it to the person and nobody else. The owner adds other
   people on the **Company** screen and copies a link for each.

## A worked example: Fly.io

Check Fly's current documentation before running these; hosts change their commands.

```toml
# fly.toml, at the repository root
app = "my-app"

[build]
  dockerfile = "packaging/host/Dockerfile"

[env]
  MEDIUM_PUBLIC_URL = "https://my-app.fly.dev"
  KITSUNE_OWNER = "Owner"

[mounts]
  source = "kitsune_data"
  destination = "/data"

[http_service]
  internal_port = 8080
  force_https = true
```

Then `fly launch --no-deploy --copy-config`, `fly volumes create kitsune_data --size 1`, `fly deploy`,
`fly scale count 1` and `fly logs` for the owner's link.

## What a hosted app cannot do yet

- **Sign-in is by link.** There are no passwords and no outside sign-in provider. A member's link is
  their key; the owner can replace one from the Company screen.
- **AI inside the app.** A control that writes or answers with AI needs Codex or Claude installed and
  signed in on the server. This container has neither, so those controls do not work there.
- **Asking for changes.** Build and change apps on your own machine, then send them again.
- **Sending a newer version of an app that is already hosted.** An app file is opened once. Sending it
  again under the same name does not replace the hosted app or its records.
- **Connectors, secrets and granted files** are not in the app file. A connector must be registered again
  on the server (`medium connect`), and its programs run there without the confinement macOS gives them:
  the container is the wall around them.
- **PDF and Word files** dropped on a hosted app are not read; that uses macOS.

## What was checked

The container was built and run on Linux (arm64, Debian): the engine's tests pass there, two apps opened on
the first start, a record changed in the browser was still changed after a restart, and the owner's link
was written with `MEDIUM_PUBLIC_URL`. No deployment to a hosting service has been run yet; the Fly.io
example above is unverified.

## Checking it works

- `GET /` without a link answers 403. With the owner's link it shows the home screen with a card for each
  app.
- Press something that changes a record, restart the container, and the change is still there. If it is
  not, the volume is not mounted at `/data`.
