# Kitsune walkthroughs

Step-by-step exercises for the Mac window, your own files, a team, and the command line. Each one uses fictional sample data unless it says otherwise. For what Kitsune is and how to start it, see the [README](../README.md).

## Put a follow-up on your calendar

Open **Explore a sample company** and choose **Plan in Calendar** beside Morgan’s Hosting deal. Select **Tomorrow**, **In one week**, or type a date such as `2028-02-29`. Check the title and date, then choose **Save calendar file**.

**Show in Finder** reveals a private iCalendar file. **Open in Calendar** asks the Mac calendar app to import it. You choose whether to add it and where. If you are practicing, stop after saving the file or cancel the import. The event is all-day and contains the task title, which can include client information. No guests are invited. Later edits in Kitsune stay separate from previously exported events.

For your own company, open **Company → Sales** and choose a covered deal. Only owners can export. If several tasks are linked, use **Next task** to choose the right one.

## Try a project that’s running over budget

Open **Explore a sample company → Try project hours**. Northstar Design agreed to spend 40 hours on a website. The team has logged 36. Choose **Log time**, enter **6** and select **Preview hours**. You’ll see the two-hour overrun before you decide whether to record the work.

Choose **Review time entry → Approve** to see the new total. The practice copy disappears when you exit. It never changes your own projects or bills a client.

For your own work, open **Company → Projects → Track project hours**. An owner can enable tracking on existing open projects. Enter whole hours and review each entry. At the approval step you can optionally save a test receipt on this Mac. This JSON file contains identifiers and versions. It stays in the local **Test receipts** folder. **Verify again** checks the saved file and preserves any conflicting copy.

## Follow a build as it happens

While Kitsune plans a new app, it shows an outline. For familiar requests such as a CRM with invoices and a dashboard, the outline names the areas it recognizes. The plan replaces that sketch with the actual sections. Navigation and the first screen get priority.

A builder points at the section or element it’s working on. Its card shows the section name, the latest activity and what’s coming next. Work on other tabs stays in the progress panel until you open that tab. After 15 seconds without a status change, you’ll see the time since the last update. A quiet builder may still be working. Choose the progress line above the prompt to see which sections are ready, queued or being repaired. A preview can change while it goes through checks.

## Let Kitsune prepare a follow-up

Open **Explore a sample company → Automate follow-ups → Try in a fresh practice copy**. Choose **Review next**. Kitsune has prepared a task for Alex’s Packaging deal. Look at the customer, title and deal before choosing **Approve**. Packaging becomes **Covered**. Morgan’s Website deal still says **Check link** because the discovery call could belong to either of Morgan’s deals.

In your own company, open **Company → Sales → Automate follow-ups**. An owner can enable automatic drafts for existing and new deals. Kitsune checks the evidence when records change. It prepares one task at a time, waits for review and never contacts a client. Rejecting a draft skips the current version of that deal. Pausing withdraws the unapproved automatic draft. Approved tasks stay in your company.

## Understand your company from its files

Open **Files → Try sample insights**. The fictional sales, customer, delivery and invoice records use a fixed review date of December 14, 2026. No account or AI connection is needed. Look for Cedar, then choose **View evidence**. Two records name different owners and a sales note describes a handoff. You can see exactly what to verify before assigning the next follow-up.

Try **Next** to see which won order has no matching invoice ID. A gap in the files is a reason to check billing dates and coverage. It does not establish that a customer owes money. **Sources** shows the files, records inspected and any limitations.

For your own review, drop each source into the same workspace and select **Preview → Keep in Files**. Then choose **Files → Understand my company**. Kitsune reads up to eight recent links locally. It recognizes common English and Portuguese column names and checks a bounded sample. **Save action list** creates a separate CSV in Files. You can preview it and import it as a searchable table.

On a finding from your own files, **Prepare an AI request** opens an editable draft with the relevant files attached. Review the full attachments before pressing Return. Sending gives the configured agent access to attachment content, which can include records beyond the displayed evidence. The local analysis itself sends nothing.

