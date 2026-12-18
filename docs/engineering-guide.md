# Engineering Kitsune

[Project overview](../README.md) · [Current object model](object-model.md) · [Existing design decisions](adr/) · [Evaluation harness](../evals/)

**Design proposal for the next generation of Kitsune.** This guide describes the implementation order, contracts and release tests. The examples under “Proposed protocol” are design examples. The existing executable is `./medium`.

## 0.38 file to workflow pilot

### Comparing a later spreadsheet in the development build

Drop the updated file on Home, even if the filename is unchanged. Choose **Compare** when the ID and requirement headers match an existing rule. The usual table size and unique ID checks still apply. A saved rule works with a single blank, a completely blank requirement column or a fully populated column.

**Add new IDs** adds only previously unseen IDs with blank requirements. **Open workflow** appears when there is nothing to add. A filled cell for an open item is a cue to review evidence. Missing rows stay on the saved list and previous approvals survive blank cells. No spreadsheet value grants approval.

### First import

The release goal is a complete local workflow from a spreadsheet with unfamiliar column names. A tester can discover repeated gaps, inspect affected IDs, confirm a requirement, link evidence, approve it and return to the remaining queue after a restart. The Mac preview includes a fictional six-row repair file and a short walkthrough.

The file reader uses the existing bounded background scan. A suggestion requires a complete CSV, TSV or first XLSX worksheet with 4–400 rows and at most 24 columns. There must be one recognizable ID column with distinct, nonblank values of at most 64 characters. Examples include Repair ID and Asset Code. Short field names with at least two populated cells and two blanks qualify. Next gap cycles through alternatives. These are missing cells, not a determination that work was skipped. Confirm only fields that should be required.

A company owner approves the selected workflow. The source metadata and company cursor must still match. The existing workflow compiler writes the rule and affected IDs together. It reuses a matching pair of ID and requirement labels in the same company, ignoring case. Use distinct labels when two systems reuse the same IDs. Existing items keep their evidence. Reimporting the same file does not duplicate work or close an item. The watch supports up to 500 items. Files are snapshots. Other cells and paths are not added to the workflow.

Run `packaging/macos/check-pilot` to build offline and test with one worker. Use `packaging/macos/package --pilot` after the checks pass. This bundle uses its own identifier and the Pilot directory under Kitsune in Application Support. The standard preview uses Examples. The native walkthrough uses a private test home. Its gates include changed-file rejection, three saved repair IDs, one approved evidence link and two outstanding items after reopening. Preview packaging checks the app signature, seed, CSV and instructions after extraction. Public distribution requires a Developer ID signature, Apple notarization and a clean Mac installation test.

## 0.37 proactive company priorities

On the home screen and the connected sales and invoice screens, **Review work** opens the current ranked list. Pending approvals take precedence. The Company home panel shows the first outstanding issue, its client and the relevant amount when there is space for a status message. Opening the list makes no changes.

The desktop reads the local board at startup for existing records, on local record reload and when the existing change detector observes a new record cursor. It keeps a small summary for rendering. An idle Review list returns to the first page when records change. A draft, approval preview or practice session stays untouched. The existing cursor check still rejects stale saves.

The `live_board` response includes `priority`. Its `count` covers outstanding checks, while `id`, `client`, `code`, `basis`, `cents`, `headline` and `next` describe the first one. A conflict can have null cents. If nothing needs a new action, priority is null. Invoices with an active reminder move to the end of Review and remain in the unpaid total. For example, after saving a reminder on a $2,800 invoice, the next unassigned project can become the priority even though the $2,800 is still unpaid.

This uses the same bounded linked records and deterministic checks as Review. It does not scan other workspaces, send records to a model or schedule outgoing messages.

## 0.36 guided billing review

Try **Try deal to payment**. Assign the practice project, confirm delivery, then select **Review → Follow up**. Cancel once to see that the invoice is unchanged. Confirm to save a local reminder. The balance stays open until you record full payment through **View → Record payment**. That closes active reminders. No email, scheduled notification or collection request is sent.

Builders see **View** alongside the available action. Each action previews a local change. Owners can confirm or cancel. Other builders submit the proposal for owner review.

| Review action | What to check before confirming | What changes |
| --- | --- | --- |
| Compare | Verify the contract price, discounts and partial billing. Cancel if the difference is intentional. | Replaces the open invoice amount with the linked deal amount. The deal stays unchanged. |
| Invoice | Check other billing systems for an existing invoice. Supply the invoice number and delivery reference. | Creates an unpaid invoice at the deal price and links it to the closed work. Existing delivery evidence is preserved. |
| Follow up | Check the due date and any payment receipts. | Saves one active reminder linked to the invoice. |

Agents can read the optional `billing_step` on a `live_board` check. Send it as `step` to `live_plan` with the board cursor `at` and the check's **deal** `id`. The steps are `match_invoice`, `create_invoice` (also needs `number` and `receipt`) and `follow_up`. The planner derives the linked invoice and amount from the current records. It rejects unavailable actions. Reopen Review after another change. The local invoice number check cannot detect invoices stored elsewhere.

## 0.35 guided assignment fixes

In **Live work → Review**, builders can resolve two findings without leaving the list.

- **Create project** appears for a won deal with no linked project. Check for existing work first. Enter the owner and estimated hours. The preview creates a project, an assignment and the link back to the deal. A deal already marked won and closed keeps its original version.
- **Assign owner** appears for an open linked project missing an owner. Enter a name to preview the assignment. The project, its hours and the invoice records stay unchanged.

Choose **Preview changes** to inspect the proposed work. **Edit** returns to the form. **Cancel** discards the proposal. Owners can confirm and save. Other builders submit for owner review. Reopen Review if the records changed during confirmation. People with read access can still inspect the source. Nothing sends an email.

For an agent, use the deal ID and current board cursor with `live_plan`. Use `step: "assign_owner"` with `owner` for an existing project or `step: "win"` with `owner` and integer `hours` for a new one. The planner rolls back its simulation. Submit the returned request through the normal approval path. Re-read `live_board` after approval to verify the finding cleared.

## 0.34 financial priorities in Review

Open **Live work → Review**. Start with the first row and read the suggested check at the bottom. For a $100 deal with an $85 invoice, the row shows **$15.00 Below deal**. Confirm the agreed price and any discounts before deciding whether to bill more.

The board checks conflicting or incomplete evidence first. It then ranks invoice differences, closed work without a linked invoice, delivered work with an open balance, and assignment gaps. Within each group it sorts by descending amount and then by deal ID. Opening a row rechecks the company cursor. Ranking runs locally and never sends a message or changes a record.

Each `live_board` check has an `impact` object with its tier, basis, cents, display text, label and suggested next step. Unverified amounts are null and excluded from totals. The board reports integer cents in `review_totals_cents`.

