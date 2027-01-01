# SPDX-License-Identifier: MPL-2.0
"""A host-owned navigation window for the confined, single-frame preview."""
from dataclasses import dataclass, field
import argparse
import math
import platform
import queue
import random
import sqlite3
import subprocess
import sys
import threading
import tkinter as tk
from tkinter import messagebox, ttk

from check_boundary import build_worker, verify
from library_window import Library
from live import build_host
from places import HOME, WELCOME, Places, database
from preview import capture
MAC = sys.platform == "darwin"


def classify(host, text):
    if len(text.encode()) > 8192:
        return "invalid"
    result = subprocess.run([host, "--classify-address"], input=text.encode(),
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                            check=True, timeout=4)
    return result.stdout.strip().decode("ascii")


def landscape(canvas, width, height):
    """Paint only host-owned scenery. Keep the page image in a separate widget."""
    canvas.delete("sky")
    rng = random.Random(41)
    for y in range(0, height, 3):
        t = (y / height) ** 1.7
        color = "#%02x%02x%02x" % (11+int(55*t), 18+int(73*t), 43+int(113*t))
        canvas.create_rectangle(0, y, width, y+3, fill=color, outline="", tags="sky")
    for i in range(60):
        x, y = rng.random()*width, rng.random()*height*.76
        r = 1 + (i % 9 == 0)
        canvas.create_oval(x, y, x+r, y+r, fill="#b0cced", outline="", tags="sky")
    # A continuous curtain with a turquoise rim and a long indigo falloff.
    for step in range(100):
        t = step/99
        points = []
        for n in range(121):
            x = n/120
            crest = .14 + .096*math.cos(x*5.9) + .035*math.sin(14*x+.3)
            falloff = .23 + .12*math.cos(x*8) + .035*math.sin(x*28)
            points.extend((width*x, height*(crest+(t-.77)*falloff)))
        glow = math.exp(-((t-.76)/.105)**2)
        haze = math.exp(-((t-.54)/.21)**2)
        rgb = (11+int(35*haze+14*glow), 18+int(50*haze+143*glow),
               43+int(112*haze+100*glow))
        canvas.create_line(*points, fill="#%02x%02x%02x" % rgb, width=max(3, height/200), tags="sky")
    for i in range(160):
        x, y = rng.random()*width, rng.random()*height*.68
        r = rng.choice((.6, .8, 1.2))
        canvas.create_oval(x-r, y-r, x+r, y+r, fill=rng.choice(("#bcccea", "#667cbb", "#536bad")),
                           outline="", tags="sky")
    for k, color in enumerate(("#293765", "#18274c", "#0c1732")):
        ridge = [0, height]
        for i in range(91):
            t = i/90
            y = .74 + k*.087 + .05*math.sin(12*t+k*4) + .04*math.sin(21*t+k) + rng.random()*.02
            ridge.extend((width*t, height*y))
        canvas.create_polygon(*ridge, width, height, fill=color, tags="sky")
    canvas.tag_lower("sky")


@dataclass(eq=False)
class Tab:
    history: list = field(default_factory=lambda: [HOME])
    index: int = 0
    pending: object = None
    photo: object = None
    status: str = ""
    draft: str = ""

    @property
    def title(self):
        if self.pending:
            return "Loading…"
        return "New tab" if self.history[self.index] == HOME else "Welcome"


