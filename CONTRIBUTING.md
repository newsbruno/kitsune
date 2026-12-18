# Contributing to Kitsune

Thank you for helping. You don’t have to write Rust to be useful: a clear bug report or a good example app helps as much as engine work.

## Ways to help

| You want to… | Start here |
| --- | --- |
| Report a problem | Open an issue. Say what you did, what you expected and what happened. Add a picture if you can. |
| Share an example app | Build it in Kitsune with made-up data, export it, and open an issue with the file and one sentence saying who it is for. |
| Improve the documents | Send a pull request. Short and plain is better. |
| Fix or change the engine | Read [How Kitsune works inside](docs/how-it-works.md), then open an issue before a large change so we can agree on the direction. |

## Set up

You need a Mac, [Rust stable](https://rustup.rs/) and Git. The desktop app has only been tested on macOS.

```sh
./build
./launch
```

You don’t need an AI account to build, run or test Kitsune. Building apps by asking for them needs Codex or Claude; **Settings → AI agent** installs one and signs you in.

## Where things are

| Folder | What it holds |
| --- | --- |
| `crates/kernel` | The model: objects, formulas, checks and layout |
| `crates/store` | Saving, history, proposals, company records and files |
| `crates/render` | Drawing |
| `crates/viewer` | The desktop window |
| `crates/medium` | The command line, the browser host and how apps are built with AI |
| `crates/quick` | Small edits understood without a model |
| `worlds` | The workspace every new user starts with |
| `evals` | Recorded trials and the scripts that ran them |

## Before you send a change

```sh
cargo test --release --workspace --locked
python3 packaging/check_private.py
```

Both must pass. Then check these:

- **Try it in the window**, not only in the tests. Use a copy of a workspace, never your only one: set `MEDIUM_DB` to a temporary file.
- **Add a test** for the thing you fixed.
- **Speed.** `crates/kernel/src/live.rs` does only the work a change needs, and `project_whole` is the reference it must always agree with. `crates/kernel/tests/live.rs` holds one against the other.
- **Claims.** A number in the README needs a recorded trial behind it. One run proves little.
- **Nothing personal.** Use made-up names and data. Don’t commit passwords, keys, your home folder’s path, or a description of your computer. Scripts in `evals/` keep raw logs: read them before you commit them.

Scripts in `evals/` can use your AI account’s quota. The tests never do.

If you work with an AI agent, it should read [AGENTS.md](AGENTS.md). Its **Project context** section records past decisions and what was tried and did not work. You are responsible for what you send, whoever wrote it.

## License

Kitsune uses the [Apache License 2.0](LICENSE). By sending a contribution you agree that it is offered under the same license, as section 5 of the license describes.

## How we treat each other

Be kind, assume good intent, and talk about the work rather than the person. Maintainers may remove comments or block people who make others feel unwelcome.
