# Kitsune 0.6.0 | Product and engineering assessment

12 December 2026 · Apple silicon desktop preview

## Is the idea working?

**7/10 as a prototype. 3/10 as a product a company could depend on.** These are my judgments based on the implementation, tests and your CRM experience. We have no measured retention or independent usability results yet.

The strongest moment in your test was the second request. You already had a CRM, then asked for a change in the same place. The weakest moment was the login. The agent could draw a convincing screen while treating a password like an ordinary cell in a table. That is a concrete example of where Kitsune needs to take responsibility for the behavior behind the screen.

I would show this build to a small group using fictional data. I would keep sensitive business records out of it. The next proof is whether a business can change its process on Friday and still trust the work it entered on Monday.

## What someone can use today

| Area | What works | Where it stops |
| --- | --- | --- |
| First session | Light desktop home, visible builder, four editable starters, sample company, guided setup, recent apps and a floating change prompt. | Mac is the lead experience. The browser has a simpler flow. Building with AI needs a configured Codex or Claude CLI. |
| Building | Describe a tool, supply CSV or JSON, then request edits in the same space. Kitsune has reusable fields, tables, charts, layouts, expressions and actions. | The agent can still choose a poor representation. A good first render tells us little about the fifth edit. |
| Company | Start with one example of work, check extracted details, save projects, sales or invoices. Find missing owners, follow-ups and reminders. Practice in a separate Northstar database. | People must confirm the meaning of extracted fields. A local reminder does not deliver a message. |
| Custom workflows | Define a requirement such as “Every shipment needs a signed receipt.” Save a record and see what is missing. | More complex conditions, dependencies across workflows and exceptions need additional work. |
| Agent access | The CLI and MCP server expose a shared object model. An agent can inspect schema, records, views and evidence through queries and file-like paths, then draft a change. | This is a working way to reduce repeated UI navigation. We have yet to compare its speed, cost and correctness against the same task performed through other interfaces. |
| Decisions | Simulate record changes, inspect a proposal, approve or reject it, and detect stale evidence. Local history supports inspection and recovery. | Review applies to the proposal path. Direct writes, local file access and arbitrary generated actions require their own controls. |
| Runtime | A Rust engine evaluates the live object graph. SQLite stores revisions. The desktop renderer uses winit and Vello. Browser access, presence, workers and scoped capabilities exist. | Multi-user isolation, recovery under real workloads, worker permissions and external side effects still need operational testing. |

## Why these four starters

Each sample creates an independent editable app. Start blank creates the same tool with empty rows or zero inputs. Neither choice needs an AI call. Ask for a change when the example is close to your own process. The examples use USD and separate local state. They do not sync with Company, send email, move money or import bank activity.

- **Sales follow-ups and Quote calculator.** Reaching customers and increasing sales led the operational challenges in the [Federal Reserve Banks’ survey of employer firms](https://www.fedsmallbusiness.org/-/media/project/clevelandfedtenant/fsbsite/reports/2026/2026-report-on-employer-firms/2026-report-on-employer-firms.pdf#page=9). Rising costs led financial challenges. Track the next action on a lead or see how extra hours affect a quote.
- **Unpaid invoices.** The [UK Small Business Commissioner](https://www.smallbusinesscommissioner.gov.uk/late-payments-research-2/) estimates that affected businesses spend an average of 86 staff hours a year chasing late payments. Mark Harbor’s $640 invoice paid. Outstanding falls from $3,690 to $3,050.
- **Payday planner.** In the [Federal Reserve’s 2025 household survey](https://www.federalreserve.gov/newsevents/pressreleases/files/other20260513a1.pdf#page=2), 16% of adults had missed at least one bill in the previous month. Raise the surprise expense by $200 and see a $164 cushion become a $36 gap.

These US and UK surveys identify problems worth testing. They cannot establish which example will retain Kitsune users in Brazil or elsewhere. Compare how many people open a sample, add their own entry and return to it a week later.

## What happened with the CRM

The generated form overlaid an invisible text field with separate dots. Its registration action also saved raw passwords in an editable list. In this Mac preview, the compatible CRM uses masked native editing, a temporary draft, and a salted PBKDF2 verifier for new registrations. Spaces, Unicode and leading zeroes are preserved. The browser blocks recognized private inputs. Builder guidance now calls for fictional login mockups.

**Use dummy credentials only.** Existing records and history were left untouched and may still contain plaintext. Change any reused password wherever else you used it. Do not share that workspace or its exports. The local session is editable. Anyone with access to the database can read the underlying data. Other generated login designs may behave differently. Before a real pilot, implement identity and access checks outside generated app state, plus an explicit migration and cleanup process for old data and backups.

## The next release I would build

**Make one starter graduate into a connected company workflow.** A studio starts in Sales follow-ups, wins a job and adds a delivery requirement. On the next visit it can see why an invoice is waiting. The agent can explain the decision from the same records the person is looking at.

1. **Connect the data.** Add “Use with my company” to a starter. Let the person map fields, preview duplicates and confirm an import. Preserve stable IDs. Reopening the starter and Company must show the same deal. Repeating the import must create no duplicates.
2. **Connect decisions.** Link the deal, shipment and invoice. Require a signed receipt before proposing an invoice reminder. Ask the user when two deals share a contact. Show the source record for every decision. Change the receipt during review and require a new preview.
3. **Connect one real source.** Start with a read-only invoice import from one pilot’s system. Reconcile payments and partial failures. Draft reminders locally. Require separate, explicit permission before any delivery and make retries safe.
4. **Prove trust.** Enforce roles at the record and action layers. Test two users with different rights, a revoked session, restore from backup and an interrupted write. Never let a generated login decide who can read company records.

### Pilot decision

Recruit five small service businesses for supervised sessions with synthetic or redacted records. Suggested targets, all still unmeasured, are four of five completing an initial task without coaching in under five minutes, three returning independently the next week, and zero lost records or unapproved sends. Repeat five changes to each app across restarts with both builders. Include a renamed field, revised rule, duplicate customer, concurrent payment and undo. Record correctness, time, agent calls and manual repairs. Compare against the team's existing workflow.

If people build once and never reopen the tool, investigate where continuity broke before adding more templates. If they return because Kitsune remembers their rules and catches costly omissions, expand from that workflow.

## Verification for this preview

The serial release run across the CLI, store, kernel and desktop viewer produced 90 passing tests, one ignored recorded-answer diagnostic and no failures. The desktop walkthrough exercised the four samples, changing status, isolated blank copies, entry of an invoice with a zero-prefixed number and the sample calculations. The login check used dummy accounts and the generated action in isolation. Registration, wrong-password rejection and correct sign-in passed. A separate self-contained fixture also passed.

I inspected rendered layouts at normal and compact sizes, verified the unpacked ad hoc Mac signature, compared the bundled seed and viewer against the build, and ran the packaged CLI on a fresh temporary database. The stock home audit reported zero problems at three sizes. The desktop tests use simulated input and rendered frames. This run did not exercise a paid live agent, an installed GUI upgrade, external services, or a production security review. The preview has no Apple notarization.