class Browser:
    def __init__(self, root, host, fetch, places=None):
        self.places = places or Places()
        session = self.places.take_session()
        self.root, self.host, self.fetch = root, host, fetch
        self.tab = Tab()
        self.tabs = [self.tab]
        self.results = queue.Queue()
        self.render_lock = threading.Lock()
        root.title("Aether  ·  Offline preview")
        root.geometry("1100x680")
        root.minsize(820, 500)
        root.protocol("WM_DELETE_WINDOW", self.close)
        style = ttk.Style(root)
        if not MAC:
            style.theme_use("clam")
            style.configure(".", background="#10182c", foreground="#e5edff",
                            font=("DejaVu Sans", 10))
            style.configure("TButton", borderwidth=0, relief="flat", padding=(4, 7),
                            background="#10182c", focuscolor="#6de2d6")
            style.map("TButton", background=[("pressed", "#344265"), ("active", "#233253")],
                      foreground=[("disabled", "#8290ad")])
            style.configure("TEntry", bordercolor="#394866", lightcolor="#202e48",
                            darkcolor="#202e48", fieldbackground="#202e48",
                            insertcolor="#ffffff", padding=(9, 4))
            style.map("TEntry", bordercolor=[("focus", "#6de2d6")])
            style.configure("Welcome.TButton", focuscolor="#0a2532", foreground="#0a2532", background="#85e5d9",
                            padding=(16, 9), font=("DejaVu Sans", 10, "bold"))
            style.map("Welcome.TButton", background=[("active", "#b2fff2")])
            style.configure("Treeview", fieldbackground="#202e48", background="#202e48",
                            foreground="#e5edff", rowheight=25)
            style.map("Treeview", background=[("selected", "#22485e")],
                      foreground=[("selected", "#a1fff0")])
            style.configure("TLabel", foreground="#aebddd", font=("DejaVu Sans", 9))
        bar = ttk.Frame(root, padding=8)
        bar.pack(fill="x")
        def button(name, command):
            item = ttk.Button(bar, text=name, width=len(name)+2, command=command)
            item.pack(side="left", padx=2)
            return item
        self.toggle = button("Tabs", self.toggle_sidebar)
        self.back = button("Back", lambda: self.move(-1))
        self.forward = button("Forward", lambda: self.move(1))
        self.reload = button("Reload", self.refresh)
        self.stop = button("Stop", self.cancel)
        button("Home", lambda: self.open(HOME))
        self.address = ttk.Entry(bar, name="address", exportselection=False)
        self.address.pack(side="left", fill="x", expand=True, padx=7, ipady=4)
        button("Go", lambda: self.submit(self.address))
        self.status = tk.StringVar()
        ttk.Label(root, textvariable=self.status, padding=(12, 5)).pack(side="bottom", fill="x")
        self.side = ttk.Frame(root, padding=(10, 16))
        self.side.pack(side="left", fill="y")
        ttk.Button(self.side, text="+   New tab", command=self.new_tab).pack(fill="x")
        ttk.Label(self.side, text="PINNED", padding=(6, 18, 6, 6)).pack(anchor="w")
        for name, route in (("New tab page", HOME), ("Welcome", WELCOME)):
            ttk.Button(self.side, text=name, command=lambda r=route: self.open(r)).pack(fill="x")
        ttk.Separator(self.side).pack(fill="x", pady=12)
        self.count = ttk.Label(self.side, padding=(6, 0, 6, 8))
        self.count.pack(anchor="w")
        self.rows = tk.Listbox(self.side, width=21, height=6, activestyle="underline",
                               font=("TkDefaultFont", 12), borderwidth=0, highlightthickness=1,
                               bg="#10182c", fg="#c4d3ed", selectbackground="#22485e",
                               selectforeground="#a1fff0", highlightbackground="#10182c",
                               highlightcolor="#6de2d6", exportselection=False)
        self.rows.pack(fill="both", expand=True)
        self.rows.bind("<<ListboxSelect>>", self.choose)
        for key, offset in (("<Up>", -1), ("<Down>", 1)):
            self.rows.bind(key, lambda event, d=offset: self.shortcut(
                lambda: self.select((self.tabs.index(self.tab)+d) % len(self.tabs), sidebar=True)))
        self.rows.bind("<Return>", lambda _: self.focus_page())
        ttk.Button(self.side, text="Close tab", command=self.close_tab).pack(fill="x", pady=6)
        ttk.Button(self.side, text="Library", command=self.library).pack(fill="x")
        self.stage = tk.Frame(root, bg="#101932", highlightthickness=2,
                              highlightbackground="#101932", highlightcolor="#6de2d6")
        self.stage.pack(fill="both", expand=True)
        self.page = tk.Label(self.stage, borderwidth=0, highlightthickness=0)
        self.page.bind("<Button-1>", lambda _: self.focus_page())
        self.home = tk.Canvas(self.stage, highlightthickness=0, bg="#101932")
        self.home.bind("<Configure>", self.draw)
        self.home.create_text(0, 0, text="Aether", fill="white", font=("TkDefaultFont", 40, "bold"), tags="brand")
        self.home.create_text(0, 0, text="Enter an address to check it offline", fill="#cce4ff", font=("TkDefaultFont", 12), tags="prompt")
        self.center = ttk.Entry(self.home, name="new_tab_address", font=("TkDefaultFont", 14), exportselection=False)
        self.home.create_window(0, 0, window=self.center, height=44, tags="field")
        self.open_demo = ttk.Button(self.home, text="Open welcome page", command=lambda: self.open(WELCOME))
        if not MAC:
            self.open_demo.configure(style="Welcome.TButton")
        self.home.create_window(0, 0, window=self.open_demo, tags="demo")
        for entry in (self.address, self.center):
            entry.bind("<Return>", lambda e: self.submit(e.widget))
        mod = "Command" if MAC else "Control"
        bindings = {f"<{mod}-l>": self.focus_address, f"<{mod}-r>": self.refresh,
                    "<F5>": self.refresh, "<Escape>": self.escape,
                    "<Command-bracketleft>" if MAC else "<Alt-Left>": lambda: self.move(-1),
                    "<Command-bracketright>" if MAC else "<Alt-Right>": lambda: self.move(1)}
        bindings.update({f"<{mod}-d>": lambda: self.library(True),
                         f"<{mod}-Shift-O>": self.library})
        bindings.update({"<F6>": lambda: self.cycle_focus(1),
                         "<Shift-F6>": lambda: self.cycle_focus(-1)})
        bindings.update({f"<{mod}-t>": self.new_tab, f"<{mod}-w>": self.close_tab,
                         f"<{mod}-Shift-S>": self.toggle_sidebar,
                         "<Control-Tab>": lambda: self.step(1),
                         "<Control-Shift-Tab>": lambda: self.step(-1)})
        if not MAC:
            bindings["<Control-ISO_Left_Tab>"] = lambda: self.step(-1)
        for n in range(1, 10):
            bindings[f"<{mod}-{n}>"] = lambda n=n: self.select(-1 if n == 9 else n-1)
        for sequence, action in bindings.items():
            root.bind(sequence, lambda event, fn=action: self.shortcut(fn))
        self.present()
        self.timer = root.after(40, self.poll)
        self.expiry = root.after(60000, self.expire)
        if session and messagebox.askyesno(
                "Recover tabs", f"Restore {len(session[0])} tabs from the interrupted session? "
                "Choosing No discards them.", default="no", parent=root):
            self.recover(*session)
        self.checkpoint()

    def expire(self):
        self.places.expire()
        self.expiry = self.root.after(60000, self.expire)

    def library(self, add=False):
        self.panel = Library(self, add)

    def checkpoint(self):
        if not self.places.recovery or self.places.paused:
            return
        self.places.checkpoint([tab.history[tab.index] for tab in self.tabs],
                               self.tabs.index(self.tab))

    def recover(self, routes, active):
        self.tabs = [Tab() for _ in routes]
        for tab, route in zip(self.tabs, routes):
            if route == WELCOME:
                self.tab = tab
                self.open(WELCOME)
        self.tab = self.tabs[active]
        self.present()

    def clear_library(self):
        self.places.clear()
        for tab in self.tabs:
            if tab.pending:
                tab.pending.set()
                tab.pending = None
                tab.status = ""
            tab.history = [tab.history[tab.index]]
            tab.index = 0
            tab.draft = ""
        self.present()

    @staticmethod
    def shortcut(action):
        action()
        return "break"

    def toggle_sidebar(self):
        if self.side.winfo_manager():
            self.side.pack_forget()
            self.toggle.focus_set()
        else:
            self.side.pack(side="left", fill="y", before=self.stage)
            self.rows.focus_set()
            self.rows.see(self.tabs.index(self.tab))

    def new_tab(self):
        self.tabs.append(Tab())
        self.select(-1)

    def step(self, offset):
        self.select((self.tabs.index(self.tab) + offset) % len(self.tabs))

    def choose(self, _):
        selection = self.rows.curselection()
        if selection:
            self.select(selection[0], sidebar=True)

    def select(self, i, sidebar=False):
        if i >= len(self.tabs) or self.tabs[i] is self.tab:
            return
        self.tab.draft = self.center.get()
        self.tab = self.tabs[i]
        self.present()
        self.checkpoint()
        if sidebar:
            self.rows.focus_set()

    def close_tab(self):
        if len(self.tabs) == 1:
            self.close()
            return
        index = self.tabs.index(self.tab)
        self.cancel()
        self.tabs.pop(index)
        self.tab = self.tabs[min(index, len(self.tabs)-1)]
        self.present()
        self.checkpoint()

    def update_rows(self):
        self.rows.delete(0, "end")
        for i, tab in enumerate(self.tabs, 1):
            self.rows.insert("end", f"  {i:02}    {tab.title}")
        i = self.tabs.index(self.tab)
        self.rows.selection_set(i)
        self.rows.activate(i)
        self.rows.see(i)
        self.count.configure(text=f"TABS   {len(self.tabs)}")
        self.root.title(f"{self.tab.title}  ·  Aether  ·  {i+1}/{len(self.tabs)}")

    def message(self, text):
        self.tab.status = text
        self.status.set(text)

    def draw(self, event):
        w, h = event.width, event.height
        landscape(self.home, w, h)
        for tag, offset in (("brand", -80), ("prompt", -26), ("field", 16), ("demo", 76)):
            self.home.coords(tag, w/2, h*.49+offset)
        self.home.itemconfigure("field", width=min(520, w*.7))

    def cycle_focus(self, direction):
        # Group children by their top-level container, including canvas controls.
        group = self.root.focus_get()
        while group and group.master != self.root:
            group = group.master
        regions = [(self.address.master, self.focus_address)]
        if self.side.winfo_ismapped():
            regions.append((self.side, self.rows.focus_set))
        regions.append((self.stage, self.content_target().focus_set))
        for index, (container, _) in enumerate(regions):
            if group == container:
                regions[(index + direction) % len(regions)][1]()
                return
        self.focus_address()

    def content_target(self):
        return self.center if self.home.winfo_manager() else self.stage

    def focus_address(self):
        self.address.focus_set()
        self.address.selection_range(0, "end")

    def restore(self):
        self.address.delete(0, "end")
        self.address.insert(0, self.tab.history[self.tab.index])

    def escape(self):
        self.cancel()
        self.focus_page()

    def focus_page(self):
        self.restore()
        self.content_target().focus_set()

    def submit(self, field):
        self.cancel()
        try:
            route = classify(self.host, field.get())
        except (OSError, subprocess.SubprocessError, UnicodeError):
            route = "error"
        if route in ("newtab", "welcome"):
            self.open(HOME if route == "newtab" else WELCOME)
        else:
            self.restore()
            self.message({"offline": "Offline preview · Web browsing is disabled.",
                             "invalid": "Invalid address · Enter a full https:// address or aether://welcome."
                             }.get(route, "Address check failed. Nothing opened."))

    def controls(self):
        self.update_rows()
        for widget, enabled in ((self.back, self.tab.index > 0),
                                (self.forward, self.tab.index+1 < len(self.tab.history)),
                                (self.reload, not self.tab.pending), (self.stop, self.tab.pending)):
            widget.state(["!disabled" if enabled else "disabled"])

    def cancel(self):
        if self.tab.pending:
            self.tab.pending.set()
            self.tab.pending = None
            self.message("Stopped")
            self.controls()

    def move(self, delta):
        i = self.tab.index + delta
        if 0 <= i < len(self.tab.history):
            self.open(self.tab.history[i], i)

    def refresh(self):
        self.open(self.tab.history[self.tab.index], self.tab.index)

    def open(self, url, index=None):
        self.cancel()
        self.restore()
        if url == HOME:
            self.commit(self.tab, HOME, index, None)
            return
        if url != WELCOME:
            raise ValueError("Unknown host route")
        token = self.tab.pending = threading.Event()
        self.message("Loading bundled page…")
        self.controls()
        results, fetch, lock = self.results, self.fetch, self.render_lock

        def load():
            try:
                with lock:
                    if token.is_set():
                        return
                    data = fetch(token)
            except Exception:
                data = None
            results.put((token, index, data))

        threading.Thread(target=load, daemon=True).start()

    def poll(self):
        try:
            while True:
                token, index, data = self.results.get_nowait()
                owner = next((tab for tab in self.tabs if tab.pending is token), None)
                if owner is None:
                    continue
                owner.pending = None
                if data is None:
                    owner.status = "Confined page unavailable. Nothing opened."
                    if owner is self.tab:
                        self.status.set(owner.status)
                        self.controls()
                    else:
                        self.update_rows()
                else:
                    self.commit(owner, WELCOME, index, tk.PhotoImage(data=data, format="PPM"))
        except queue.Empty:
            pass
        self.timer = self.root.after(40, self.poll)

    def commit(self, tab, url, index, photo):
        if index is not None:
            tab.index = index
        elif url != tab.history[tab.index]:
            tab.history[tab.index+1:] = [url]
            tab.index += 1
        self.places.visit(url)
        self.checkpoint()
        tab.photo = photo
        tab.draft = ""
        tab.status = "Offline preview   ·   " + ("New tab" if url == HOME else "Bundled page · Snapshot")
        if tab is self.tab:
            self.present()
        else:
            self.update_rows()

    def present(self):
        url = self.tab.history[self.tab.index]
        self.status.set(self.tab.status or "Offline preview   ·   New tab")
        self.page.place_forget()
        self.home.pack_forget()
        self.center.delete(0, "end")
        self.stage.configure(takefocus=url != HOME)
        if url == HOME:
            self.center.insert(0, self.tab.draft)
            self.home.pack(fill="both", expand=True)
            self.center.focus_set()
        else:
            self.page.configure(image=self.tab.photo)
            self.page.place(relx=.5, rely=.5, anchor="center")
            self.stage.focus_set()
        self.restore()
        self.controls()

    def close(self):
        for tab in self.tabs:
            if tab.pending:
                tab.pending.set()
        self.root.after_cancel(self.timer)
        self.root.after_cancel(self.expiry)
        self.places.close()
        self.root.destroy()


def renderer(worker):
    def fetch(token):
        return verify(worker, capture=lambda cmd, **kw: capture(cmd, cancel=token, **kw))
    return fetch


if __name__ == "__main__":
    if (sys.platform, platform.machine()) not in {("linux", "x86_64"), ("darwin", "arm64")}:
        sys.exit("The confined preview requires Linux x86-64 or macOS arm64")
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--profile", help="Opt into a local preview library")
    args = parser.parse_args()
    try:
        places = Places(database(args.profile) if args.profile is not None else None)
    except (ValueError, OSError, sqlite3.Error):
        sys.exit("Cannot open preview library. Check the profile name, permissions and other running windows.")
    host, worker = build_host(), build_worker()
    root = tk.Tk()
    Browser(root, host, renderer(worker), places)
    root.mainloop()
