"""Standard-library integration tests; never write to the user's workspace DB."""

import http.client
import json
import tempfile
import threading
import unittest
from contextlib import closing
from datetime import date, timedelta
from pathlib import Path

import app


class QuietHandler(app.Handler):
    def log_message(self, *_):
        pass


class CRMIntegrationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.original_db = app.DATABASE
        cls.server = app.ThreadingHTTPServer(("127.0.0.1", 0), QuietHandler)
        cls.port = cls.server.server_address[1]
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()
        cls.thread.join(timeout=3)
        app.DATABASE = cls.original_db

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        app.DATABASE = Path(self.temp.name) / "test.sqlite3"
        app.initialize()

    def request(self, method, path, data=None, headers=None):
        with closing(http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)) as connection:
            body = json.dumps(data) if data is not None else None
            request_headers = {"Content-Type": "application/json"}
            request_headers.update(headers or {})
            connection.request(method, path, body=body, headers=request_headers)
            response = connection.getresponse()
            payload = response.read()
            return response.status, json.loads(payload)

    def state(self):
        status, data = self.request("GET", "/api/state")
        self.assertEqual(status, 200)
        return data

    def new_contact(self, **overrides):
        values = {
            "name": "Alex Morgan", "company": "Cedar & Pine",
            "email": "alex@cedarandpine.co", "stage": "Lead",
            "deal_value": "12345.67", "last_contact": date.today().isoformat(),
            "note": "Discussed a brand and website project.",
        }
        values.update(overrides)
        status, data = self.request("POST", "/api/contacts", values)
        self.assertEqual(status, 201, data)
        return data["id"], values

    def test_seed_and_aggregate_values(self):
        state = self.state()
        self.assertEqual(len(state["contacts"]), 10)
        self.assertEqual(state["stats"], {
            "open_value_cents": 8900000, "open_count": 8,
            "won_this_month": 2, "won_value_cents": 3280000,
            "overdue_count": 3, "total_contacts": 10,
        })
        self.assertEqual([s["count"] for s in state["stages"]], [3, 3, 2, 2])
        self.assertEqual(sum(s["value_cents"] for s in state["stages"]), 12180000)

    def test_add_contact_and_initial_note(self):
        contact_id, _ = self.new_contact(name="Zoë O'Connor", company="Cedar & Pine")
        status, detail = self.request("GET", f"/api/contacts/{contact_id}")
        self.assertEqual(status, 200)
        self.assertEqual(detail["contact"]["name"], "Zoë O'Connor")
        self.assertEqual(detail["contact"]["value_cents"], 1234567)
        self.assertEqual(len(detail["notes"]), 1)
        state = self.state()
        self.assertEqual(state["stats"]["total_contacts"], 11)
        self.assertEqual(state["stats"]["open_value_cents"], 10134567)
        self.assertEqual(state["stages"][0]["count"], 4)

    def test_advance_stages_updates_counts_and_prevents_double_advance(self):
        contact_id, _ = self.new_contact()
        for current, following in zip(app.STAGES, app.STAGES[1:]):
            status, _ = self.request("POST", f"/api/contacts/{contact_id}/advance", {"expected_stage": current})
            self.assertEqual(status, 200)
            self.assertEqual(self.request("GET", f"/api/contacts/{contact_id}")[1]["contact"]["stage"], following)
            status, _ = self.request("POST", f"/api/contacts/{contact_id}/advance", {"expected_stage": current})
            self.assertEqual(status, 409)
        state = self.state()
        self.assertEqual(state["stats"]["open_value_cents"], 8900000)
        self.assertEqual(state["stats"]["won_this_month"], 3)
        self.assertEqual(state["stats"]["won_value_cents"], 4514567)
        self.assertEqual(state["stages"][3]["count"], 3)
        self.assertEqual(self.request("POST", f"/api/contacts/{contact_id}/advance", {"expected_stage": "Won"})[0], 400)

    def test_notes_preserve_literal_text_and_last_contact(self):
        old_date = (date.today() - timedelta(days=45)).isoformat()
        contact_id, _ = self.new_contact(note="", last_contact=old_date)
        body = "Meeting notes\n<script>alert('test')</script> & a follow-up"
        self.assertEqual(self.request("POST", f"/api/contacts/{contact_id}/notes", {"body": body})[0], 200)
        detail = self.request("GET", f"/api/contacts/{contact_id}")[1]
        self.assertEqual(detail["notes"][0]["body"], body)
        self.assertEqual(detail["contact"]["last_contact"], old_date)
        self.assertTrue(detail["contact"]["overdue"])
        self.assertEqual(self.request("POST", f"/api/contacts/{contact_id}/notes", {"body": "   "})[0], 400)
        self.assertEqual(self.request("POST", f"/api/contacts/{contact_id}/notes", {"body": "x" * 5001})[0], 400)

    def test_followup_date_boundary_and_mark_contacted(self):
        recent, _ = self.new_contact(last_contact=(date.today() - timedelta(days=30)).isoformat())
        old, _ = self.new_contact(last_contact=(date.today() - timedelta(days=31)).isoformat())
        never, _ = self.new_contact(last_contact="")
        data = {c["id"]: c for c in self.state()["contacts"]}
        self.assertFalse(data[recent]["overdue"])
        self.assertTrue(data[old]["overdue"])
        self.assertTrue(data[never]["overdue"])
        self.assertEqual(self.state()["stats"]["overdue_count"], 5)
        self.assertEqual(self.request("POST", f"/api/contacts/{old}/contacted", {})[0], 200)
        self.assertEqual(self.state()["stats"]["overdue_count"], 4)
        self.assertEqual(self.request("GET", f"/api/contacts/{old}")[1]["contact"]["last_contact"], date.today().isoformat())

    def test_monthly_wins_and_editing_won_contact(self):
        contact_id, values = self.new_contact(stage="Won")
        previous_month = (date.today().replace(day=1) - timedelta(days=1)).isoformat()
        with closing(app.connect()) as db, db:
            db.execute("UPDATE contacts SET won_at = ? WHERE id = ?", (previous_month, contact_id))
        self.assertEqual(self.state()["stats"]["won_this_month"], 2)
        values["deal_value"] = "15000"
        self.assertEqual(self.request("PATCH", f"/api/contacts/{contact_id}", values)[0], 200)
        self.assertEqual(self.request("GET", f"/api/contacts/{contact_id}")[1]["contact"]["won_at"], previous_month)
        values["stage"] = "Proposal"
        self.assertEqual(self.request("PATCH", f"/api/contacts/{contact_id}", values)[0], 200)
        self.assertIsNone(self.request("GET", f"/api/contacts/{contact_id}")[1]["contact"]["won_at"])
        self.assertEqual(self.request("POST", f"/api/contacts/{contact_id}/advance", {"expected_stage": "Proposal"})[0], 200)
        self.assertEqual(self.state()["stats"]["won_this_month"], 3)

    def test_validation_is_atomic(self):
        _, values = self.new_contact()
        for invalid in [
            {"name": " "}, {"company": ""}, {"email": "invalid"}, {"stage": "Lost"},
            {"deal_value": "-1"}, {"deal_value": "NaN"}, {"deal_value": "Infinity"},
            {"deal_value": "12.345"}, {"deal_value": "1000000000"},
            {"last_contact": "2026-02-30"}, {"last_contact": {"bad": 1}},
            {"last_contact": (date.today() + timedelta(days=1)).isoformat()},
            {"name": "x" * 121}, {"note": "x" * 5001},
        ]:
            with self.subTest(invalid=invalid):
                self.assertEqual(self.request("POST", "/api/contacts", {**values, **invalid})[0], 400)
        self.assertEqual(self.state()["stats"]["total_contacts"], 11)

    def test_money_keeps_exact_cents_at_boundaries(self):
        for amount, expected in [("0", 0), ("0.01", 1), ("999999999.99", 99999999999)]:
            with self.subTest(amount=amount):
                contact_id, _ = self.new_contact(deal_value=amount)
                detail = self.request("GET", f"/api/contacts/{contact_id}")[1]
                self.assertEqual(detail["contact"]["value_cents"], expected)

    def test_restart_keeps_contacts_notes_and_stage(self):
        contact_id, _ = self.new_contact()
        self.request("POST", f"/api/contacts/{contact_id}/advance", {"expected_stage": "Lead"})
        self.request("POST", f"/api/contacts/{contact_id}/notes", {"body": "The second conversation."})
        before = self.state()
        app.initialize()
        self.assertEqual(self.state(), before)
        detail = self.request("GET", f"/api/contacts/{contact_id}")[1]
        self.assertEqual(len(detail["notes"]), 2)
        self.assertEqual(detail["contact"]["stage"], "Qualified")

    def test_static_assets_and_offline_content(self):
        for path, content_type in [("/", "text/html"), ("/app.js", "javascript"), ("/styles.css", "text/css"), ("/favicon.svg", "image/svg+xml")]:
            with self.subTest(path=path), closing(http.client.HTTPConnection("127.0.0.1", self.port, timeout=3)) as connection:
                connection.request("GET", path)
                response = connection.getresponse()
                body = response.read().decode()
                self.assertEqual(response.status, 200)
                self.assertIn(content_type, response.getheader("Content-Type"))
                self.assertIn("default-src 'self'", response.getheader("Content-Security-Policy"))
                self.assertNotIn("https://", body)
        self.assertEqual(self.request("GET", "/../app.py")[0], 404)
        self.assertEqual(self.request("GET", "/gather.sqlite3")[0], 404)

    def test_bad_requests_and_missing_contacts(self):
        self.assertEqual(self.request("GET", "/api/contacts/9999")[0], 404)
        self.assertEqual(self.request("POST", "/api/contacts/9999/notes", {"body": "Hello"})[0], 404)
        self.assertEqual(self.request("POST", "/api/contacts", {}, {"Origin": "http://unrelated.example"})[0], 403)
        self.assertEqual(self.request("POST", "/api/contacts", {}, {"Content-Type": "text/plain"})[0], 415)
        self.assertEqual(self.request("POST", "/api/contacts", [1, 2])[0], 400)


if __name__ == "__main__":
    unittest.main()