## Follow one deal through to payment

Choose **Explore a sample company → Try deal to payment**. Win the June Studio deal, assign a project, record delivery approval and mark the resulting invoice paid. Go back to Sales. The original deal now shows the payment. This exercise resets when you close it.

Use **Settings → Company records → Live work** for your own data. Import an app table or CSV, check column mappings, and review the proposed changes. Sales and invoice starters also offer **Use with Company**. This creates a separate connected app. [Walk through the whole workflow, import formats and limits](live-work.md).

## Try a problem you recognize

Under **Small tools** on the home screen, choose **Try sample** for a working copy with fictional data or **Start blank** for a clean copy. Both save under **Your apps** on the Mac. These tools use US dollars and keep their own data separate from Company.

| Open | Try this first | Then ask your configured builder |
| --- | --- | --- |
| Unpaid invoices | Click Harbor’s status to mark its $640 invoice paid. Watch the outstanding balance fall. | “Add a due date and show overdue invoices first.” |
| Sales follow-ups | Add a lead and click its stage as the conversation progresses. | “Give each lead an owner and a next contact date.” |
| Payday planner | Change the unexpected expense from $400 to $600 and press Return. A $164 cushion becomes a $36 shortfall. | “Break bills down by due date.” |
| Quote calculator | Increase the extra hours and watch the margin change. | “Show the price I need for a 30% margin.” |

These examples track changes locally. Nothing is sent to a customer. Use fictional information for demos, especially login screens. Generated sign-in screens cannot restrict access to your workspace. Read the [0.6 baseline assessment and safety notes](kitsune-assessment.md).

## Work with your company

- **Explore a sample company** opens Northstar Design on the Mac. Select **Preview follow-up** on Packaging and compare the projected result. **Review exact changes** creates a pending proposal. Approve or reject it. The Website deal needs a separate decision because Morgan has two deals. These changes stay in a separate practice database. The browser retains its simpler checklist example.
- **Understand my company with AI** on the Mac starts with one real piece of work. Try “At Lumen, our Launch project for Alex needs 42 hours.” If Codex or Claude is configured, **Analyze** sends your description to that agent and opens an editable draft. Check the details before saving. To work offline, choose **Add project**, **Add deal** or **Add invoice** and enter the details yourself. The browser still helps you draft a builder prompt.
- **Settings → Company records** reopens saved work. **Guide me** points to a missing owner, a deal without a follow-up or an unpaid invoice without a reminder. Tab counts show how many items need attention. Each new workflow adds its own records and checks to the same company. Enter whole hours or whole US dollars. Assignments and reminders stay local. No one is invited or contacted.
- **Build directly** by describing an app or dropping a CSV or JSON file. Press `/` in an example to request a change.

## Teach Kitsune one of your rules

Open **Understand my company with AI** and type **Every shipment needs a signed receipt**. Choose **Custom workflow**. Kitsune understands the English pattern “Every … needs …” or “Each … needs …” locally. You can also start with a blank form and use your own labels. If you choose **Analyze**, your configured agent can suggest fields from a longer description.

1. Give the first shipment a name such as **SH-104**. Review the rule, then choose **Create workflow**. This saves a permanent rule and the first item together.
2. Choose **Link evidence** and enter a reference such as **Receipt R-97, signed by Alex**. Preview the link, review the exact change and approve it. You are responsible for checking the receipt. Kitsune stores a text reference.
3. Add **SH-105**. The new shipment needs its own receipt. Reopen **Company → Workflows** to find the list again.

Try the same steps with “Each repair needs a signed estimate.” This preview supports one evidence requirement per item. Conditional logic, document verification, rule editing and automatic delivery are outside this workflow.

## Keep an eye on your Mac

Open **Settings → Activity** to see running and queued tasks, CPU use, estimated available memory and free disk space. Kitsune 0.8.1 shares two slots by default across its agent calls, file readers and connector fetches. It starts fewer tasks when resources run low. Waiting tasks resume as capacity returns.

