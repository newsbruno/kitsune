# Security

## Reporting a problem

Please don’t open a public issue for a security problem. Use **Report a vulnerability** on this repository’s **Security** tab. Say what someone could do with it and how to reproduce it, using made-up data.

Kitsune is an early project. There is no promised response time, and only the newest version gets fixes.

## What to know before you use real data

- Your workspace is a file on your computer, `.medium/world.db` by default. It is not encrypted by Kitsune.
- Asking an AI agent for something can send relevant parts of your workspace to that agent’s provider.
- A sign-in screen inside an app you build does not protect the workspace.
- Connectors can contact outside services.

More detail is in [Limitations](docs/limitations.md) and the [safety notes](docs/kitsune-assessment.md).