| Field | What it measures |
| --- | --- |
| `invoice_below` | Sum of shortfalls against the linked deal prices |
| `invoice_above` | Sum of excess amounts over the linked deal prices |
| `closed_deal` | Deal value for closed work without a linked invoice |
| `open_balance` | Same verified open amount as `delivered_open_cents` |
| `assignment_deal` | Deal value for work missing a project or owner |

Keep these figures separate. A difference may reflect a legitimate price change, a deal value gives context, and an open invoice may still be within terms. None establishes lost revenue.

## 0.33 linked work review

In Live work, **Review** appears beside Sales and Invoices when at least one deal needs attention. A review opens the matching source record at the top of the list. It does not submit a change. If the record cursor changed while the list was open, the first click refreshes the evidence instead.

Try **Try deal to payment** in the practice company. Assign the sample deal, then confirm delivery. Before recording payment, select **Review → View invoice**. The practice invoice is INV-108. After recording the full payment, the item clears. Closing practice leaves the real company untouched.

[The checks](../crates/store/src/records/cross_checks.rs) run over the bounded snapshot already used by `live_board`. They follow handoff IDs. Equal amounts, client names or invoice titles alone never join records. Only the highest priority finding per deal appears. Rerun the board after correcting a finding.

The `checks` list contains deal IDs, issue codes, deal amounts, available project and invoice references, and the target tab and ID. `delivered_open_cents` sums open invoices for won deals with a closed linked project, nonempty delivery evidence, consistent clients and matching positive amounts. The UI shows the same sum as USD. A reference is evidence supplied by a user, not independent proof of delivery. An open balance alone says nothing about whether payment is late. These checks do not reconcile partial payments or infer links between separately imported files.

## 0.32 suggestions from local rows

Open **Unpaid invoices → Try sample** as the local owner. Open **1 suggestion** and select **Preview change**. Check the proposed count and accept or reject it. The fresh sample has two rows marked Unpaid. Changing Atlas Design to Reminded drops the count to one. Reminded invoices can still have a balance, so the count describes the status only. No reminder is sent.

[The detector](../crates/store/src/opportunities.rs) checks a space on entry and when the viewer loads a new world revision. It does not use a timer or a model. Eligible apps have an independent static tip, subtitle or hint and a status field named `status`, `stage` or `priority_status` on a repeated row. The field must read an item column directly or map its index to literal stage names. Only literal local lists of 2 to 500 rows are considered.

Two rows with the same recognized value can trigger a suggestion. The first qualifying status wins. The order is blocked, overdue, unassigned, unpaid, then new. New requires a sales stage map with Contacted and Won. These are recorded labels, not inferred deadlines or promises of savings. The detector does not evaluate a connected company view or inspect attachments.

The board stores the aggregate evidence and proposed rule without the underlying rows. Matching dismissed or taken suggestions stay suppressed on refresh. Replacing the original tip requires explicit approval. The preview rechecks the owner, revision, open suggestion and current data inside the same transaction that stages the proposal. Acceptance uses the existing revision guard. The regular suggestion path remains available for requests written by the user.

## 0.31 live totals and conditional guidance

Open a fresh **Unpaid invoices** sample. In the prompt, ask the builder to use `adapt` to replace the tip with the total for invoices that still need a reminder. Ask it to recommend a collections review at $3,000 or more and a routine check below $3,000. The first sample starts with $3,050 in that category. After approval, click the status of Atlas Design to mark it reminded. The amount should fall to $1,250 and the recommendation should change. No email is sent.

For a direct preview use the current revision and the ID of your sample space. The example uses the zero-based amount column 2 and stage column 3. Stage 0 means unpaid with no reminder. Reminded invoices are excluded even if the balance is outstanding.

```sh
./medium adapt <<'JSON'
{
  "base": 1,
  "author": "builder",
  "space": "invoices_1",
  "id": "tip",
  "text": "Needs a reminder (USD)",
  "sum": {"source":"entries","amount":2,"column":3,"equals":0},
  "rule": {"at_least":3000,"above":"Review collections","below":"Routine check"},
  "preview": true
}
JSON
```

- Choose either `sum` or `count`. The optional filter matches one literal value. For sums, every row needs a numeric amount, including rows currently excluded by the filter. Totals use the existing numeric engine, round to two decimals for display and compare that same rounded value. Use this for operational guidance. It is not an accounting ledger.
- The optional rule selects `above` at equality. The preview returns both branches and the current rendered text. The existing desktop overlay shows the current result. No extra worker, timer or model call is needed when the list changes.
- To offer navigation, include both `open_above` and `open_below` in the rule. Use other existing app IDs. A click opens the matching app. The engine never schedules work or writes business records from these rules.
- Approve and undo through the same proposal path described below. A reversal restores the original text and removes the generated navigation only when both still match. Later changes to the list survive.

## 0.30 reviewed changes in generated apps

An agent can use the CLI or MCP tool `adapt` to change one independent, static text label in a non-home space. For example, in a repair tracker with a list of job rows and status in column 1, the following request previews how many jobs are open. Replace the revision and identifiers with the ones from your app.

```sh
echo '{"base":1,"author":"builder","space":"repairs","id":"caption","text":"Open repairs","count":{"source":"jobs","column":1,"equals":"open"},"preview":true}' | ./medium adapt
```

- Omit `count` to suggest a plain label. Use `count` with only `source` for a total. A filter takes a zero-based column and a literal string, number or boolean.
- Omit `preview` to queue the change for the existing desktop review controls. The result includes the proposal number and the rendered text before and after. An owner can accept or reject. Ordinary builder operations still follow their existing policy.
- For an accepted proposal, request a reversal with the current revision, for example `echo '{"base":3,"author":"builder","undo":1}' | ./medium adapt`. Approval restores only that label. If the text has since changed, the reversal is refused.
- A new world revision invalidates pending adaptation approval. Refresh the app and prepare a new proposal. A changed count after approval is expected and does not itself prevent a reversal.

[The store](../crates/store/src/adapt.rs) constructs the expression locally. Raw operations, editable targets, directly referenced labels, computed targets and connected list sources are excluded. The same SQLite transaction reads the pending proposal, checks the local owner role and revision, and records the decision. Member seats follow the existing trusted-local model. This path adds no worker or model call of its own.

## 0.29 shared app changes

[AppRule and AppChange](../crates/store/src/records/trials.rs) map a retained checklist to one of three local display rules across Company sales and Company invoices. The builder and preview share the same row and status expressions. Both the status and dashboard count use the same client and stage predicate. No data joins run outside the existing projection. A won deal is in scope regardless of billing history.

Approval commits the label and optional dashboard count in one revision. The owner must review again if the app revision, trial, direction or target fields differ. Undo recognizes each generated expression independently, preserving later custom edits and supporting the status-only 0.28 invoice change. The existing one-trial limit still applies. This mechanism does not authorize arbitrary model-generated operations.

## 0.28 invoice label changes

