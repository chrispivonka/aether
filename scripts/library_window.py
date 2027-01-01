# SPDX-License-Identifier: MPL-2.0
"""Keyboard-accessible bookmark editor, history and retention preferences."""
import tkinter as tk
from tkinter import messagebox, ttk

from places import DAYS, ROUTES


class Library:
    def __init__(self, app, add=False):
        self.app = app
        self.store = app.places
        win = self.window = tk.Toplevel(app.root)
        win.title("Aether · Library")
        win.transient(app.root)
        win.protocol("WM_DELETE_WINDOW", self.close)
        win.bind("<Escape>", self.close)
        body = ttk.Frame(win, padding=18)
        body.pack(fill="both", expand=True)
        body.columnconfigure(0, weight=1)
        body.rowconfigure(1, weight=1)

        filters = ttk.Frame(body)
        filters.grid(row=0, column=0, sticky="ew")
        self.kind = ttk.Combobox(filters, state="readonly", width=13, values=("Bookmarks", "History"))
        self.kind.current(0)
        self.kind.pack(side="left")
        self.kind.bind("<<ComboboxSelected>>", self.refresh)
        ttk.Label(filters, text="Search").pack(side="left", padx=10)
        self.query = tk.StringVar()
        self.search = ttk.Entry(filters, textvariable=self.query, exportselection=False)
        self.search.pack(side="left", fill="x", expand=True)
        self.query.trace_add("write", self.refresh)
        self.search.bind("<Down>", lambda _: self.rows.focus_set())
        self.search.bind("<Return>", self.open)
        listing = ttk.Frame(body)
        listing.grid(row=1, column=0, sticky="nsew", pady=12)
        self.rows = ttk.Treeview(listing, show="headings", columns=("name", "url"),
                                 selectmode="browse", height=8)
        self.rows.column("name", width=270)
        self.rows.column("url", width=240)
        self.rows.heading("url", text="Address")
        scroll = ttk.Scrollbar(listing, orient="vertical", command=self.rows.yview)
        self.rows.configure(yscrollcommand=scroll.set)
        scroll.pack(side="right", fill="y")
        self.rows.pack(side="left", fill="both", expand=True)
        self.rows.bind("<Return>", self.open)
        self.rows.bind("<Double-1>", self.open)
        self.rows.bind("<Delete>", self.delete)
        self.rows.bind("<BackSpace>", self.delete)
        self.rows.bind("<F2>", self.edit)
        actions = ttk.Frame(body)
        actions.grid(row=2, column=0, sticky="ew")
        for name, action in (("Open", self.open), ("Edit", self.edit), ("Delete", self.delete),
                             ("Bookmark current page", self.add)):
            button = ttk.Button(actions, text=name, command=action)
            button.pack(side="left", padx=2)
            if name == "Edit":
                self.edit_button = button

        editor = self.editor = ttk.Frame(body)
        editor.grid(row=3, column=0, sticky="ew", pady=10)
        ttk.Label(editor, text="Name").pack(side="left")
        self.name = ttk.Entry(editor, exportselection=False)
        self.name.pack(side="left", fill="x", expand=True, padx=6)
        self.name.bind("<Return>", self.save)
        self.url = ttk.Combobox(editor, state="readonly", values=ROUTES, width=19)
        self.url.pack(side="left")
        ttk.Button(editor, text="Save", command=self.save).pack(side="left", padx=4)
        settings = ttk.Frame(body)
        settings.grid(row=4, column=0, sticky="ew", pady=(16, 6))
        ttk.Label(settings, text="History (days, 0 = off)").pack(side="left")
        self.days = ttk.Combobox(settings, state="readonly", values=DAYS, width=4)
        self.days.set(self.store.days)
        self.days.pack(side="left", padx=8)
        self.days.bind("<<ComboboxSelected>>", self.configure)
        self.recovery = tk.BooleanVar(value=self.store.recovery)
        toggle = ttk.Checkbutton(settings, text="Offer crash recovery", variable=self.recovery,
                                 command=self.configure)
        toggle.pack(side="left")
        if not self.store.persistent:
            toggle.state(["disabled"])
        ttk.Button(settings, text="Clear all", command=self.clear).pack(side="right")
        note = "Saved locally" if self.store.persistent else "Temporary library · erased when Aether closes"
        if self.store.paused:
            note += " · Recovery paused until a clean restart"
        ttk.Label(body, text=note).grid(row=5, column=0, sticky="w")
        self.refresh()
        win.grab_set()
        self.search.focus_set()
        if add:
            self.add()

    def refresh(self, *_):
        self.editor.grid_remove()
        self.history = self.kind.current() == 1
        self.edit_button.state(["disabled" if self.history else "!disabled"])
        self.rows.heading("name", text="Visited" if self.history else "Bookmark")
        self.rows.delete(*self.rows.get_children())
        self.items = {}
        for key, title, url in self.store.find(self.query.get(), self.history):
            row = self.rows.insert("", "end", values=(title, url))
            self.items[row] = (key, title, url)
        if self.items:
            first = next(iter(self.items))
            self.rows.selection_set(first)
            self.rows.focus(first)

    def selected(self):
        selection = self.rows.selection()
        return self.items.get(selection[0]) if selection else None

    def open(self, *_):
        item = self.selected()
        if item:
            self.close()
            self.app.open(item[2])
        return "break"

    def add(self):
        tab = self.app.tab
        self.form(None, tab.history[tab.index], tab.history[tab.index])

    def edit(self, *_):
        if not self.history and self.selected():
            self.form(*self.selected())
        return "break"

    def form(self, key, title, url):
        self.key = key
        self.name.delete(0, "end")
        self.name.insert(0, title)
        self.name.selection_range(0, "end")
        self.url.set(url)
        self.editor.grid()
        self.name.focus_set()

    def save(self, *_):
        try:
            self.store.save(self.name.get(), self.url.get(), self.key)
        except ValueError as error:
            messagebox.showerror("Bookmark", str(error), parent=self.window)
            return "break"
        self.kind.current(0)
        self.query.set("")
        self.search.focus_set()
        return "break"

    def delete(self, *_):
        if self.selected():
            self.store.delete(self.selected()[0], self.history)
            self.refresh()
        return "break"

    def configure(self, *_):
        self.store.configure(int(self.days.get()), self.recovery.get())
        self.app.checkpoint()
        self.refresh()

    def clear(self):
        if messagebox.askyesno("Clear library", "Delete all bookmarks, history and recovery data? "
                               "This also turns off history and recovery. Open tabs stay open.",
                               default="no", parent=self.window):
            self.app.clear_library()
            self.close()

    def close(self, *_):
        self.window.destroy()
        self.app.content_target().focus_set()
        return "break"
