# Kitsune 0.7.0 | Live work

The easiest way to see the difference is to follow a single $2,800 job. At the end, reopen the original deal and see that its invoice was paid.

## Try it in a minute

1. Open **Explore a sample company** and choose **Try deal to payment**. This exercise starts fresh in memory. Closing the panel discards the exercise.
2. Choose **Win & assign** on the June Studio deal. The example supplies Jordan and 24 hours. Preview and confirm. Kitsune creates a project and an assignment linked to the deal.
3. Choose **Confirm delivery**. Review the approval reference and invoice number, then preview and confirm. This completes the project and creates an unpaid invoice for the deal amount.
4. Choose **Record payment**, confirm, then return to **Sales**. The original row now shows **INV-108 · Paid**.

No account, paid AI call or customer contact is needed for this exercise. The approval reference in practice is fictional. In your own company you supply the actual evidence. Kitsune checks that a reference exists and does not verify the underlying document.

## Use your own records

Open **Company → Live work**. Select Sales or Invoices and choose **Connect company app**. Review setup, including the company name if the database is new. **Open sales app** and **Open invoice app** give you persistent, customizable views of the same records. Use the toolbar to open Company from any app. Use **Open Live work** inside a connected app for the native controls.

Alternatively, choose **Start blank** under Sales follow-ups or Unpaid invoices, add rows and choose **Use with Company**. Review each row before confirming. The original starter stays separate. A connected app appears under Your apps. If you choose a sample instead, confirming also imports its fictional rows. Use the practice path above to avoid that.

### Bring an existing table or CSV

Open the app that contains your table, then go to **Company → Live work**. Choose the destination tab and **Import table or CSV**. Click the source to cycle through eligible tables. Alternatively, drop a UTF-8 CSV with headers directly onto the Live work panel. Click each field to change its column and check the example values. Review the resulting rows before saving.

| Destination | Example headers | Status options |
| --- | --- | --- |
| Sales | client, deal, usd, status | New, Contacted, Won, Lost |
| Invoices | client, invoice, usd, status | Unpaid, Reminded, Paid |

Use plain USD amounts with a decimal point, up to two decimal places. CSV invoice numbers retain leading zeroes. Leave status unmapped to start open. A sales starter's next step becomes the initial title and an open task for an active lead. Give distinct deals for the same customer distinct titles.

This is a reviewed, one-time import. The source file or generated table is unchanged. To update paid invoices from a later CSV, enable **Mark matching invoices paid** at mapping time. The preview lists the payments and reminders that will close. Existing statuses otherwise stay unchanged. A client and reference are matched after trimming and lowercasing. A different amount for an existing match or an ambiguous match blocks the batch. This matching rule assumes your reference is unique per client. It cannot distinguish unrelated customers with identical names and references. Review the preview carefully.

## What is shared

The sales app, invoice app, Company panel and agent queries read the same underlying company records. Saved views update when the records change. A generated app can bind to these views or supply rows for an import. Importing a table leaves its original layout and data alone. There is no automatic conversion of arbitrary apps, formulas or existing business rules. Payday and quote calculations stay independent.

Owners can confirm changes. Builders can submit proposed record changes after setup for an owner to review. Viewers can inspect the board. These roles operate inside the local workspace. They do not protect a database against somebody with file access. Keep real credentials and confidential records out of this preview.

## Limits and recovery

- Use at most 100 rows in a connected view. Imports accept 3–24 columns, up to 100 rows and up to 1 MiB per CSV. Use paginated CLI queries for larger datasets.
- New data comes from explicit imports and manual entries. No payment processor, email delivery, accounting sync, automatic bank verification or production identity provider is configured.
- A review reflects a point in time. If records change before confirmation, refresh the board and preview again. Never resolve conflicts by blindly retrying.
- A confirmed record batch is one SQLite transaction. Generating a home card is a separate UI operation. If the card fails to appear, reopen the connected app through Live work. Undoing a layout edit does not undo a payment.
- The Mac preview uses the existing local Kitsune workspace. Quit the previous build before opening this one. This is an ad hoc signed Apple silicon build without Apple notarization.

## How this preview was checked

The serial workspace release run passed 103 tests. One recorded-answer diagnostic was ignored. A scripted desktop walkthrough used temporary databases and rendered frames. It tested the practice flow, importing and matching a CSV invoice with a zero-prefixed number, creating linked company apps, recording payment and reopening the sales view. The packaged CLI and MCP tools also completed a separate simulated sale, delivery and payment with owner approval at each transition. The test used fictional data and no external account. A live AI session, an in-place GUI upgrade and an external accounting integration were outside this verification.