For a quieter session, launch the engine with `KITSUNE_PARALLELISM=1`. The setting controls simultaneous jobs. Each agent can still use multiple threads. Run `./medium scheduler` for a snapshot from the terminal.

## Bring your own data

Drop a file onto Home or an open app. The prompt opens with the file attached. Select **Preview** to read the contents, or **Quick Look** to inspect the original on a Mac. Choose a destination with **To**. Your current app is selected by default when you’re working inside one. In the Company import workflow, CSV drops go directly to column mapping for review.

Try [this fictional sales file](../demo/sales.csv). Select **Import as a new table app** in Preview to explore it locally. Search for `Northstar`, click a column heading to sort, or select an order to see its details. The result card shows what was imported and what to try next.

Open the **Files** tab of the new table. Drop [customers.csv](../demo/customers.csv), then choose **Preview → Keep in Files**. Kitsune notices that both tables have a **Client** column. **Compare files** prepares a request for your review. Try asking which sales have no customer and which customers have conflicting owners. The sample includes a duplicate Cedar account and an order for Oak Works with no matching customer.

## Keep a sales table up to date

In the imported table, choose **Files → Watch**. Once Kitsune confirms the rows match, choose **Keep live across workspaces**. Now go Home, change the Northstar sale from 4200 to 4600 in the original CSV and save it. After about five seconds, return to the table to see the updated sale.

A green dot on **Files** means updates can continue when you leave the table. Open **Files → Stop updates** from any workspace or quit Kitsune to end the session. Without the extra opt-in, leaving the table stops updates.

Up to three linked tables can stay live at once. Kitsune checks the source every five seconds and stops if local edits, changed columns or incompatible types would make an update unsafe. Check the original and import a separate table to review differences. Watching runs locally and never sends the file to an agent or writes changes back to the source.

## See your company across three files

1. Import [sales.csv](../demo/sales.csv) as a new table. Choose **Files → Watch** and, once the file matches, **Keep live across workspaces**.
2. Repeat with [invoices.csv](../demo/invoices.csv) and [projects.csv](../demo/projects.csv), each in its own table.
3. Open **Files → Company overview**. The file buttons select which source the Files controls manage.

The sample shows $23,640 in won sales, $10,050 in unpaid invoices and one open project. Fieldwork has no assigned project owner. All four invoices match a won order by order ID, client and amount. Client names are grouped without regard to letter case. A shared name is a clue, never permission to merge records. Sales and unpaid invoices can refer to the same work. Keep the two totals separate.

To see a mismatch, replace the contents of the original invoice file with [invoices-updated.csv](../demo/invoices-updated.csv). Harbor’s new invoice refers to order 0011, which is absent from the original sales file. The overview flags it for review. This comparison is local and read-only. Separately enabled automation rules still run.

For this overview use one CSV or TSV per category, up to 100 rows each. Include the **Order** column in invoices to check matches. Use the same reference format, including leading zeros. The overview uses the last verified snapshots. A dash indicates an unavailable category or no matching row. If multiple files describe one category, Kitsune hides that category’s total to avoid double counting. Choose a source and select **Stop updates** to remove it from the overview.

## See what needs attention

An orange dot on **Files** means a watched table has something to review. Open **Files → Company overview → Needs attention**. Each item shows the source files, what Kitsune found, why it matters and a suggested next step.

In the example spreadsheets, Cedar’s $6,250 invoice matches order 0007 and is marked unpaid. Once its due date passes, Kitsune suggests checking for a receipt before following up. Fieldwork’s $7,500 order has no invoice reference in the sample. This is a reason to check the billing schedule. The invoice may exist elsewhere.

**Prepare request** puts a checklist request in chat for you to edit. It includes the displayed evidence and source names. No files are attached and nothing is submitted automatically. **Dismiss for now** hides the same finding until its evidence changes, it disappears or you end the session. These checks run locally without AI calls.

