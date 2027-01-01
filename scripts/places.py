# SPDX-License-Identifier: MPL-2.0
"""Local records for the Tk host. The worker never gets this connection."""
import os
from pathlib import Path
import re
import sqlite3
import sys
import time

HOME, WELCOME = "aether://newtab", "aether://welcome"
ROUTES = (HOME, WELCOME)
DAYS = (0, 1, 7, 30, 90)
MAX_TABS = 50


def database(name):
    if not re.fullmatch(r"[a-z0-9-]{1,32}", name):
        raise ValueError("Use 1–32 lowercase letters, digits or hyphens for the profile")
    if sys.platform == "darwin":
        base = Path.home() / "Library/Application Support"
    else:
        base = Path(os.environ.get("XDG_DATA_HOME", ""))
        if not base.is_absolute():
            base = Path.home() / ".local/share"
    base.mkdir(parents=True, exist_ok=True)
    for component in ("Aether", "preview-" + name):
        base /= component
        base.mkdir(mode=0o700, exist_ok=True)
        meta = base.lstat()
        if base.is_symlink() or meta.st_uid != os.geteuid() or meta.st_mode & 0o077:
            raise ValueError("Preview storage must be a private user directory")
    path = base / "library.sqlite"
    if path.is_symlink():
        raise ValueError("Refusing linked library")
    return path


class Places:
    def __init__(self, path=None):
        self.persistent = path is not None
        self.paused = False
        self.db = sqlite3.connect(path if self.persistent else ":memory:", timeout=0)
        try:
            self.db.execute("PRAGMA locking_mode=EXCLUSIVE")
            self.db.execute("PRAGMA secure_delete=ON")
            self.db.execute("PRAGMA trusted_schema=OFF")
            with self.db:
                self.db.execute("BEGIN EXCLUSIVE")
                version, = self.db.execute("PRAGMA user_version").fetchone()
                if version == 0:
                    self.db.execute("CREATE TABLE bookmarks(id INTEGER PRIMARY KEY, title TEXT NOT NULL, url TEXT NOT NULL)")
                    version = 1
                if version == 1:
                    self.db.execute("CREATE TABLE visits(id INTEGER PRIMARY KEY, visited INTEGER, url TEXT)")
                    self.db.execute("CREATE TABLE settings(days INTEGER, recovery INTEGER)")
                    self.db.execute("INSERT INTO settings VALUES(0,0)")
                    self.db.execute("CREATE TABLE tabs(position INTEGER PRIMARY KEY, url TEXT, active INTEGER)")
                    self.db.execute("PRAGMA user_version=2")
                elif version != 2:
                    raise ValueError("Unsupported library version")
                self.days, enabled = self.db.execute("SELECT days, recovery FROM settings").fetchone()
                if self.days not in DAYS or enabled not in (0, 1):
                    raise ValueError("Invalid library settings")
                self.recovery = bool(enabled)
                self.expire()
        except Exception:
            self.db.close()
            raise

    def expire(self):
        with self.db:
            if not self.days:
                self.db.execute("DELETE FROM visits")
            else:
                self.db.execute("DELETE FROM visits WHERE visited <= ?", (int(time.time()) - self.days * 86400,))

    def configure(self, days, recovery):
        if days not in DAYS or (recovery and not self.persistent):
            raise ValueError("Unsupported retention setting")
        with self.db:
            self.db.execute("UPDATE settings SET days=?, recovery=?", (days, recovery))
            if not recovery:
                self.db.execute("DELETE FROM tabs")
        self.days, self.recovery = days, recovery
        self.expire()

    def save(self, title, url, key=None):
        title = title.strip()
        if url not in ROUTES or not 1 <= len(title) <= 120 or not title.isprintable():
            raise ValueError("Enter a bookmark name of 1–120 printable characters")
        with self.db:
            if key is None:
                self.db.execute("INSERT INTO bookmarks(title,url) VALUES(?,?)", (title, url))
            else:
                self.db.execute("UPDATE bookmarks SET title=?, url=? WHERE id=?", (title, url, key))

    def visit(self, url):
        if self.days and url in ROUTES:
            self.expire()
            with self.db:
                self.db.execute("INSERT INTO visits(visited,url) VALUES(?,?)", (int(time.time()), url))

    def find(self, query="", history=False):
        if history:
            self.expire()
            rows = self.db.execute("SELECT id,visited,url FROM visits ORDER BY id DESC")
        else:
            rows = self.db.execute("SELECT id,title,url FROM bookmarks ORDER BY id DESC")
        result = []
        for key, title, url in rows:
            if url not in ROUTES:
                continue
            if history:
                title = time.strftime("%Y-%m-%d %H:%M", time.localtime(title))
            if query.casefold() in (title + " " + url).casefold():
                result.append((key, title, url))
        return result

    def delete(self, key, history=False):
        with self.db:
            self.db.execute("DELETE FROM visits WHERE id=?" if history else
                            "DELETE FROM bookmarks WHERE id=?", (key,))

    def checkpoint(self, routes, active):
        if not self.recovery or self.paused:
            return
        with self.db:
            self.db.execute("DELETE FROM tabs")
            if 0 <= active < len(routes) <= MAX_TABS and all(url in ROUTES for url in routes):
                self.db.executemany("INSERT INTO tabs VALUES(?,?,?)",
                                    ((i, url, i == active) for i, url in enumerate(routes)))

    def take_session(self):
        # Consume before any prompt or renderer startup. A second crash cannot replay it.
        with self.db:
            rows = self.db.execute("SELECT url,active FROM tabs ORDER BY position LIMIT ?",
                                   (MAX_TABS + 1,)).fetchall()
            self.db.execute("DELETE FROM tabs")
        if (self.recovery and 0 < len(rows) <= MAX_TABS and
                all(url in ROUTES for url, _ in rows) and sum(a for _, a in rows) == 1):
            self.paused = True
            return [url for url, _ in rows], next(i for i, (_, a) in enumerate(rows) if a)
        return None

    def clear(self):
        with self.db:
            self.db.execute("DELETE FROM bookmarks")
            self.db.execute("DELETE FROM visits")
            self.db.execute("DELETE FROM tabs")
            self.db.execute("UPDATE settings SET days=0, recovery=0")
        self.days, self.recovery = 0, False

    def close(self):
        with self.db:
            self.db.execute("DELETE FROM tabs")
        self.db.close()
