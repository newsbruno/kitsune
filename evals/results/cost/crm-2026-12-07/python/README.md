# Gather — a local agency CRM

Start the application from this folder:

```sh
python3 app.py
```

Open **http://127.0.0.1:8765**. Requires Python 3.9 or newer and a modern browser. No packages, installation, account, internet connection, or build step are needed. The server listens only on your computer.

Ten example contacts and their notes are created on the first launch. All changes are saved immediately to `gather.sqlite3` next to `app.py`. Closing the browser or stopping and restarting the server preserves them. Press Ctrl+C in the terminal to stop the server. To back up your workspace, stop the server and copy `gather.sqlite3`.

- **Contacts:** search names, companies, and email addresses as you type; filter by stage and sort by name, value, last contact, or newest first. Click a row to open the contact.
- **Pipeline:** four stages with counts and total values. Each deal has a button to move it to the next stage. Search and stage filters also work here; column totals reflect the visible deals.
- **Contact details:** add notes, edit contact information, or record a check-in with “Mark contacted today.” Adding a note does not change the last contact date.
- **Add contact:** create a contact with their company, email, stage, deal value, optional last contact date, and optional initial note.
- **Follow-ups:** see all contacts last contacted more than 30 days ago, plus contacts with no recorded contact date.

The three headline numbers always describe the entire workspace, regardless of filtering:

- **Open pipeline:** sum of deal values in Lead, Qualified, and Proposal.
- **Deals won this month:** number of contacts currently in Won whose win date is in the current local calendar month. The caption shows their total value. Moving into Won records today's date. Editing an already won contact preserves its win date; reopening and winning it again records a new date.
- **Time to reconnect:** all contacts (including Won) with no contact date or a last contact date more than 30 days before today.

All amounts use USD. Dates follow the computer's local calendar. Each contact represents one deal. Notes are plain text. The app is intended for one agency workspace on one computer, with no authentication or external services.

Run the integration checks with:

```sh
python3 -m unittest discover -s tests -v
```

Tests use a temporary database and do not change your workspace.

If Node.js is already available, optional frontend logic checks also run without packages:

```sh
node tests/test_frontend.cjs
```

Node.js is not needed to run the application.
