# SPDX-License-Identifier: MPL-2.0
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from places import HOME, WELCOME, Places, database


class LibraryTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.path = Path(temp.name) / "test.sqlite"

    def test_migration_and_lock(self):
        old = sqlite3.connect(self.path)
        old.execute("CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, title TEXT, url TEXT)")
        old.execute("INSERT INTO bookmarks VALUES(1, 'Café', ?)", (WELCOME,))
        old.execute("PRAGMA user_version=1")
        old.commit()
        old.close()
        library = Places(self.path)
        with self.assertRaises(sqlite3.OperationalError):
            Places(self.path)
        self.assertEqual(library.find("CAFÉ"), [(1, "Café", WELCOME)])
        self.assertEqual((library.days, library.recovery), (0, False))
        library.save("Renamed", HOME, 1)
        library.close()
        library = Places(self.path)
        self.assertEqual(library.find("newtab"), [(1, "Renamed", HOME)])
        library.delete(1)
        self.assertFalse(library.find())
        library.db.execute("PRAGMA user_version=42")
        library.close()
        with self.assertRaises(ValueError):
            Places(self.path)

    def test_expiration_and_clear(self):
        library = Places(self.path)
        library.visit(WELCOME)
        self.assertFalse(library.find(history=True))
        library.configure(1, True)
        with patch("places.time.time", return_value=100000):
            library.visit(WELCOME)
            library.visit("https://blocked.invalid/")
        with patch("places.time.time", return_value=186399):
            self.assertEqual(len(library.find(history=True)), 1)
        with patch("places.time.time", return_value=186400):
            self.assertFalse(library.find(history=True))
        library.save("Welcome", WELCOME)
        library.visit(WELCOME)
        library.checkpoint([WELCOME], 0)
        library.clear()
        library.db.close()
        library = Places(self.path)
        self.assertFalse(library.find())
        self.assertFalse(library.find(history=True))
        self.assertIsNone(library.take_session())
        self.assertEqual((library.days, library.recovery), (0, False))
        library.close()

    def test_crash_and_interrupted_restore(self):
        child = subprocess.run([sys.executable, "-c", """
import os, sys
from places import Places, HOME, WELCOME
library = Places(sys.argv[1])
library.configure(7, True)
library.checkpoint([HOME, WELCOME, HOME], 1)
os._exit(19)
""", str(self.path)], cwd=Path(__file__).parent)
        self.assertEqual(child.returncode, 19)
        library = Places(self.path)
        self.assertEqual(library.take_session(), ([HOME, WELCOME, HOME], 1))
        library.checkpoint([WELCOME], 0)
        library.db.close()  # Another crash while recovering
        library = Places(self.path)
        self.assertIsNone(library.take_session())
        library.checkpoint([HOME], 0)
        library.close()
        library = Places(self.path)
        self.assertIsNone(library.take_session())
        library.close()

    def test_opt_in_and_route_boundary(self):
        with self.assertRaises(ValueError):
            database("../escape")
        transient = Places()
        with self.assertRaises(ValueError):
            transient.configure(1, True)
        transient.close()
        library = Places(self.path)
        library.checkpoint([WELCOME], 0)
        self.assertIsNone(library.take_session())
        library.configure(1, True)
        secret = "aether://welcome?secret=private-field"
        library.checkpoint([secret], 0)
        library.visit(secret)
        with self.assertRaises(ValueError):
            library.save("Blocked", secret)
        self.assertIsNone(library.take_session())
        library.close()
        self.assertNotIn(secret.encode(), self.path.read_bytes())


if __name__ == "__main__":
    unittest.main()