## Act on a finding without a prompt

Open **Files → Company overview → Needs attention**. Owners can choose the action shown beside **Prepare request**. Use a test company for the sample data. Confirmation creates real local records.

- **Set reminder** adds a local payment reminder. If the invoice is missing, the preview includes adding it as unpaid. An existing match must agree on client, reference and amount. Nothing goes to the customer.
- **Assign owner** lets you enter a name. When the project is new, enter its estimated hours too. Existing assignments are protected.
- **Create review item** puts uncertain billing, mismatches or a deadline with an existing owner into Company for verification. Check the underlying records before adding a verification note.

Read the company name and proposed changes, then choose **Confirm and save**. Kitsune reads back the new reminder, assignment or review item. **Saved and verified** confirms the local action. A reminder still leaves an invoice unpaid, and a review item leaves the question open. The source files stay unchanged, so the finding may remain visible until you update the evidence or dismiss it.

## Remember a previous decision

When the same client has another overdue invoice, **Needs attention** can show the previous reference and the current status of the local reminder. An exact reference takes priority. Different references with the same client name and action type count as similar cases. Similar names can belong to different companies, so always check the evidence before acting.

Try this in a test company.

1. Watch [invoices.csv](../demo/invoices.csv) and open Cedar’s INV-102 in **Company overview → Needs attention**.
2. Choose **Set reminder**. Check the company and confirm the local change.
3. Replace the contents of the watched file with [invoices-repeat.csv](../demo/invoices-repeat.csv). If you are also watching sales, update that file with [sales-repeat.csv](../demo/sales-repeat.csv).
4. Open the new Cedar invoice, INV-106. Choose **History** to see what happened previously. The status comes from the company record. A spreadsheet marking INV-102 paid still needs payment reconciliation to close its local reminder.

Owners can open **Company overview → Decision history**, or **Files → Decision history** when no watch is running. Kitsune keeps up to 100 guided decisions per company starting with 0.25. Previews, dismissals and chat drafts are excluded. **Clear history** removes the displayed history for the company’s owners. It leaves company records and the audit log intact.

## See what followed a decision

Open **Decision history → Outcomes**. Kitsune counts later local updates linked to guided decisions. The screen shows how many cases have a recorded result and the median time between the two entries. A result can still be pending, missing from the records or recorded outside Kitsune.

Try the Cedar example above in a test company. Save a reminder for the second invoice, INV-106. In the company invoices view, record full payment for the fictional INV-102 only. Return to Outcomes. One of the two invoices now has a payment recorded. Updating a spreadsheet alone leaves the local counts unchanged until reconciliation is confirmed.

- **Payment reminders** count when the linked invoice is marked paid and the same update closes its active reminder. Closing a reminder alone does not qualify.
- **Project assignments** count when the linked project closes with the assignment still active.
- **Review items** count when a verification note is recorded. A note does not prove that the underlying problem was fixed.

When two or more distinct references share a client name and decision type, Kitsune suggests a workflow trial. **Prepare trial in chat** places a draft in the composer. Review it before sending. It includes the client name and a summary, attaches no files and starts no automation.

Counts use the latest decision per client name, action type and reference in the retained history. Client names can be ambiguous. Timing shows the order of recorded events and cannot establish why an outcome occurred. Tracking starts with new updates in 0.26. Older events are not reconstructed.

## Try a workflow change

In **Decision history → Outcomes**, select **Try a checklist** for a repeated case. Check the client name, proposed step and baseline, choose 7, 14 or 30 days and select **Approve and start trial**. Only company owners can do this. One checklist can run at a time.

Kitsune adds a confirmation step before saving that type of guided decision for the matching client name. It does not perform the check for you. For example, a payment reminder can require you to confirm that you checked receipts and the outstanding balance. No message is sent and no scheduled job runs.

