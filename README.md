# Kitsune

[![status: experimental](https://img.shields.io/badge/status-experimental-orange)](docs/limitations.md)
[![version 0.2.0](https://img.shields.io/badge/version-0.2.0-blue)](Cargo.toml)
[![window: macOS](https://img.shields.io/badge/window-macOS-lightgrey)](#install-and-quick-start)
[![engine: macOS and Linux](https://img.shields.io/badge/engine-macOS%20%7C%20Linux-brightgreen)](docs/hosting.md)
[![built with Rust](https://img.shields.io/badge/built%20with-Rust%20stable-b7410e)](https://rustup.rs/)
[![license: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-green)](LICENSE)

**Your AI can build the app. Why does it hand you a codebase?**

You asked for a CRM. You got a folder: components, a build tool, packages, a bundle, a place to deploy it. Want one more column? Ask again, rebuild, redeploy, reload. The AI got faster. Everything around it stayed in 2015.

**Kitsune removes everything around it.** You say what you want, agents build it in front of you, and you use it in the same window. Then you change it while it runs. There is no source folder, no build step and no deploy. The app *is* the thing you talk to.

[![Kitsune in its light theme: a request for a sales CRM is typed, several builders assemble the app on screen, then a deal is added and the totals change.](docs/pictures/kitsune-build.gif)](videos/kitsune-build.mp4)

<sub>The real window and the real engine at double speed. The agent’s answers are scripted so the film costs no quota, so its build time is not a measurement. [Watch the full film](videos/kitsune-build.mp4), or read on for measured times.</sub>

## Install and quick start

If you have the Mac preview, open **Kitsune.app**. To build from source, install [Rust stable with Cargo](https://rustup.rs/), then run these from the repository root.

```sh
./build --jobs 1
./launch
```

The first build downloads dependencies. One build job keeps resource use down. You can try the built-in examples without signing in to an AI service.

Then, in the window:

1. Open the **CRM** example on the home screen. It works with no AI account.
2. Open **Pipeline** and move a deal to its next stage. The totals change at once, and the change is saved.
3. Press `/` and ask for a change, such as “Add a phone number to every contact.” If Codex or Claude isn’t ready, Kitsune offers to install one and opens its sign-in page.

The window runs on macOS. The engine also runs on Linux, which is how an app gets onto a server: see [Hosting an app](docs/hosting.md).

[Install and quick start](#install-and-quick-start) · [The numbers](#the-numbers) · [What a codebase can’t do](#what-a-codebase-cant-do) · [How it works](#how-it-works) · [Walkthroughs](docs/walkthroughs.md)

> **Experimental.** Kitsune works today: the window on macOS, the engine and hosted apps on macOS and Linux. It is young, has no accessibility support yet, and has rough edges.

## The numbers

We gave the same AI agent the same written request three times: once to build in Kitsune, once as a single HTML file, once as a React project.

![Time and cost from one request to a finished app. CRM: Kitsune 3 min 23 s and $0.93, one HTML file 7 min 32 s and $2.19, React 16 min 27 s and $4.56. Agency system: Kitsune 5 min 28 s and $1.28, HTML 12 min 02 s and $3.06, React 11 min 27 s and $3.27.](docs/pictures/kitsune-numbers.png)

**Kitsune was 2 to 5 times faster than HTML and React, and cost 2 to 5 times less.** The apps did what was asked: 15 of 15 requirements for the CRM, 30 of 30 for the agency system.

### Can it build software a company really uses?

We asked for six different business apps, one request each, and no help after that. Then a separate AI used each app like a person would and ticked off every requirement that worked.

| We asked for | Ready in | Cost | What worked |
| --- | ---: | ---: | ---: |
| **CRM**: contacts, deals, follow-ups | 3 min 23 s | $0.93 | 15 of 15 |
| **Stock and purchasing**: products, suppliers, orders | 4 min 00 s | $0.99 | 18 of 18 |
| **Support desk**: tickets, replies, deadlines | 4 min 35 s | $1.07 | 18 of 19 |
| **Expense approval**: limits, approvals, budgets | 4 min 57 s | $1.27 | 18 of 18 |
| **Agency system**: clients, projects, hours, invoices | 5 min 28 s | $1.28 | 30 of 30 |
| **Clinic booking**: calendar, patients, waiting list | 7 min 53 s | $2.84 | 18 of 18 |

**117 of 118 requirements worked, for $8.38 in total.**

| The support desk it built | The agency system it built |
| --- | --- |
| ![A support desk: a ticket queue, a conversation with public replies and an internal note, and the customer’s details.](docs/pictures/built-helpdesk.png) | ![An agency overview: invoiced this month, unpaid invoices, active projects, deadlines and this week’s tasks.](docs/pictures/built-agency.png) |

<sub>Exactly as the AI left them. Nobody touched them up. All names and figures are invented.</sub>

### Why it is faster

React makes an AI write the plumbing as well as the idea. In Kitsune the plumbing is already there: layout, saving, history and undo. The AI writes only what makes your app yours.

| The CRM in detail | Kitsune | One HTML file | React + Vite |
| --- | ---: | ---: | ---: |
| Text the AI had to write (tokens) | **18,681** | 27,832 | 64,954 |
| Files left for you to look after | **0** | 1 | 12 |
| Packages installed | **0** | **0** | 20 |

Changing it later is quick too. Renaming one label in the finished CRM takes Kitsune **49 ms**, saved and undoable, while you use the app. React needs 132 ms just to rebuild, before you deploy and reload.

### It keeps getting better

We built the six apps with the previous version of the engine and again with this one, on the same day.

| All six apps together | Previous version | This version |
| --- | ---: | ---: |
| Time | 55 min | **30 min** |
| Cost | $14.28 | **$8.38** |
| Requirements that worked | 112.5 of 118 | **117 of 118** |
| Average score for looks | 6.7 of 10 | 6.7 of 10 |

The AI now reads much less before it starts, more builders work at once, and the engine fixes simple slips itself instead of paying the AI to do it.

<details>
<summary><b>The fine print, including what went against us</b></summary>

- **One run each.** Results change from run to run. Nearly the same engine built the clinic app in 5 min 08 s once and 7 min 53 s the next time. Read the figures as a direction.
- **Different days.** The HTML and React apps were built on 7 December 2026, and the Kitsune apps on 16 December with the newer engine. The requests are word for word the same.
- **Different models.** Kitsune gives part of the work to a smaller, cheaper model. HTML and React used the large one throughout. That is part of why Kitsune costs less.
- **We tuned the engine on four of the apps**: stock, support desk, clinic and expenses. The CRM and the agency system were the check on requests it had not been tuned on in this round.
- **Looks are our weak spot.** 6.7 of 10 has room to grow, and the HTML and React apps often looked more polished.
- **The missing point** is two halves, both in the support desk: its ticket list leaves out some details, and it saved new internal notes as public replies.
- **Cost** is tokens at API list prices. A subscription is billed differently.
- **Not tested**: sign-in, outside services, or large amounts of real data.
- The label change is the median of 30. A developer’s own page also updates without a full React build, but the people using the app don’t get that.

See every result: the [requests and scores](evals/results/cost/), the [checklists](evals/checklists/) and the [full notes](docs/plan-the-mirror.md). Run them yourself with `evals/cost.py`, `evals/grade.py` and `evals/compare.py`. The first two use your Codex quota.

</details>

## What a codebase can’t do

![The finished CRM: a sidebar, four totals, a table of nine deals and a breakdown by stage, with the prompt dock folded below.](docs/pictures/kitsune-crm.png)

- **Change while you use it.** Keep the deal you just typed and ask for a new column. Nothing restarts.
- **Explain itself.** Every number has an address. Right-click a total to see where it came from. Your agent reads the same formula you do.
- **Take it back.** Every edit is a revision you can undo. Protect a space and an agent’s change waits for your yes.
- **Share its data with the next app.** We asked for a timesheet beside the agency system. It was ready in 146 seconds and opened with the hours logged minutes earlier. No export, no API, no copy.
- **Hold several builders at once.** You and more than one agent can work on the same app. Independent edits merge, and conflicting ones are caught.

### An engine, not a template

![Sixty-four fine curves in orange and ink, woven into a looping ribbon on a light background.](docs/pictures/kitsune-ribbon.png)

This is **two objects and 582 bytes**: one curve with a formula, repeated 64 times, computing 23,104 points. There is no image file behind it and no chart library. Kitsune draws its own type, layout, curves and color on the GPU, so an agent can go as far as it can describe. It drew [this picture and the chart above](demo/pictures/draw.py).

The window holds 118 to 120 frames a second while scrolling, and drops to about 4 on a quiet home screen to spare your battery.

## Try a workflow with your own data

For the development MVP, run `./launch --pilot` after building with `cargo build -j1 -p medium -p medium-view`. This uses a separate local database under `.medium/local-pilot`. Repeating the command brings back the same pilot. Run `./launch --pilot --check` to inspect the pilot company without opening a window.

A repair shop tracks six repairs. Three have no inspection report. Drop [repairs.csv](demo/repairs.csv) on the home screen and choose **Review gaps**. Kitsune lists the three repair IDs. You decide whether an inspection report is required. Approve the workflow to track those repairs, then link an inspection reference and review the change. Reopen Company to see what still needs attention.

Use a test company for the example. Creating the workflow saves it in your current company. The file stays unchanged. The review and evidence steps run locally without an AI account. [Pilot scope and checks](docs/engineering-guide.md#038-file-to-workflow-pilot).

In the development build, Home shows **Inspection report · 2 missing** after the first approval. Open it to see outstanding IDs first. If you leave a proposal pending, **Review pending changes** resumes the decision. With multiple outstanding workflows, the shortcut opens a list ordered by missing item count. Drop the revised spreadsheet on Home and choose **Compare** to see what changed.

## The window

**Home.** Type what you want to build and press Return to send it to the selected builder. **+** attaches a file, and the picker beside the send button chooses the agent. Below it are your own apps, then two ways to start without typing:

- **Examples** are whole apps that Kitsune built from one request each: a CRM, a support desk, expenses, and projects with invoices. Their data is made up. Open one, click around, then ask for a change. The copy is yours.
- **Small tools** answer one question each, such as “Can I cover my bills until payday?”. **Try sample** opens one with made-up data and **Start blank** opens it empty.

![The home screen: the prompt in the middle, Company and Settings at the top right, and four example apps below, each with a picture and one sentence.](docs/pictures/kitsune-home.png)

**Company** (top right) shows everything your company has in Kitsune on one page: its apps, people, shared records and AI staff.

**Inside an app.** The dock at the bottom holds the same prompt. Click it or press `/` to ask for a change. Its tabs lead **Home**, open **Files**, and switch **Edit** mode on to select and reshape parts by hand. The button at the right folds the dock down to its tab row. The fox at the top also leads home.

**Settings** (top right) holds everything else: company records, activity, staff, sharing an app, undo, the light and dark themes, and the AI agent. A click outside any menu or dialog closes it. Changes are saved on your Mac.

### Try it in one minute

Open **CRM** from the examples on the home screen.

1. Look at the top: **$92,500** in open deals, and **2** deals won this month.
2. Open **Pipeline**. Under Maya Chen, press **Next stage**.
3. Her $18,000 deal moves to Won. The open deals drop to **$74,500**, and the deals won go up to **3**. Nothing was reloaded.
4. Right-click a total to see how it is worked out. Press ⌘Z to take your change back.
5. Ask for something: “Add a phone number to every contact.” That step needs Codex or Claude. If neither is ready, Kitsune offers to install one and opens its sign-in page.

For a guided demonstration, run `./showcase` with Python 3 installed. It replays a scripted build by three participants in a separate demo database. Each run resets that demo database and uses no model quota.

### Work with your company

**Explore a sample company** on the home screen opens Northstar Design, a practice company you can change freely. It asks one question, which deals still need a next step, and lets you preview and approve each change before it is saved.

**Understand my company with AI** starts your own company from one real piece of work. **Settings → Company records** reopens it. Assignments and reminders stay local. No one is invited or contacted.

### More to try

Each of these has a step-by-step exercise in the [walkthroughs](docs/walkthroughs.md).

| If you want to… | Open |
| --- | --- |
| Use the four small tools | [Try a problem you recognize](docs/walkthroughs.md#try-a-problem-you-recognize) |
| Follow a deal from sale to payment | [Follow one deal through to payment](docs/walkthroughs.md#follow-one-deal-through-to-payment) and [Live work](docs/live-work.md) |
| Track hours, follow-ups and calendar dates | [Project hours](docs/walkthroughs.md#try-a-project-thats-running-over-budget), [follow-ups](docs/walkthroughs.md#let-kitsune-prepare-a-follow-up), [calendar](docs/walkthroughs.md#put-a-follow-up-on-your-calendar) |
| Teach Kitsune one of your own rules | [Teach Kitsune one of your rules](docs/walkthroughs.md#teach-kitsune-one-of-your-rules) |
| Bring in a CSV, PDF or spreadsheet | [Bring your own data](docs/walkthroughs.md#bring-your-own-data) |
| Keep tables live and see what needs attention | [Keep a sales table up to date](docs/walkthroughs.md#keep-a-sales-table-up-to-date) and [See what needs attention](docs/walkthroughs.md#see-what-needs-attention) |
| Save rules, run trials and review outcomes | [Approve a sales rule](docs/walkthroughs.md#approve-a-sales-rule-for-this-session), [Try a workflow change](docs/walkthroughs.md#try-a-workflow-change), [See what followed a decision](docs/walkthroughs.md#see-what-followed-a-decision) |
| Invite a teammate through the browser | [Invite a teammate](docs/walkthroughs.md#invite-a-teammate) |

## Work with an agent

Kitsune needs **Codex CLI** or **Claude Code**. **Settings → AI agent** shows each one as ready, signed out or missing, with a button to install it or sign in: Kitsune runs the maker’s own installer and sign-in, and the sign-in happens in your browser. Keep the window open. Press `/` in an app, or start `codex` or `claude` in a second terminal in this repository. Try this request in the CRM example.

> Add a lost stage to the pipeline, and show how much money we lost this month.

Now ask a follow-up.

> Which clients have I not talked to for a month? Put them at the top.

Check the result yourself, the way you would check a colleague’s work. Results can vary by model.

While an agent works, a line above the prompt names the current step and the builder points at the part it is changing. **Settings → Activity** lists every step along with running and queued tasks. Press **G** to follow the work. Protect a space before asking for changes if you want to review proposals first.

```sh
./medium policy plan ask
./medium proposals
```

Review the proposed change in the window and choose **Accept** or **Reject**. Run `./medium policy plan open` to allow direct agent edits again. Stopping a running agent leaves already committed edits in place.

### Why do the commands say “medium”?

Kitsune is the project name. The existing executable is `./medium`. It lets agents inspect and edit the same objects you see. The repository supplies [Codex instructions](AGENTS.md), [Claude instructions](CLAUDE.md), and a [project MCP configuration](.mcp.json). MCP is a protocol agents can use to call tools. The local CLI works directly from this folder.

To register the MCP server with your chosen agent beyond this project, run **one** of `./medium attach codex` or `./medium attach claude`. This changes that agent’s configuration. Set `MEDIUM_AGENT=claude` or `MEDIUM_AGENT=codex` when launching Kitsune to choose which installed agent handles in-window requests.

## How it works

A **world** is the saved workspace. A **space** is somewhere in that world you can work, such as your CRM. Inside a space, a number, a formula, a chart and a button each have an identity. That gives you and the agent a way to point at exactly the same thing.

| What you do | What Kitsune does |
| --- | --- |
| Move a slider | Saves the new value and recomputes the figures that depend on it. |
| Ask how a number was calculated | Exposes the expression and the values it reads. |
| Ask an agent to add a control | Validates a batch of edits and records a revision or holds a proposal for review. |
| Reuse a useful part | Lets an agent register a versioned function, group or entire space in the world’s library. |
| Reopen the workspace | Loads the saved state and its history from the local database. |

Ordinary formulas keep working after the agent exits. A task that needs a model, such as drafting a customer reply, can use a **worker**. Workers require authorization and use your configured agent’s quota.

**Where your data goes.** The default database is `.medium/world.db`. Set `MEDIUM_DB` consistently for every client to use a different world. The local engine stores the workspace on your computer. Agent requests can send relevant content to your configured provider. Connectors can contact external services. Use sample data until you understand those boundaries. Generated sign-in screens cannot restrict access to your workspace. Read the [0.6 baseline assessment and safety notes](docs/kitsune-assessment.md).

**Want the technical story?** [How Kitsune works inside](docs/how-it-works.md) covers formulas, drawing, history, several people editing at once, and where each part of the code lives.

**Want an app on a server?** The engine also runs on Linux. `./medium host APP` gets an app ready, and [Hosting an app](docs/hosting.md) has the container, the steps for your AI agent and what a hosted app can’t do yet.

## Help build it

Found a problem, built a useful example, or want to change the engine? [Contributing](CONTRIBUTING.md) says where to start. Report security problems privately, as [Security](SECURITY.md) describes.

## Origins and licensing

Kitsune grew from a question about how people can follow and steer work delegated to AI. [Dynamicland](https://dynamicland.org/2024/FAQ/) inspired the idea of a medium that people can change from within. [Dario Amodei’s conversation on Cheeky Pint](https://cheekypint.transistor.fm/5/transcript) helped frame the problem of knowing when to step in. [affectUI](https://www.affectui.com/) informed early explorations of visible agent activity.

Kitsune is licensed under the [Apache License 2.0](LICENSE). Third-party components keep their own licenses. See the [dependency notes](docs/dependencies.md), [font notices](crates/render/fonts/) and [icon notices](crates/kernel/src/LINEICONS-LICENSE.md).
