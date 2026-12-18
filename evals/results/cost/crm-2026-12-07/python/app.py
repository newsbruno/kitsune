#!/usr/bin/env python3
"""Gather: an offline agency CRM. Run with python3 app.py."""

import json
import mimetypes
import os
import re
import sqlite3
from contextlib import closing
from datetime import date, datetime, timedelta, timezone
from decimal import Decimal, InvalidOperation
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent
DATABASE = Path(os.environ.get("GATHER_DB", str(ROOT / "gather.sqlite3")))
STAGES = ("Lead", "Qualified", "Proposal", "Won")
HOST, PORT = "127.0.0.1", 8765


def connect():
    db = sqlite3.connect(DATABASE, timeout=10)
    db.row_factory = sqlite3.Row
    db.execute("PRAGMA foreign_keys = ON")
    return db


def now():
    return datetime.now(timezone.utc).isoformat()


def initialize():
    with closing(connect()) as db, db:
        db.execute("PRAGMA journal_mode = WAL")
        db.executescript("""
            CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS contacts (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                company TEXT NOT NULL,
                email TEXT NOT NULL,
                stage TEXT NOT NULL CHECK(stage IN ('Lead','Qualified','Proposal','Won')),
                value_cents INTEGER NOT NULL CHECK(value_cents >= 0),
                last_contact TEXT,
                won_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS notes (
                id INTEGER PRIMARY KEY,
                contact_id INTEGER NOT NULL REFERENCES contacts(id) ON DELETE CASCADE,
                body TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS notes_contact ON notes(contact_id, id DESC);
        """)
        if db.execute("SELECT 1 FROM metadata WHERE key = 'seeded'").fetchone():
            return
        today = date.today()
        examples = [
            ("Olivia Bennett", "Forma Studio", "olivia@formastudio.co", "Lead", 480000, 2,
             "Introduced by Sophie at the design meetup. Looking for a refreshed portfolio and a clearer brand story. Follow up with a few relevant projects."),
            ("Marcus Chen", "Layer Labs", "marcus@layerlabs.io", "Proposal", 1850000, 8,
             "Sent the proposal for their product launch: brand strategy, landing page, and campaign assets. Marcus is reviewing with his co-founder this week."),
            ("Sofia Martinez", "Bloom & Wild", "sofia@bloomandwild.co", "Qualified", 920000, 4,
             "Great discovery call. They need a new e-commerce experience ahead of the spring collection. Budget confirmed; send a proposed timeline."),
            ("James Wilson", "Northstar Coffee", "james@northstarcoffee.co", "Lead", 650000, 37,
             "Opening a second location and exploring a brand refresh. Interested in packaging and a simple website. Reconnect to check on their opening date."),
            ("Emma Thompson", "Maison Home", "emma@maisonhome.co", "Won", 2400000, 2,
             "Contract signed! Full brand identity and online store. Kickoff is being scheduled; Emma will share the moodboard and product photography."),
            ("Noah Patel", "Arc Ventures", "noah@arcventures.io", "Qualified", 1200000, 12,
             "Discussed a new website for their portfolio companies. Decision maker and budget are confirmed. Preparing two scope options."),
            ("Amelia Brooks", "Goodkind Co.", "amelia@goodkind.co", "Proposal", 1600000, 33,
             "Proposal shared for the sustainability report and brand campaign. Waiting on the leadership team's feedback. A friendly check-in is due."),
            ("Ethan Clarke", "Fieldwork", "ethan@fieldwork.design", "Lead", 750000, 6,
             "Inbound inquiry about a studio website. Loves our editorial work. Send discovery questions and arrange an introductory call."),
            ("Isla Robinson", "Coast & Co.", "isla@coastandco.co", "Won", 880000, 4,
             "Approved the seasonal campaign package. Deposit received and creative brief agreed. Ready to introduce the project team."),
            ("Lucas Hayes", "Kinetic Fitness", "lucas@kineticfit.co", "Qualified", 1450000, 46,
             "Interested in a membership website and launch campaign. Budget aligns with the proposed scope. Check whether the launch timeline has changed."),
        ]
        for name, company, email, stage, value, days, note in examples:
            last = (today - timedelta(days=days)).isoformat()
            won = today.replace(day=max(1, today.day - days)).isoformat() if stage == "Won" else None
            cursor = db.execute("""INSERT INTO contacts
                (name, company, email, stage, value_cents, last_contact, won_at, created_at, updated_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                (name, company, email, stage, value, last, won, now(), now()))
            db.execute("INSERT INTO notes(contact_id, body, created_at) VALUES (?, ?, ?)",
                       (cursor.lastrowid, note, last + "T14:30:00+00:00"))
        db.execute("INSERT INTO metadata(key, value) VALUES ('seeded', '1')")


def contact_dict(row):
    result = dict(row)
    last = result["last_contact"]
    days = (date.today() - date.fromisoformat(last)).days if last else None
    result["days_since_contact"] = days
    result["overdue"] = days is None or days > 30
    return result


def read_state(db):
    contacts = [contact_dict(row) for row in db.execute("""
        SELECT c.*, (SELECT COUNT(*) FROM notes n WHERE n.contact_id = c.id) AS note_count
        FROM contacts c ORDER BY c.id DESC
    """)]
    # Keep the sample workspace alphabetical; new contacts remain easy to find via search.
    contacts.sort(key=lambda item: item["name"].casefold())
    month = date.today().strftime("%Y-%m")
    opened = [c for c in contacts if c["stage"] != "Won"]
    won = [c for c in contacts if c["stage"] == "Won" and (c["won_at"] or "").startswith(month)]
    return {
        "contacts": contacts,
        "today": date.today().isoformat(),
        "stats": {
            "open_value_cents": sum(c["value_cents"] for c in opened),
            "open_count": len(opened),
            "won_this_month": len(won),
            "won_value_cents": sum(c["value_cents"] for c in won),
            "overdue_count": sum(c["overdue"] for c in contacts),
            "total_contacts": len(contacts),
        },
        "stages": [{"name": stage, "count": sum(c["stage"] == stage for c in contacts),
                    "value_cents": sum(c["value_cents"] for c in contacts if c["stage"] == stage)}
                   for stage in STAGES],
    }


class ValidationError(Exception):
    pass


def clean_text(data, key, limit, required=True):
    value = data.get(key, "")
    if not isinstance(value, str):
        raise ValidationError(f"Please enter a valid {key.replace('_', ' ')}.")
    value = value.strip()
    if required and not value:
        raise ValidationError(f"{key.replace('_', ' ').capitalize()} is required.")
    if len(value) > limit:
        raise ValidationError(f"{key.replace('_', ' ').capitalize()} must be {limit} characters or fewer.")
    return value


def validate_contact(data):
    name = clean_text(data, "name", 120)
    company = clean_text(data, "company", 120)
    email = clean_text(data, "email", 254)
    if not re.fullmatch(r"[^\s@]+@[^\s@]+\.[^\s@]+", email):
        raise ValidationError("Please enter a valid email address.")
    stage = data.get("stage", "Lead")
    if stage not in STAGES:
        raise ValidationError("Please choose a valid stage.")
    try:
        value = Decimal(str(data.get("deal_value", "0")))
        if not value.is_finite() or value < 0 or value > Decimal("999999999.99") or value != value.quantize(Decimal("0.01")):
            raise ValueError
        cents = int(value * 100)
    except (InvalidOperation, ValueError, TypeError, OverflowError):
        raise ValidationError("Deal value must be between $0 and $999,999,999.99, with up to two decimal places.")
    last = data.get("last_contact") or None
    if last:
        try:
            parsed = date.fromisoformat(last)
            if parsed.isoformat() != last or parsed > date.today():
                raise ValueError
        except (ValueError, TypeError):
            raise ValidationError("Last contact must be a valid date, today or earlier.")
    return name, company, email, stage, cents, last


class Handler(BaseHTTPRequestHandler):
    server_version = "Gather/1.0"

    def respond(self, status, payload):
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def end_headers(self):
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Security-Policy", "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'")
        super().end_headers()

    def do_GET(self):
        path = urlsplit(self.path).path
        if path.startswith("/api/"):
            with closing(connect()) as db:
                if path == "/api/state":
                    return self.respond(200, read_state(db))
                match = re.fullmatch(r"/api/contacts/(\d+)", path)
                if match:
                    row = db.execute("SELECT * FROM contacts WHERE id = ?", (int(match[1]),)).fetchone()
                    if not row:
                        return self.respond(404, {"error": "Contact not found."})
                    notes = [dict(n) for n in db.execute("SELECT * FROM notes WHERE contact_id = ? ORDER BY id DESC", (row["id"],))]
                    return self.respond(200, {"contact": contact_dict(row), "notes": notes})
            return self.respond(404, {"error": "This endpoint does not exist."})
        files = {"/": "index.html", "/index.html": "index.html", "/app.js": "app.js", "/styles.css": "styles.css", "/favicon.svg": "favicon.svg"}
        if path not in files:
            return self.respond(404, {"error": "Page not found."})
        file = ROOT / "static" / files[path]
        body = file.read_bytes()
        self.send_response(200)
        mime = mimetypes.guess_type(file)[0] or "application/octet-stream"
        self.send_header("Content-Type", mime + ("; charset=utf-8" if mime.startswith("text/") or mime == "application/javascript" else ""))
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        self.mutate()

    def do_PATCH(self):
        self.mutate()

    def mutate(self):
        origin = self.headers.get("Origin")
        if origin and origin not in (f"http://127.0.0.1:{PORT}", f"http://localhost:{PORT}"):
            return self.respond(403, {"error": "Requests must come from this workspace."})
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if length <= 0 or length > 65536:
                return self.respond(413, {"error": "The request is empty or too large."})
            if self.headers.get("Content-Type", "").split(";")[0] != "application/json":
                return self.respond(415, {"error": "Please send JSON data."})
            data = json.loads(self.rfile.read(length))
            if not isinstance(data, dict):
                raise ValidationError("Please send a valid form.")
            path = urlsplit(self.path).path
            with closing(connect()) as db, db:
                if path == "/api/contacts" and self.command == "POST":
                    values = validate_contact(data)
                    note = clean_text(data, "note", 5000, required=False)
                    won_at = date.today().isoformat() if values[3] == "Won" else None
                    cursor = db.execute("""INSERT INTO contacts
                        (name, company, email, stage, value_cents, last_contact, won_at, created_at, updated_at)
                        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""", (*values, won_at, now(), now()))
                    contact_id = cursor.lastrowid
                    if note:
                        db.execute("INSERT INTO notes(contact_id, body, created_at) VALUES (?, ?, ?)", (contact_id, note, now()))
                    db.commit()
                    return self.respond(201, {"id": contact_id})
                match = re.fullmatch(r"/api/contacts/(\d+)(?:/(notes|advance|contacted))?", path)
                if not match:
                    return self.respond(404, {"error": "This endpoint does not exist."})
                contact_id, action = int(match[1]), match[2]
                db.execute("BEGIN IMMEDIATE")
                contact = db.execute("SELECT * FROM contacts WHERE id = ?", (contact_id,)).fetchone()
                if not contact:
                    return self.respond(404, {"error": "Contact not found."})
                if action == "notes" and self.command == "POST":
                    note = clean_text(data, "body", 5000)
                    db.execute("INSERT INTO notes(contact_id, body, created_at) VALUES (?, ?, ?)", (contact_id, note, now()))
                    db.execute("UPDATE contacts SET updated_at = ? WHERE id = ?", (now(), contact_id))
                elif action == "advance" and self.command == "POST":
                    if data.get("expected_stage") != contact["stage"]:
                        return self.respond(409, {"error": "This deal has changed. The workspace has been refreshed; please try again."})
                    index = STAGES.index(contact["stage"])
                    if index == len(STAGES) - 1:
                        raise ValidationError("This deal has already been won.")
                    stage = STAGES[index + 1]
                    won_at = date.today().isoformat() if stage == "Won" else None
                    db.execute("UPDATE contacts SET stage = ?, won_at = ?, updated_at = ? WHERE id = ?", (stage, won_at, now(), contact_id))
                elif action == "contacted" and self.command == "POST":
                    db.execute("UPDATE contacts SET last_contact = ?, updated_at = ? WHERE id = ?", (date.today().isoformat(), now(), contact_id))
                elif action is None and self.command == "PATCH":
                    values = validate_contact(data)
                    won_at = (contact["won_at"] or date.today().isoformat()) if values[3] == "Won" else None
                    db.execute("""UPDATE contacts SET name=?, company=?, email=?, stage=?, value_cents=?,
                        last_contact=?, won_at=?, updated_at=? WHERE id=?""", (*values, won_at, now(), contact_id))
                else:
                    return self.respond(405, {"error": "This action is not supported."})
                db.commit()
                return self.respond(200, {"id": contact_id, "saved": True})
        except (ValidationError, json.JSONDecodeError, UnicodeDecodeError, ValueError) as exc:
            message = str(exc) if isinstance(exc, ValidationError) else "Please send a valid request."
            self.respond(400, {"error": message})
        except sqlite3.Error:
            self.log_error("Database operation failed")
            self.respond(500, {"error": "We couldn't save that change. Please try again."})


if __name__ == "__main__":
    initialize()
    server = ThreadingHTTPServer((HOST, PORT), Handler)
    print(f"Gather is ready at http://{HOST}:{PORT}", flush=True)
    print(f"Your data stays in {DATABASE}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nWorkspace closed. All saved changes are safe.")
    finally:
        server.server_close()