The first trial-driven builder change is deterministic. A kept payment reminder checklist enables a preview for the standard Company invoices app. The owner sees a representative row even if no unpaid invoice qualifies today. The client name is embedded as a string literal in the shared expression and persists in the revision log. No model call, background worker or record mutation is involved.

The [trial store](../crates/store/src/records/trials.rs) checks the revision, retained trial and expected status expression inside the same write transaction as the builder patch. The generated row mapping is shared with the [app builder](../crates/viewer/src/starters.rs). Undo patches only the matching display expression. Later edits to other fields survive. The general revision restore mechanism can independently bring back older versions of an app.

## 0.27 checklist trials

The [trial store](../crates/store/src/records/trials.rs) supports one active, reviewable or retained checklist per company. Starting a trial compares the displayed history against fresh owner-only data under an immediate transaction. It snapshots distinct references and their recorded outcomes. A generated token binds matching guided previews to the trial state. The existing record transaction checks the token, state and explicit acknowledgement before committing. A stale or missing check rolls back the entire change.

No polling worker or external service controls expiration. SQLite compares UTC epoch seconds on read and write. Active trials capture at most 100 new references in addition to the retained baseline. The app updates trial counts from linked outcome records within the measurement window. The baseline and completed comparison stay fixed. Removing the trial clears both tables. The existing audit log and decision history have separate lifetimes.

## 0.26 recorded outcomes

[Outcome tracking](../crates/store/src/records/outcomes.rs) runs inside the record event transaction after event insertion. It only processes relevant committed changes. Matching uses record IDs, typed links and transitions from the same batch. Saving a proposal or preview cannot add a result. A reopened parent or withdrawn note invalidates a linked result. Deleting a decision removes its result through a SQLite trigger. At most one outcome row is retained per indexed decision. No historical event scan runs on startup.

The owner-only decision query joins the later event timestamp and computes elapsed seconds. The [desktop summary](../crates/viewer/src/outcomes.rs) selects the newest decision for each normalized client name, topic and reference. Delay medians include only linked results. Rule-based suggestions compare the observed and total case counts for each repeated client and topic. The trial control rechecks history, preserves existing drafts and never submits a request automatically.

## 0.25 decision history

The [decision index](../crates/store/src/records/memory.rs) stores a topic, client label, reference and target key against the record event sequence. The native guided write and index insertion share an immediate SQLite transaction. The latest 100 entries are retained per database. A replay returns the original receipt before indexing. No prior events are backfilled.

Owner-only reads resolve current target status and verification notes from local company records. [Context matching](../crates/viewer/src/decision_memory.rs) compares trimmed client labels and topics, prioritizes identical references and counts distinct other references. Name matching is a hint only. No prior decision authorizes another write. Clearing uses a sequence cutoff so a later decision cannot disappear during confirmation. It does not delete the event log or the underlying records.

## 0.24 guided actions

The [resolution planner](../crates/store/src/records/resolution.rs) receives typed fields from native findings. It checks owner permissions, company identity, record versions and active children. It runs the proposed operations and watch refresh inside a transaction that is rolled back. The viewer binds the dialog to the original evidence and watched source stamps. Confirmation rechecks those stamps and the active finding before submitting the exact preview. The write transaction checks the actor, company and cursor. Afterwards Kitsune reads back the target and compares the stored fields with the preview.

The planner can create an unpaid invoice and reminder, a project and active assignment, or a review item in the verification workflow. It does not alter source spreadsheets or deliver notifications externally. Local file metadata checks and SQLite writes are separate operations. The database transaction does not lock a spreadsheet.

## 0.23 proactive checks

[Attention](../crates/viewer/src/attention.rs) holds session-only findings derived from verified table snapshots. The overview checks invoice conflicts before suggesting payment follow-up. Missing invoice suggestions require a single sales source and a single invoice source with populated order IDs throughout. Client-name matches on projects provide context only. Date checks use the local calendar, checked once a minute while a watch exists.

Dismissing an item hides the specific evidence in memory. A change to the finding list closes open detail views. The desktop checks source stamps before preparing a prompt and refuses to replace an existing draft or attachments. The request contains quoted evidence and no file attachments. Only the user can submit it. Existing automation rules remain independent.

## 0.22 multiple live sources

The viewer tracks up to three unique workspace and path pairs with one file per table. The first element owns the Files controls. The scheduler finishes an outstanding scan before starting the oldest due source. Each watch has its own cancellation flag, stamp, table digest, rule and pending review. The review key includes the workspace, path and stamp. A failed scan stops only that source.

The [overview](../crates/viewer/src/overview.rs) uses the latest verified snapshots. It recomputes when opened or refreshed, with no filesystem access while painting. Groups use trimmed, lowercased client names. Invoice checks require a unique order reference, matching name, amount in cents and won stage. Multiple invoices against a single order are flagged for review. Duplicate source categories are omitted from the corresponding aggregate. These checks never merge records or create payment events.

## 0.21 invoice and project alerts

The [deadline tracker](../crates/viewer/src/deadlines.rs) reads bounded raw cells from delimited files. Dates use SQLite local calendar boundaries for 0, 7 or 30 days. A watch reuses its in-memory rows across date changes. Unchanged source stamps skip parsing. Alerts log summaries through the same owner and token checks as other local rules. They have no unattended record-writing path.

Invoice previews compare the latest sample with the activation or last accepted baseline. Invoice numbers are unique within the file. A changed customer or amount, or a paid invoice reverting to open, stops the watch. Preview uses the existing live invoice planner. Submission checks the file stamp, pending rows and record revision. Company records can differ from the file until the user confirms. Project deadlines are local information only.

## 0.20 saved sales rules

[Local rules](../crates/store/src/records/rules.rs) are indexed by owner, workspace and path in the local SQLite database. Approving a rule rotates a token, which the active watch holds in memory. The list API returns the sentence and 20 latest events per rule. Historical entries can include customer names in conflict messages. No startup task reads or executes saved rules.

The sales transaction checks the token and writes the saved-deal count in the same transaction as the record changes. Pausing clears the token. Stopping the watch or encountering an error discards the active rule. The [Automations panel](../crates/viewer/src/automation_panel.rs) loads history on demand. Resume requires a linked source, a verified baseline and a fresh confirmation. Removal clears the saved preference and activity only.

## 0.19 owner-approved watched orders

The Files panel offers a constrained [sentence parser and rule](../crates/viewer/src/watched_sales.rs). Approval binds the active watch to the current owner and company. Existing and pending IDs seed the exclusion set. Each valid sample adds all observed IDs to that set, including orders below the threshold. Future edits to those IDs stay outside automatic saves. Dropping the watch discards permission. No startup job or network service is required.

The [sales planner](../crates/store/src/records/pipeline.rs) receives at most ten selected rows. It plans against the current cursor and rejects setup operations or anything outside version-zero contact, deal and task inserts. The transaction checks the actor against the approving owner, validates the company and checks the revision. A failed batch disables the rule. Already committed records remain. The file refresh and the CRM batch are separate commits. The rule does not run on the agent protocol.

