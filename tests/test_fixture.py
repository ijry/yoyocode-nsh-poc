"""Regression checks for fixture validation under python -O."""
from contextlib import closing
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "fixture.py"

class FixtureValidationTests(unittest.TestCase):
    def test_optimized_verifier_rejects_changed_contents(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "fixture.db"
            with closing(sqlite3.connect(database)) as db, db:
                db.execute("CREATE TABLE folder (id INTEGER)")
                db.executemany("INSERT INTO folder VALUES (?)", [(1,), (2,)])
                db.execute("CREATE TABLE conversation (id INTEGER, title TEXT, message_count INTEGER)")
                db.executemany("INSERT INTO conversation VALUES (?, ?, ?)", [
                    (4101, "NSH fixture newest", 99),
                    (4102, "NSH fixture older", 3),
                    (4103, "deleted", 0), (4104, "deleted folder", 0),
                    (4105, "delegate", 0), (4106, "loop", 0),
                ])
            result = subprocess.run([sys.executable, "-O", str(SCRIPT), str(database), "--verify"], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("Fixture contents changed", result.stderr)

    def test_optimized_seeder_refuses_nonempty_database(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "fixture.db"
            with closing(sqlite3.connect(database)) as db, db:
                db.execute("CREATE TABLE folder (id INTEGER)")
                db.execute("INSERT INTO folder VALUES (123)")
                db.execute("CREATE TABLE conversation (id INTEGER)")
            result = subprocess.run([sys.executable, "-O", str(SCRIPT), str(database)], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("Refusing a nonempty database", result.stderr)
            with closing(sqlite3.connect(database)) as db, db:
                self.assertEqual(db.execute("SELECT id FROM folder").fetchall(), [(123,)])

if __name__ == "__main__":
    unittest.main()