To test after the two Cedar reminders above, replace the contents of the watched invoice file with [invoices-trial.csv](../demo/invoices-trial.csv). If you are watching sales too, use [sales-trial.csv](../demo/sales-trial.csv) for that file. Find INV-107 in **Needs attention**, choose **Set reminder**, complete the fictional receipt check and confirm. Return to **Outcomes → Running trial**. You should see one new case. To test a recorded result, mark that fictional invoice paid in Company before ending the trial.

**End and review** stops collection early. Otherwise, the checklist expires at the displayed deadline, including when the app is closed. **Keep checklist** is available after at least one new case. It retains the extra step without collecting more trial results. **Remove trial** or **Remove checklist** deletes the comparison and the extra step, leaving all company records intact. Remove it before clearing decision history.

The baseline is a snapshot of distinct references retained at approval. The trial counts the first guided decision for up to 100 new matching references. Only linked results recorded by the end count. A recent case has less time to show a result. Compare the numbers as observations, not proof of an improvement. Client names are matched without regard to letter case.

## Bring the receipt check into Company invoices

After you keep a payment reminder checklist, open **Decision history → Outcomes → Checklist**. If you haven't built **Company invoices** yet, choose **Create Company invoices**. This creates the standard app connected to your company records.

Choose **Preview invoice change**. For Cedar, the preview shows how “Unpaid” would become “Check receipt” on invoices with no active reminder. An invoice you just reminded will still show “Reminder”. Paid invoices and other clients keep their existing labels.

Choose **Approve app change** and then **Open app**. Everyone using this company app sees the change. The client name becomes part of the app definition and revision history. You still check the receipt yourself. To reverse the edit, return to **Checklist → Preview undo → Undo app change**. You can then remove the checklist. If the app has a custom status formula, Kitsune leaves it alone.

## Try a billing reminder in Company sales

Use a separate test company or finish and remove any existing trial. Watch [sales-billing.csv](../demo/sales-billing.csv) and [invoices.csv](../demo/invoices.csv). Three won Cedar orders have no matching invoice in these files.

1. Open **Needs attention** and save a review item for orders 0021 and 0022 individually.
2. In **Decision history → Outcomes**, start a billing checklist for Cedar. Use order 0023 for the first new case. Confirm the check and save the review.
3. Choose **End and review → Keep checklist**. Create Company sales if needed, then choose **Preview sales change**.
4. Choose **Approve app change → Open app**. The dashboard uses Company records. Watching a file alone does not import the deals. If the app is empty, add a Cedar deal in Live work and mark it won.

| Saved checklist | Matching rows for the same client | New label |
| --- | --- | --- |
| Billing check | All won deals, even if already billed | Won · Check billing |
| Payment reminder | Unpaid invoices without an active reminder | Check receipt |
| Invoice mismatch | Unpaid invoices without an active reminder | Check order ID |

The dashboard counts rows matching the rule, including future records. A match is a prompt to look closer. It does not prove an invoice is missing or incorrect. A custom dashboard tip stays in place. Undo restores only the parts that still match the approved change.

## Turn new orders into a sales review

Start **Watch** on the original [sales.csv](../demo/sales.csv). Wait for “Watching while this table is open.” Then replace the contents of that same file with [sales-updated.csv](../demo/sales-updated.csv). Keep the original path. Within a few seconds, **Files → Review new orders** shows the two additions.

The file’s won total rises from $23,640 to $26,140. Harbor won a $2,500 order. Northstar has a new $1,800 proposal, so Kitsune includes a follow-up task for Northstar. Check the company and preview before saving. If you're experimenting, cancel here. Confirmation writes real local records, even when the data is fictional. No email goes out.

For your own CSV or TSV, use unique **Order** IDs, **Client**, plain positive **Revenue** in USD and **Stage** (New, Proposed, Contacted, Won or Lost). Up to 100 rows are supported for this review. The first read establishes a baseline. Existing orders affect file totals but edits and deletions never change CRM records. Stopping the watch discards unreviewed suggestions. A new session starts from the current file.

## Approve a sales rule for this session