## 0.18 watched sales

[Order comparison](../crates/viewer/src/watched_sales.rs) reads the bounded raw cell sample of a delimited source. It preserves leading zeros, compares case-insensitive order keys and sums won amounts in cents. The Files panel offers only additions since the initial read or last accepted batch. Stopping the watch drops this session state.

The native sales planner checks client and order conflicts, reuses a unique contact by name and prepares a task for each new open deal. Review uses a snapshot. Before submission the viewer checks the source stamp and pending rows, and the store checks the record cursor. A submitted proposal is frozen for its owner. Approval does not reread the file. Source files, table updates and CRM writes have separate lifetimes. No unattended CRM mutation or outbound delivery runs here.

## 0.16 calendar export and Mac packaging

The [calendar exporter](../crates/store/src/records/calendar.rs) checks the owner, record revision, open task and matching deal contact at export time. Each task version and calendar day has one opaque event UID and timestamp. The exporter folds UTF-8 text and escapes calendar punctuation. It uses the existing private, non-overwriting file publisher. Re-exporting identical data verifies the original bytes. A new day or task version produces another file. An export is not proof that a person imported an event.

Use `./build --offline -j1` with cached dependencies, then `packaging/macos/package --preview`. The [packager](../packaging/macos/package) signs the nested executables and app locally, verifies the unpacked ZIP and writes its SHA-256 checksum. Preview builds are for local testing. Test the fictional Hosting task before attempting any real import.

For an authorized public release, supply a Developer ID Application signing identity through `KITSUNE_SIGN_IDENTITY` and an existing notarytool Keychain profile through `KITSUNE_NOTARY_PROFILE`. Running `packaging/macos/package --notarize` contacts Apple for timestamping and submits the application for notarization. It requires ticket validation and Gatekeeper assessment before producing a distribution archive. Both modes refuse to replace existing bundles in their output directories. No mode publishes a download or updates an installed copy.

## 0.15 project scope and delivery recovery

The [hours workflow](../crates/store/src/records/scope.rs) uses a named view and a numeric watch. The watch adds related values and compares the sum with a selected field on the parent. Existing relationship limits apply, including 100 linked entries per project. The overview reports an error if it cannot compute a complete total. Approval rechecks incoming links so two reviewers cannot approve competing previews based on the same balance.

The [test connector](../crates/store/src/records/delivery.rs) implements the first delivery exercise using a private folder beside the database. A single SQLite transaction saves the decision, changed records and an optional outbox row. After commit the connector stages the JSON file and publishes it with a non-overwriting hard link. A retry compares bytes before confirming delivery. A crash can leave a pending or checking row. An owner retries from Test receipts. No network integration or automatic retry daemon runs in this preview.

The [integration tests](../crates/medium/tests/record_protocol.rs) check CLI and MCP previews, local approval and receipt verification. The [store tests](../crates/store/tests/company.rs) cover restart after publication, file conflicts, rejected permissions and concurrent time entries.

## 0.14 cursor targeting and build latency

A queued section stays in the progress panel until its process starts. A builder points to a visible element in its own region. Resolve the target in the current projection with parent scrolling and viewport clipping applied. When a section disappears behind another tab, remove its pointer. The progress panel continues to show activity for other screens.

Navigation gets the first available builder and its first repair takes priority. A minor static label overflow can be resolved with a small type adjustment only after the entire region passes validation again. The preview streams its first change immediately and batches later changes to reduce world writes. Resource limits remain in force.

The behaviour audit retries a hidden editor action that fails on an empty selection by following visible controls on a copy. The search is bounded to four actions and sixteen attempts per audit. An unreachable action or a failure after selection stays in the report.

## 0.13 visible build progress

The [build feed](../crates/store/src/build_feed.rs) holds one replaceable row per request and section. The CLI publishes explicit milestones. The viewer reads the request ID from the child’s private report and refreshes the [cursor cards](../crates/viewer/src/build_status.rs) with the existing side panel timer. The activity log can rotate without resetting the count. Containers and split parents do not count as finished sections. The percentage covers section completion only. Final review has its own phase.

The first screen has priority over hidden screens. Most retries move behind work that has yet to start. Navigation gets one priority retry. The scheduler keeps its existing resource limits. Streaming providers can expose incremental preview operations, while providers that return a single answer expose only milestones while the engine waits. Status phrases come from operation types and validation results. Never use model reasoning or unfiltered tool output for these labels.

For a local check after building, run `python3 crates/medium/tests/build_progress.py` on macOS. It uses a disposable database and a simulated command-line builder. Confirm that the first failed section is retried after the next section starts, streamed labels appear, and terminal cleanup clears the feed.

## 0.12 automatic follow-up drafts

The [sales workflow](../crates/store/src/records/automation.rs) runs inside the existing SQLite writer transaction. The default is off. An owner enables the built-in sales schema and rule combination at a known record cursor. The engine checks the current sales report immediately, after committed record operations and after review decisions. Simulations and file reads do not run the workflow. There is no polling thread, model call or delivery service.

One policy row points to at most one pending automatic proposal. The workflow waits behind existing manual reviews. The same validation and dependency checks apply to both proposal sources. The owner who enabled the policy must still have that role at approval. The engine withdraws obsolete drafts, leaves ambiguous evidence for a person and remembers rejected deal versions. A savepoint isolates failures while preparing an automatic draft. Check the policy issue field if an expected draft is missing.

Run the [company tests](../crates/store/tests/company.rs) for restart, revocation, duplicate decisions and concurrent evidence changes. Verify the Mac practice path with an already completed deal. A fresh practice copy uses an in-memory store and leaves the saved tutorial intact.

## 0.11 company files

The [store projection](../crates/store/src/records/workspace.rs) defines the virtual paths. A single SQLite read transaction pins the record cursor and the world revision. The desktop browser loads a bounded snapshot on a background worker. CLI and MCP clients can read individual records, links and schemas directly or group up to 64 paths in one call. A complete export is limited to 2,048 files and 8 MiB. A company that exceeds the snapshot limit needs selective reads or paginated queries.

Cache entries by company and both revisions. Poll `workspace_changes` from the last processed cursor, discard invalidated groups and refetch changed paths. An edited relationship affects the previous and new targets. Invalidate the app and worker inventory when the world revision moves. Pin both revisions on subsequent reads and restart the read if either has changed.

