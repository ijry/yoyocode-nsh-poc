"""Seed/verify a disposable database initialized by codeg_lib, never a user DB."""
import argparse
import json
import sqlite3
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("database", type=Path)
parser.add_argument("--verify", action="store_true")
parser.add_argument("--expect-renamed", action="store_true")
args = parser.parse_args()

def require(condition, message):
    if not condition:
        raise RuntimeError(message)

# mode=rw refuses to create a database with an accidental/misspelled path.
with sqlite3.connect(args.database.resolve().as_uri() + "?mode=rw", uri=True) as db:
    db.execute("PRAGMA foreign_keys=ON")
    if args.verify:
        require(db.execute("PRAGMA integrity_check").fetchone()[0] == "ok", "SQLite integrity failed")
        require(db.execute("SELECT count(*) FROM folder").fetchone()[0] == 2, "Expected two folders")
        require(db.execute("SELECT count(*) FROM conversation").fetchone()[0] == 6, "Expected six conversations")
        require(db.execute("PRAGMA foreign_key_check").fetchall() == [], "Foreign key integrity failed")
        rows = db.execute("SELECT id, title, message_count FROM conversation WHERE id IN (4101, 4102) ORDER BY id").fetchall()
        require(rows == [(4101, "NSH fixture newest", 7), (4102, "NSH fixture older", 3)], "Fixture contents changed")
        if args.expect_renamed:
            require(db.execute("SELECT title_locked FROM conversation WHERE id=4101").fetchone()[0] == 1, "Rename did not persist its title lock")
            require(db.execute("SELECT title_locked FROM conversation WHERE id=4102").fetchone()[0] == 0, "Rename modified another conversation")
        print(json.dumps({"integrity": "ok", "folders": 2, "conversations": 6, "visible": rows}))
    else:
        require(db.execute("SELECT count(*) FROM folder").fetchone()[0] == 0, "Refusing a nonempty database")
        require(db.execute("SELECT count(*) FROM conversation").fetchone()[0] == 0, "Refusing a nonempty database")
        timestamp = "2026-11-26T00:00:00+00:00"
        for folder_id, deleted in [(4001, None), (4002, timestamp)]:
            db.execute(
                "INSERT INTO folder (id, name, path, last_opened_at, created_at, updated_at, deleted_at, is_open, sort_order, color, kind) VALUES (?, ?, ?, ?, ?, ?, ?, 1, 0, '', 'regular')",
                (folder_id, f"NSH fixture {folder_id}", str(args.database.parent / f"workspace-{folder_id}"), timestamp, timestamp, timestamp, deleted),
            )
        rows = [
            (4101, 4001, "newest", "completed", "regular", None, 7, "2026-11-26T02:00:00+00:00", None),
            (4102, 4001, "older", "in_progress", "regular", None, 3, timestamp, None),
            (4103, 4001, "deleted", "completed", "regular", None, 0, timestamp, timestamp),
            (4104, 4002, "deleted folder", "completed", "regular", None, 0, timestamp, None),
            (4105, 4001, "delegate", "completed", "delegate", 4101, 0, timestamp, None),
            (4106, 4001, "loop", "completed", "loop", None, 0, timestamp, None),
        ]
        for row_id, folder_id, title, status, kind, parent_id, count, updated, deleted in rows:
            db.execute(
                "INSERT INTO conversation (id, folder_id, title, title_locked, agent_type, status, kind, parent_id, message_count, created_at, updated_at, deleted_at) VALUES (?, ?, ?, 0, 'codex', ?, ?, ?, ?, ?, ?, ?)",
                (row_id, folder_id, f"NSH fixture {title}", status, kind, parent_id, count, timestamp, updated, deleted),
            )
        print("Seeded 6 conversations; list_all must return only 4101, 4102, newest first.")