Use a test company for this exercise. An enabled rule saves matching orders to the local CRM without asking again. Turning it off keeps the records it already saved.

1. Import the original [sales.csv](../demo/sales.csv). Open **Files → Watch**, then **Automate sales**. If prompted, set up Company first and return to the table.
2. Choose **Open from $1,000** or type “Save new open orders at least $1000”. Check the file, company and permissions, then choose **Approve and turn on**.
3. Replace the contents of the watched file with [sales-updated.csv](../demo/sales-updated.csv). Keep its original name and location.
4. Northstar’s $1,800 proposal qualifies. Kitsune adds the deal and a follow-up task. Harbor’s $2,500 won order stays in **Review new orders**.
5. Open **Files → Automations → Pause rule** to keep watching without automatic saves.

The local sentence parser supports “Save new orders”, “Save new open orders” and “Save new won orders”. Add “at least $500” to set a whole-dollar minimum. You can also start with “Import” or “Add”. A sentence outside these patterns cannot be approved. No AI service receives the data.

Only orders first seen after approval qualify. A change to an existing order never triggers a new save. The rule runs across workspaces until you turn it off, stop the watch or quit. It can create contacts, deals and follow-up tasks. It cannot edit records or send messages. Conflicts and batches above ten matching orders stop automatic saving.

## Track invoices and project deadlines

Import [invoices.csv](../demo/invoices.csv) as a new table. Open **Files → Watch → Set alerts**. Choose **Today**, **7 days** or **30 days**, then **Turn on alerts**. The list includes overdue items and open items through the last day of the window. Dates follow your Mac’s local calendar.

Replace the contents of the watched file with [invoices-updated.csv](../demo/invoices-updated.csv). Open **Files → View alerts → Review invoice changes**. The file marks Cedar’s $6,250 invoice paid and adds a $1,200 invoice for Harbor. Review both changes before saving. Cancel if you are testing in a real company.

Kitsune matches invoice number, client and full USD amount. An existing match can be marked paid and its open reminders closed. An unmatched entry can become a new invoice with the status shown in the file. No money moves, and no email is sent. A changed amount, conflicting client or reopened invoice requires investigation. The first read sets the baseline and does not import your existing invoices.

For [projects.csv](../demo/projects.csv), use the same controls. Try changing the deadline of the open project to today. The list shows the owner or flags an unassigned project. Completed and cancelled projects stay out of the list.

Use CSV or TSV with up to 100 rows and 24 columns. Invoice headers are **Invoice, Client, Amount, Status, Due date**. Project headers are **Project, Client, Status, Deadline** with optional **Owner**. Use YYYY-MM-DD dates and plain positive USD numbers. Up to three different tables can stay live. Alerts appear inside Kitsune while it is running.

## Find a saved rule

Open **Files → Automations** to see the source, permissions and recent activity for a saved rule. Use **Next** to move between saved rules. Each owner can keep one rule per linked file in each workspace. You can watch up to three files, one per table.

**Pause rule** stops automatic saves and keeps the table live. After quitting, the rule stays saved and starts paused. Choose **Review and resume** to check the file, adjust the sentence and approve again. The file must still match its table when a new watch starts. Orders already present at approval are excluded. **Remove** deletes the saved rule and its history after confirmation. Your files and CRM records stay intact.

**Edit** opens a text copy, including CSV and Markdown, up to 256 KiB. Save with ⌘S to keep a new version alongside the original link. **Export** creates a copy in the local Exports folder and reveals it in Finder. **Unlink** removes the reference from this workspace. The file itself remains on disk. Links are local. Moving or deleting an original can break its link. App exports can still contain imported data.

For a tailored app, type “Show won revenue by region and list proposed orders separately.” **Use idea** fills in a suggested request you can edit. **Ask AI for ideas** sends up to 3,500 characters of extracted text to your configured agent. Sending a request with attachments lets that agent process the files. Check what you’re sharing first.