The [agent guide](agent-guide.md#company-files-evidence-and-decisions) gives a reproducible example. Verify that a selected edit shows the expected field diff, a preview leaves the watch unchanged and approval updates the evidence. A restore proposes another transaction and retains the original event. Refuse to reverse an event when the affected records or links have since changed.

The desktop browser and CLI can create private directories on request. MCP accepts virtual paths only for this interface. No directory is mounted or watched for writes. The app inventory omits worker prompts, live values and host paths. All members can read company records, so keep private data out of shared fields.

## 0.10 company insights

[Analysis](../crates/store/src/insights.rs) reads the eight most recent links in the current workspace, one at a time via the shared scheduler. It checks the source stamp before and after each read. CSV, TSV and XLSX use the first 400 data rows and 24 columns, with 200 characters per cell. Excel uses the first worksheet. Documents supply up to 16,000 extracted characters for references to customers with ownership issues. Rows are logical records starting at 2 after headers. Document line numbers refer to extracted text. The sample uses five embedded files and a fixed date. Real scans use the local calendar.

Roles use header aliases. A customer list needs a customer name and owner. Sales use an order reference or a stage plus customer and amount. Invoice checks use an invoice reference, payment status and an ISO due date. Projects use a project or task column. Matching names ignores case and repeated whitespace. Billing comparisons require exact order IDs. A missing link only describes the reviewed rows. Files can cover different periods or share a name without representing the same entity.

Amounts use integer hundredths. Mixed currencies, ambiguous numbers, partial coverage or duplicate order references can suppress a monetary total. Figures are per file. The dashboard never adds receivables to won sales. Findings include source references, a reason and a next action. The display and checklist are limited to 160 findings.

[Desktop review](../crates/viewer/src/intelligence.rs) is in memory. Closing the review cancels outstanding work cooperatively. Saving writes a new local CSV with spreadsheet formula prefixes escaped. Preparing an AI request checks source freshness, protects existing drafts and stages relevant files. Only the user sends it. No customer records, ownership assignments or payments change during analysis.

Run the store tests and the isolated desktop walkthrough described below. Verify the sample separately from real file linking. The walkthrough checks both, including an unsent request and a saved checklist.

## 0.9 workspace files

The [Files view](../crates/viewer/src/workspace.rs) belongs to the current space. The [local catalog](../crates/store/src/links.rs) records paths, source stamps, column names and summaries in SQLite. It is separate from agent file grants, the operation log and shared app documents. Successful builds associate the sources with the reported destination. A file dropped and then discarded should leave no link behind.

[Streaming readers](../crates/store/src/stream.rs) keep a 400-row sample and record a CSV seek position every 256 records. A page request seeks near the requested row and reads at most 256 records. Quoted newlines count as part of the record. The Excel reader walks the first worksheet by cell, with archive limits of 2,048 entries and 64 MiB declared uncompressed size. Calamine can still load shared string tables. CSV browsing beyond the sample does not increase what the agent sees.

By default a watch ends on navigation. Up to three verified tables can now stay live until the viewer quits. The [Files panel](../crates/viewer/src/workspace.rs) keeps the original space and path together. A five-second timer schedules a metadata check on a worker. Only changed sources enter the bounded scanner. Dropping the watch signals cancellation and disconnects the result channel. Before applying a read the viewer checks the link, target label and source stamp again. No permission persists across launches. The first read must match the existing data. Later reads compare source stamps, column names, table shape and a SHA-256 digest of the prior data. Updates use a revision-checked commit. An incompatible change pauses refresh. The user can review the source and import a separate table. A shared column label is a comparison suggestion, never a verified join.

The isolated viewer walkthrough covers persistence after reopening the database, private paths in app exports, source refresh and schema drift, file comparison, text editing, export and unlinking. The store test reads a 1,001-row CSV with embedded line breaks. Use the [file examples](../demo/sales.csv) with the [customer list](../demo/customers.csv) to try comparison manually.

## 0.8 scheduling and desktop feedback

The background runner in [work.rs](../crates/medium/src/work.rs) owns a Tokio runtime. Its scheduler awaits the next job completion with a 400 ms timeout for external database changes. It drops the database connection before waiting. Blocking harness work runs in a bounded pool. Each worker has a watch channel carrying its latest 12 progress lines. Duplicate updates are suppressed and the subscriber samples at most ten times per second. The final answer uses a separate revision, so a slow viewer can miss intermediate states and still receive the outcome.

### Shared resource scheduling in 0.8.1

The planner chooses independent regions. [The scheduler](../crates/store/src/scheduler.rs) controls when an agent process, file extraction or connector fetch can start. A coordinator never holds a slot while waiting for its children. [Build passes](../crates/medium/src/deep.rs) poll every sibling, so a queued task cannot prevent other tasks from finishing. Background builds request one builder at a time and the runner accepts as many jobs as the limit below allows.

Each user has one private temporary queue shared across participating processes and databases. Each ticket is an empty file whose name records creation time, owner PID, priority, estimated memory cost and requested concurrency. A short exclusive lock serializes admission. A second lock belongs to the ticket owner. The next scan discards tickets whose owner exited. The queue stores no prompt, filename or document contents. Work interrupted by a crash is never automatically resubmitted to an AI provider. The next runner marks abandoned jobs failed.

The default limit is four (two before 16 December 2026: a builder mostly waits for its model, and one was measured at about 230 MB). Set `KITSUNE_PARALLELISM` from 1 to 4 before launch. The smallest active request limit wins, with one logical CPU left out of the calculation where possible. Interactive guidance and file reads go first, followed by builds, workers and syncs. A waiting task gains one priority level every 15 seconds. The queue timeout is 180 seconds. Stop removes a waiting task or signals its running process group. An active native document read can finish after cancellation. Removed attachments discard late previews.

macOS samples CPU tick deltas, free plus inactive memory, memory pressure when available, and the free space on the temporary volume. Samples are cached for 750 ms per process. After the first CPU sample, utilization at or above 85% reduces the limit to one. Memory warnings, estimated available memory below 2,304 MiB or disk space below 4 GiB also reduce it to one. Critical memory pressure or less than 512 MiB available memory or disk space pauses new starts. Existing work drains normally. Memory estimates of 256 MiB for extraction, 384 MiB for sync and 768 MiB per agent help decide whether a second job fits with 1 GiB of headroom. These estimates do not cap subprocess allocations or internal thread counts.

Use `./medium scheduler` for a snapshot or open Activity in the desktop app. Run `python3 crates/medium/tests/worker_flow.py`, `python3 crates/medium/tests/shared_queue.py` and `python3 -B crates/medium/tests/cancel_queue.py` after a release build to exercise simulated workers in isolated worlds. Their PATH contains only the test stub. Run these when the shared queue is idle.

The [desktop attachment flow](../crates/viewer/src/files.rs) reads one file at a time off the UI thread. A bounded channel wakes the window on completion. Removing an attachment discards its preview when it arrives. File metadata is checked again before sending. Each desktop job writes its result to a private unlinked file. [Result handling](../crates/viewer/src/result.rs) reads the report after exit and presents steps in the destination workspace.

For the isolated desktop test, build first and set `KIT_TEST_ENGINE="$PWD/target/release/medium"` when running `cargo test --release --offline -j1 -p medium-view -- --test-threads=1`. Set `KIT_RENDER_DIR` to an existing temporary directory to inspect the generated screens.

## 0.7 desktop integration

Start with the [user walkthrough](live-work.md). The [planner](../crates/store/src/records/pipeline.rs) builds typed operations from reviewed input. The desktop controls are in [flow.rs](../crates/viewer/src/flow.rs), [flow_panel.rs](../crates/viewer/src/flow_panel.rs) and [columns.rs](../crates/viewer/src/columns.rs). A handoff links the deal ID to a project, receipt reference and eventual invoice. The planner enforces the sequence for this workflow. Low-level record operations remain available to trusted local owners. The [agent guide](agent-guide.md) describes the saved views and MCP calls.

Run `cargo test --release --offline -j1 -p medium-store --test pipeline -- --test-threads=1` with dependencies cached. The tests cover stale previews, atomic import, permission checks, payment reconciliation, restart and repeated app edits. Use the desktop walkthrough below to test the actual controls.

## Implementation checkpoint

The first record implementation is in [the kernel](../crates/kernel/src/records.rs) and [the SQLite store](../crates/store/src/records.rs). Run the [studio exercise](walkthroughs.md#records-that-outlive-a-screen) and [record tests](../crates/store/tests/records.rs). The current wire format is in [the agent guide](agent-guide.md#organization-records). The examples further below describe a target protocol.

The local runtime now includes private checkouts, virtual reads, explicit file proposals, reversible simulations, persisted relationship rules and a desktop decision panel. See the [working protocol](agent-guide.md#company-files-evidence-and-decisions). The sample and the real desktop database are separate. The desktop guide writes confirmed deals, projects and invoices directly. Assignment, reminder and task suggestions require review. Agent changes go through proposals when using the proposal interface.

### From description to a working view

1. [Intake](../crates/viewer/src/intake.rs) runs only on request. The selected CLI receives the description as a command argument. Avoid secrets. The parser accepts a known workflow, looks for literal source text and requires an explicit quantity and unit. This check cannot verify meaning. Missing values stay blank and the person confirms the form.
2. [Discovery](../crates/store/src/records/discovery.rs) creates the profile on first save and installs the chosen types, view, watch and record in one versioned write. Add a workflow here and extend [the mixed company test](../crates/store/tests/discovery.rs) to ensure unrelated checks stay unchanged.
3. [The desktop panel](../crates/viewer/src/company.rs) prioritizes pending reviews, then the workflow with the most outstanding rows. It opens the page with the first unresolved item. Follow-up actions use simulation, proposal and owner decision. A local reminder has no scheduled notification or delivery service.

To reproduce the screenshots, set `KIT_RENDER_DIR` to an existing empty directory and run `cargo test --release -j 1 -p medium-view walkthrough_uses_the_actual_desktop_controls`. The test uses a temporary database and a simulated agent reply.

### User-defined requirements

[Process](../crates/store/src/records/process.rs) compiles one subject and one evidence requirement into two record types, a view and a watch. Generated identifiers keep labels out of operation names. Creation includes the first item and, if needed, the organization profile in a single owner write. The desktop reconstructs a workflow only when the immutable schema, view and watch match the compiler output. The view description stores the subject and the watch reason stores the canonical sentence. Preserve that format when localizing the interface.

The check joins by record ID. A linked active evidence record establishes coverage. Its reference is a human assertion, without file or signature verification. The desktop proposes the link and the owner decides. Direct owner writes through the record API still apply immediately. Each company supports at most 32 watches including built-ins, with up to 500 rows per watch. Test isolation with two identically named items, two independent workflows and a stale cursor. The desktop walkthrough also reopens the database after an approval.

A watch stores its immutable rule, explanation, most recently evaluated cursor and bounded results. Relevant record types trigger reevaluation in the committing SQLite transaction. Unrelated writes skip that rule. There is no polling worker or inference cost. Results represent current evidence, with one row per matching record. They do not create a pending task automatically. Rejection leaves the underlying issue visible. Storage failures abort the write. Oversized reports explicitly report an error.

The [company tests](../crates/store/tests/company.rs) cover restart, stale evidence, isolation and an independent staffing example. The [desktop tests](../crates/viewer/src/company.rs) exercise the practice buttons and a first company. Remaining work includes granular permissions, selective rebasing of competing proposals, durable scenario branches and reliable external delivery.

## The outcome to build toward

On Friday the owner of a studio asks Claude to find open deals that need a next step. Claude returns three groups with evidence. The owner corrects one ambiguous relationship and approves two tasks. Before the approval arrives, a colleague has already created one of them. Kitsune explains what changed and offers a revised proposal with just the remaining task.

On Monday, Codex starts with an empty conversation. It finds the same records, the approved definition of a next step, and the reasons behind Friday’s decisions. The owner can replace the CRM screen without losing any of that knowledge.

On Tuesday a new deal falls through the cracks. A stored rule notices the change and prepares a review without asking a model to rediscover the rule. A model may still help draft a thoughtful message. The owner decides whether it leaves the organization.

**The release test is continuity across a change of person, agent, time and interface.** Ship the smallest complete version of that story first.

## 1. Start from the working system

Kitsune already handles hard parts of the problem. Keep these paths working while introducing organization records.

| Current code | Reuse | Boundary to address |
| --- | --- | --- |
| [Kernel](../crates/kernel/src/lib.rs), `apply_batch` and `share` | Typed state, expressions, pure batch application, user-defined functions and shared values | Matching shared names and shapes synchronize values across spaces. A row needs its own durable identity and version. |
| [Store](../crates/store/src/lib.rs), `commit_as`, `decide` and `world_at` | SQLite transactions, optimistic edits, operation log, proposals and replay | Applying valid operations to a newer world can still violate the business assumptions behind a proposal. |
| [Company catalog](../crates/store/src/extra.rs), `company_records` | Discovery of shared state and the apps using it | The catalog walks spaces and truncates results. It cannot serve as the complete record registry. |
| [Seats](../crates/store/src/people.rs) | Existing member roles and per-person UI state | A server must establish the acting identity and check access to every affected record. |
| [CLI and MCP](../crates/medium/src/main.rs) | Existing discovery, observation, proposal and editing entry points | An agent should be able to ask for deals without knowing a space ID, entity ID or row offset. |
| [Workers](../crates/medium/src/work.rs) and [job storage](../crates/store/src/work.rs) | Authorized model work and progress reporting | Deterministic rules need durable triggers, deduplication and replay independent of model sessions. |
| [Browser](../crates/medium/src/web.rs) and [desktop](../crates/viewer/) | Human review, direct manipulation and inspection | A reviewer needs the proposed business effects and the evidence behind them. |

The store currently serializes the world into its head row and limits world size to 32 MiB. Adding every customer, event and attachment to that JSON would make small edits pay for unrelated records. Keep the UI document small. Put organization records in indexed tables inside the same SQLite database initially. This preserves a single local transaction boundary.

## 2. Choose a question with a verifiable answer

Use fictional data in a disposable database. Build the fixture as test data, independent of any existing personal world. Store money in integer minor units with a currency. Use stable IDs for references and the organization’s time zone for calendar rules.

| Deal | Contact | Stage | Evidence | Expected result |
| --- | --- | --- | --- | --- |
| D1 · Packaging · $9,500 | C1 | Negotiating | Only a completed task | Missing |
| D2 · Website · $14,000 | C2 | Proposal | Open task T2 linked only to C2 | Needs review |
| D3 · Hosting · $2,000 | C2 | Negotiating | Open task T3 explicitly linked to D3 | Covered |
| D4 · Identity · $7,000 | C3 | Won | No tasks | Excluded |

The first rule counts an incomplete task explicitly linked to the deal. A contact-only task is a hint. A human can link T2 to D2 and turn the ambiguous case into a covered one. A task for D3 cannot cover D2 merely because both deals have the same contact.

If a caller lacks access to the evidence required to prove absence, return an indeterminate result or omit the deal according to policy. Never infer a missing task from an incomplete permission-filtered view. Aggregate counts must follow the same access policy.

### Reproduce the baseline today

The following commands exist. Use a fresh shell in the repository root. The database below is a scratch world. Keep that environment variable set for every command in the trial.

```sh
./build --jobs 1
export MEDIUM_DB="$(mktemp -d)/kitsune.db"
./medium discover
./medium look plan net --resolved
./medium history 1
./medium audit plan
```

On the shipped starter data the surplus is 30000. The CRM fixture above is available in the studio exercise. For a baseline, represent its records as ordinary shaped lists, then ask an agent to answer the question using `discover` and `look`. Capture how it discovers the fields, joins the lists, handles uncertainty and verifies the answer. Preserve the trace with synthetic inputs.

## 3. Define ownership and data boundaries

```mermaid
flowchart TD
    Human["Person in a view"] --> Commands["Authorized queries and commands"]
    Agent["Agent via CLI or MCP"] --> Commands
    Commands --> Rules["Typed records, relationships and rules"]
    Rules --> Preview["Proposed effects and evidence"]
    Preview --> Review["Human review or explicit policy"]
    Review --> Commit["Revalidate and commit"]
    Commit --> Records["Records and ordered events"]
    Records --> Views["Updated views and observers"]
    Records --> Queue["Approved external work"]
```

Introduce domain types in the kernel and database access in the store. The kernel should accept immutable inputs and return a result or a structured rejection. Keep provider clients, clocks, credentials, SQL and model calls outside it. Pass time, identity and policy versions in explicitly.

### Proposed storage model

| Table | Minimum durable fields | Purpose |
| --- | --- | --- |
| `record_types` | organization, type ID, schema version, field definitions, relationship constraints | Versioned types that agents can discover |
| `records` | organization, type ID, record ID, row version, body, deletion marker | One authoritative row, independent of any screen |
| `links` | organization, relation, source ID, target ID, version | Indexed traversal and referential integrity |
| `events` | organization, sequence, transaction ID, actor, command, affected IDs, delta, time | Replay, attribution and change subscriptions |
| `proposals` | ID, actor, policy version, read conditions, effect digest, status, expiry | Bind a decision to the exact effects reviewed |
| `capabilities` | ID, version, input and output shapes, rule, examples, tests, scope, author | Discoverable, reproducible behavior |
| `subscriptions` | owner, rule version, cursor, enabled state | Resume durable observation after restart |
| `outbox` | effect ID, transaction ID, destination, idempotency key, status, attempts, receipt | Deliver authorized external effects and reconcile failures |

Namespace every key by organization. Enforce uniqueness and reference validity in the store. Index both directions of each link and the fields used by the first query. Represent a task’s deal link in one authoritative place. If the row body is authoritative, maintain `links` as a derived index in the same transaction and test that it can be rebuilt.

A UI entity references a query or record ID. A selection, hover state or unfinished edit belongs to a seat. A signed contract, deal stage or approved task belongs to the organization. Removing a view removes its bindings. Deleting a business record requires a separate authorized command and an explicit policy for dependent records.

### Migrate without losing existing worlds

1. Version the database schema. Exercise migration on a backup and record counts and checksums before enabling it for a user.
2. Inventory all shaped states. Start with explicit shared names. Offer a mapping for app-local lists. Never equate two fields just because both are called `name`.
3. Preserve valid existing IDs. Generate missing IDs once and retain a mapping from legacy source to canonical record. Report duplicates, incompatible shapes and ambiguous references for review.
4. Import each approved collection transactionally. Compare resolved legacy output with the new projection before switching that collection to record-backed reads and writes. Retrying a completed import must be a no-op.
5. Keep old revisions readable with their original semantics. Mark the migration boundary. Restoring an old layout must never silently rewind current company records or resend an external effect.

**Exit test:** import twice, remove the original CRM space, restart, and construct a second view. Record IDs, links, values and counts must agree. Inject a failure halfway through import and verify that the old view still works.

## 4. Proposed protocol

Use one typed implementation behind the shell and MCP. Advertise supported operations and schema versions through discovery. A caller can request capabilities by business type, with small examples and permission-filtered fields. Pagination must include a stable cursor and a revision or an explicit expiry.

| Operation | Input | Result |
| --- | --- | --- |
| `discover` | Scope and optional type | Readable types, relations, named operations, policy hints and versions |
| `query` | Type, projections, predicates, limit and cursor | Rows, evidence references, completeness and read version |
| `observe` | Saved query or rule, event cursor | Relevant changes, with a resumable cursor |
| `propose` | Typed intent, targets, preconditions and request ID | A durable reviewable plan |
| `simulate` | Proposal ID and optional changed assumptions | Before and after values, blocked effects, uncertainty and dependencies |
| `commit` | Proposal ID, reviewed digest and idempotency key | Receipt, conflict or renewed review request |
| `explain` | Decision, result or effect ID | Input versions, rule, evidence and approvals visible to this caller |

Start with a narrow set of typed predicates, relationship traversal and named actions. Reject unsupported operators. Bound result sizes, recursion, work per request and observation rates. Return a short recovery hint with errors such as `ambiguous_link`, `stale_evidence` and `permission_changed`.

### Example exchange

The following JSON is a proposed wire contract for a registered rule. The runtime supplies the authenticated actor. The request cannot select its own privileges.

```json
{
  "op": "query",
  "type": "deal",
  "where": {"stage": {"in": ["proposal", "negotiating"]}},
  "select": ["id", "title", "next_step_status"],
  "explain": ["next_step_status"],
  "limit": 25
}
```

```json
{
  "at": 41,
  "rule": "next_step_status@1",
  "complete": true,
  "rows": [
    {"id": "D1", "title": "Packaging", "next_step_status": "missing", "evidence": ["T1:completed"]},
    {"id": "D2", "title": "Website", "next_step_status": "needs_review", "evidence": ["T2:contact_only"]},
    {"id": "D3", "title": "Hosting", "next_step_status": "covered", "evidence": ["T3:open"]}
  ]
}
```

```json
{
  "op": "propose",
  "request_id": "friday-review-01",
  "based_on": 41,
  "actions": [
    {"action": "task.create", "deal": "D1", "title": "Confirm packaging decision", "if": {"next_step_status": "missing"}}
  ]
}
```

The server derives the complete read conditions from evaluation. A model can suggest a condition, but it cannot omit a required policy check. An approved operation must produce a stable receipt even when the client loses the response and retries.

## 5. Make a preview trustworthy

A branch is an overlay of tentative writes on a versioned read snapshot. Store the changed objects and their dependencies. Compute the same derived values that the live view would show. Keep external operations as descriptions until authorized execution. Mark estimates, stale connector data and effects that cannot be simulated.

The reviewer should see a sentence like “Create one task for Packaging. Website still needs a decision. No emails will be sent.” Clicking Packaging reveals the deal, its completed task, and the rule that selected it. Editing the proposal creates a new digest. If a person selects only part of a batch, recompute the remaining dependencies and show the revised outcome.

### The race to test first

1. At revision 41 the query finds no open task for D1. A proposal records that absence.
2. At revision 42 a teammate adds an open task to D1. The deal row itself has not changed.
3. The owner accepts the original proposal. Inside a write transaction, recheck permissions, the proposal status, the approved digest, and the predicate **“no qualifying task exists.”**
4. Return `stale_evidence` with the newly relevant task if the reviewer may see it. Create no duplicate. A change to D4 alone should leave the proposal valid.

A row-version comparison on D1 alone misses this race. For the first implementation, re-run the bounded predicate under the write lock. Add range-version indexes only after profiling. Read and transition the proposal inside the same transaction so two reviewers cannot both commit it.

Commit the local changes, event log, approval receipt and outbox entries together. Never hold SQLite’s write lock during network calls. A dispatcher delivers effects after commit, using provider idempotency keys where available. If a provider times out after accepting a request and offers no deduplication, mark the outcome unknown and reconcile before retrying. Undo can compensate for some effects. It cannot recall an email someone has already read.

## 6. Turn a correction into a reusable capability

When the owner links T2 to D2, save that fact. Separately offer to adopt the general rule “a contact-only task requires review.” Show examples of records whose status would change. A single correction does not authorize a new organization-wide rule.

A publishable capability carries a name, version, owner, purpose, input and output schemas, permission requirements, dependencies, test cases and a rollback target. Reuse existing pure functions where possible. Treat a model-generated rule as a proposal. Run tests on fixtures, compare outputs against a sample, obtain approval, and pin the version used by each observer.

For a continuous check, consume ordered events from the last acknowledged cursor. Re-evaluate affected deals and emit one review item when a deal enters the missing state. Persist the cursor and the review item atomically. Replaying events must produce the same result. Suppress self-triggered loops. A disabled rule must stop producing work.

Use a model for judgment or drafting when a person has enabled it. Routine checks should run with both model CLIs closed. Persist the rule and the reason for its adoption so another agent can explain it in a fresh session.

## 7. Build in vertical slices

| Pull request | Deliverable | Merge condition |
| --- | --- | --- |
| 1. Baseline | Synthetic fixture, expected outcomes and a protocol-v2 trace | A reviewer can reproduce the ambiguity without model credentials. |
| 2. Records | Schema registry, durable IDs, links, record-backed reads and migration of one collection | Import is repeatable and deleting the view retains the data. |
| 3. Query | Permission-aware discovery, typed queries, evidence and CLI/MCP parity | Both interfaces return identical allowed results for D1–D4. |
| 4. Review | A live review surface, isolated simulation, approval and an atomic local commit | Concurrent task insertion, revoked access and duplicate approvals are handled correctly. |
| 5. Reuse | Registered next-step rule, event cursor and restart recovery | A new deal generates one review item without inference. A fresh agent can explain why. |
| 6. External delivery | One opt-in connector in a test environment, with receipts and reconciliation | Fault injection covers timeouts, partial failures and retry after restart. |
| 7. Generalization | A second workflow for a studio comparing contracted scope against logged work | The same protocol supports it without a CRM-specific kernel branch. |

Keep the first five slices local. A real customer integration should follow demonstrated correctness on fixtures. A filesystem projection can later expose scoped records to familiar shell tools. First measure whether it improves discovery or reduces work compared with the typed protocol.

## 8. Evaluate the promise

Compare three approaches on identical synthetic data and permissions. Use the existing entity protocol, the proposed record protocol, and a conventional API baseline when available. Keep model version, prompt, context budget and machine constant. Run agents sequentially with fresh conversations. Record failed and interrupted trials. Separate model time, local computation and remote latency.

| Measure | Initial target | How to check |
| --- | --- | --- |
| Business correctness | All four classifications correct, no inferred deal links | Compare IDs and evidence with the fixture oracle. |
| Discovery | At most three engine calls from a cold session to an evidence-backed answer | Count calls and bytes, including discovery and retries. |
| Concurrency | Zero duplicate tasks or unauthorized writes | Race two clients, insert a task during review and revoke a role. |
| Continuity | No manual transfer of chat history | Claude creates the proposal, Codex explains it in a separate session, then reverse roles. |
| Repeat execution | Zero model calls for the deterministic check | Restart the runtime with model access disabled and replay events twice. |
| Local preview | Target p95 under one second for 1,000 proposed local changes | Publish hardware, fixture size, sample count, memory peak and cold versus warm timings. |
| Human review | Reviewer can identify the changed records, reason and external consequences | Ask a person to predict the result before approving. Record errors and time. |

These are proposed release gates. Historical app-generation numbers in [the benchmark](quality-benchmark.md) measure a different task. Report model tokens, tool payload bytes, wall time, peak memory, human corrections and uncertainty separately. Never extrapolate from one run. Start with the four deals, then scale in bounded steps on a machine with sufficient headroom.

### Run existing checks

```sh
cargo test --release --jobs 1 -p medium-kernel -p medium-store
python3 spec/run_python.py
```

The Python conformance script checks the legacy reference subset. Add Rust integration tests for the new contracts and fixture replay. Browser and native reviews need separate interaction checks. Scripts in `evals/` can spend agent quota. Obtain authorization for authenticated runs and use temporary databases. Keep personal data, provider logs, secrets and invitation links out of published fixtures.

## 9. Demonstrate the result to someone outside the project

Give a studio owner the four fictional deals. Let them ask the question in their own words. Show why the Website task needs clarification. Let them make that decision. Have a second person create a Packaging task while the first person is reviewing. The stale proposal should stop and explain itself.

Close the original agent. Open a fresh one and ask, “What did we decide, and what will happen next Friday?” Then remove the original view in the disposable world and recover the same answer through a different view.

If that works, the team has kept a piece of operational knowledge it can inspect, change and use again. That is the milestone worth releasing.