Kitsune accepts up to eight attachments of 32 MiB each. macOS reads searchable PDFs and Word documents locally. Excel .xlsx files use the first worksheet. Other formats may need [Docling](https://github.com/docling-project/docling.rs). Scans may require OCR. Text previews show the first 16,000 characters and extraction stops at 400,000. CSV and TSV previews can page through the full file. Local table apps and Excel previews use up to 400 rows, 24 columns and 200 characters per text cell. Check the original file before relying on totals for a larger dataset.

From the terminal, `KITSUNE_LOCAL_TABLE=1 ./medium open demo/sales.csv` imports without agent suggestions.

A connector can refresh data from an outside service. Run `./medium connectors` to inspect configured sources. Sharing a space with `./medium share SPACE` creates a snapshot that can contain its data. The recipient gets a copy. Live connectors, secret files and file grants stay on the original machine.

## Invite a teammate

```sh
./medium start "Your name"
```

On a new team workspace this creates the first owner and opens the local browser experience. Under **Company**, add a teammate and create their invitation link. Each person has a seat with their own selection and input fields. Shared lists update for everyone.

The default server listens on this machine. Use `./medium start --lan` only on a trusted local network. Traffic uses plain HTTP and an invitation link grants access as that member. Keep links private.

**Where your data goes.** The default database is `.medium/world.db`. Set `MEDIUM_DB` consistently for every client to use a different world. The local engine stores the workspace on your computer. Agent requests can send relevant content to your configured provider. Connectors can contact external services. Use sample data until you understand those boundaries.

## Try the protocol yourself


This exercise gives Capital, a small forecast that every new world contains (`./medium look plan`), a new ability without calling a model. In a **fresh terminal** at the repository root, point the CLI at a temporary database. Keep using that terminal until the end of the exercise.

```sh
export MEDIUM_DB="$(mktemp -d)/kitsune.db"
./medium discover
```

A new database starts at revision 0. The next batch defines a payroll function, tests it with two examples, and uses it in the subtitle. If a test fails, the whole batch is rejected.

```sh
./medium apply <<'JSON'
{
  "base": 0,
  "author": "reader",
  "note": "Show monthly payroll under the Capital heading",
  "ops": [
    {
      "op": "define",
      "name": "payroll",
      "params": ["people", "rate"],
      "description": "Monthly cost of a team at a uniform rate.",
      "body": ["*", ["var", "people"], ["var", "rate"]],
      "tests": [
        {"args": [2, 6000], "expect": 12000},
        {"args": [0, 6000], "expect": 0}
      ]
    },
    {
      "op": "patch",
      "space": "plan",
      "id": "subtitle",
      "fields": {
        "text": ["cat", "Monthly cost of new hires: ",
          ["money", ["payroll", ["@", "hires.value", "value"], 6000]]]
      }
    }
  ]
}
JSON
./medium look plan subtitle --resolved
```

The resolved subtitle should read **Monthly cost of new hires: $12,000**. Change the input in the same terminal.

```sh
./medium apply <<'JSON'
{"base":1,"author":"reader","ops":[
  {"op":"patch","space":"plan","id":"hires.value","fields":{"value":3}}
]}
JSON
./medium look plan subtitle net --resolved
./medium audit plan
```

The subtitle now shows **$18,000** and the surplus is **$24,000**. Both calculations read the same hiring assumption. The second command shows their definitions alongside their results. The audit checks the layout for problems. Run `./launch` in this terminal to see the modified world, then quit the viewer and run `unset MEDIUM_DB` to return to the normal workspace.

## Records that outlive a screen


A studio can have two deals with the same customer. An open task for one deal tells you very little about the other. Try the example below to see how Kitsune keeps that distinction when an agent asks for the next steps.

In a fresh terminal, run these commands after building the current source. They use fictional data and a separate database.

```sh
export MEDIUM_DB="$(mktemp -d)/studio.db"
./medium write_records < demo/studio-records.json
./medium schema
echo '{"view":"next_steps"}' | ./medium query
```

| Deal | What the saved query returns | How to read it |
| --- | --- | --- |
| Packaging | No open tasks or hints | A follow-up is missing. |
| Website | One contact-only hint | Ask which deal the task belongs to. |
| Hosting | One direct task plus the same hint | The direct task covers this deal. |

The query excludes a fourth deal that has already closed. Ask an agent to inspect the same data via MCP using the tools `schema` and `query`. Neither needs to know the name of a screen.

This example screen was built with the same page, panel and table parts available to an agent. To make your own version, start an agent from the terminal that has the temporary database selected and ask it to do the following.

> Build a Friday review using the saved view next_steps. Bind a state to records.next_steps. Show each deal, its value in dollars, and the evidence. A confirmed task means covered. A contact-only hint means needs review. Otherwise show missing. Leave the underlying records alone.

The saved query stays in the database even if you remove the review screen. For the exact field order, see [organization records](agent-guide.md#organization-records).

Try a proposed change. These commands assume you just loaded the example into an empty database.

```sh
./medium propose_records <<'JSON'
{"request_id":"review.packaging.1","at":1,"ops":[
  {"op":"put","type":"task","id":"T4","version":0,
   "fields":{"title":"Confirm packaging decision","contact":"C1","deal":"D1","done":false}}
]}
JSON
./medium record_reviews
./medium record_decide 1 accept
echo '{"view":"next_steps"}' | ./medium query
./medium changes 1
unset MEDIUM_DB
```

Packaging now has a confirmed task. Repeating the same approval returns its original receipt. If someone adds a linked task between preview and approval, Kitsune stops the stale proposal. This check covers the edited records, their direct references and changes to incoming links on those objects. Broader business conditions still need explicit modeling.

The record store is experimental. A database represents one organization. Members can read its records, builders can propose changes, and owners can approve or write directly. Local shell access is trusted. Record-level permissions, general background jobs and external delivery remain future work. Back up the SQLite database to retain the record tables. A world JSON export alone leaves them out.

[Record commands and import rules](agent-guide.md#organization-records) · [Synthetic studio data](../demo/studio-records.json) · [Regression tests](../crates/store/tests/records.rs)

## Explore the files an agent sees

Open **Files → Agent files → Explore sample**. The sample opens a task called **Book discovery call**. Select **View links**, then open the linked contact. Morgan has two deals. Which one is the call about? Follow Morgan’s links to compare them. The empty deal field is deliberate. An agent needs a person to confirm the match.

Choose **My company** to return to your own workspace. The browser reads a snapshot. **Refresh** loads recent changes. To use an editor or a coding agent, choose **Export private checkout** and confirm. Keep the folder private. It contains business data, a guide for the agent and a review checklist.

An agent can read a task, its relationships and its field definitions in one request.

```sh
./medium workspace_batch records/task/T2.json links/task/T2.json schema/task.json
```

These IDs come from the [studio exercise](agent-guide.md#company-files-evidence-and-decisions). The desktop sample runs separately from your command-line database. Saving an edited record in an exported folder leaves the live company unchanged. Select the files to compare and submit them for review. App inventories and workflow definitions are read-only in this interface.

## What survives a new conversation

A studio owner asks which deals have no next step. In the sample, Morgan has two deals. A discovery call mentions Morgan but does not identify the deal. Kitsune leaves that call unassigned until someone confirms the relationship.

The approved link lives in SQLite. The rule and its explanation live there too. On each relevant record write, Kitsune reevaluates the affected rules inside the same transaction. A new agent can inspect the evidence after a restart, even if the original interface has been replaced.

An agent can read the virtual company tree through the CLI or MCP. A private checkout also works with ordinary file tools. Editing files lets an agent prepare a change. The owner sees the exact fields before anything is committed.

[Try the company workspace and simulation](agent-guide.md#company-files-evidence-and-decisions) · [Read the continuity tests](../crates/store/tests/company.rs)
