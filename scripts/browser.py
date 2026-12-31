# SPDX-License-Identifier: MPL-2.0
"""A host-owned navigation window for the confined, single-frame preview."""
import math
import platform
import queue
import random
import subprocess
import sys
import threading
import tkinter as tk
from tkinter import ttk

from check_boundary import build_worker, verify
from live import build_host
from preview import capture

HOME, WELCOME = "aether://newtab", "aether://welcome"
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


class Browser:
    def __init__(self, root, host, fetch):
        self.root, self.host, self.fetch = root, host, fetch
        self.history, self.index = [HOME], 0
        self.pending = None
        self.results = queue.Queue()
        self.render_lock = threading.Lock()
        self.photo = None
        root.title("Aether  ·  Offline preview")
        root.geometry("960x640")
        root.minsize(720, 480)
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
            style.configure("Welcome.TButton", foreground="#0a2532", background="#85e5d9",
                            padding=(16, 9), font=("DejaVu Sans", 10, "bold"))
            style.map("Welcome.TButton", background=[("active", "#b2fff2")])
            style.configure("TLabel", foreground="#aebddd", font=("DejaVu Sans", 9))
        bar = ttk.Frame(root, padding=8)
        bar.pack(fill="x")
        def button(name, command):
            item = ttk.Button(bar, text=name, width=len(name)+2, command=command)
            item.pack(side="left", padx=2)
            return item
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
        self.stage = tk.Frame(root, bg="#101932", takefocus=True)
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
        for sequence, action in bindings.items():
            root.bind(sequence, lambda event, fn=action: self.shortcut(fn))
        self.commit(HOME, 0, None)
        self.timer = root.after(40, self.poll)

    @staticmethod
    def shortcut(action):
        action()
        return "break"

    def draw(self, event):
        w, h = event.width, event.height
        landscape(self.home, w, h)
        for tag, offset in (("brand", -80), ("prompt", -26), ("field", 16), ("demo", 76)):
            self.home.coords(tag, w/2, h*.49+offset)
        self.home.itemconfigure("field", width=min(520, w*.7))

    def focus_address(self):
        self.address.focus_set()
        self.address.selection_range(0, "end")

    def restore(self):
        self.address.delete(0, "end")
        self.address.insert(0, self.history[self.index])

    def escape(self):
        self.cancel()
        self.focus_page()

    def focus_page(self):
        self.restore()
        self.stage.focus_set()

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
            self.status.set({"offline": "Offline preview · Web browsing is disabled.",
                             "invalid": "Invalid address · Enter a full https:// address or aether://welcome."
                             }.get(route, "Address check failed. Nothing opened."))

    def controls(self):
        for widget, enabled in ((self.back, self.index > 0),
                                (self.forward, self.index+1 < len(self.history)),
                                (self.reload, not self.pending), (self.stop, self.pending)):
            widget.state(["!disabled" if enabled else "disabled"])

    def cancel(self):
        if self.pending:
            self.pending.set()
            self.pending = None
            self.status.set("Stopped")
            self.controls()

    def move(self, delta):
        i = self.index + delta
        if 0 <= i < len(self.history):
            self.open(self.history[i], i)

    def refresh(self):
        self.open(self.history[self.index], self.index)

    def open(self, url, index=None):
        self.cancel()
        self.restore()
        if url == HOME:
            self.commit(HOME, index, None)
            return
        if url != WELCOME:
            raise ValueError("Unknown host route")
        token = self.pending = threading.Event()
        self.status.set("Loading bundled page…")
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
                if token is not self.pending:
                    continue
                self.pending = None
                if data is None:
                    self.status.set("Confined page unavailable. Nothing opened.")
                    self.controls()
                else:
                    self.commit(WELCOME, index, tk.PhotoImage(data=data, format="PPM"))
        except queue.Empty:
            pass
        self.timer = self.root.after(40, self.poll)

    def commit(self, url, index, photo):
        if index is not None:
            self.index = index
        elif url != self.history[self.index]:
            self.history[self.index+1:] = [url]
            self.index += 1
        self.photo = photo
        self.page.place_forget()
        self.home.pack_forget()
        self.center.delete(0, "end")
        if url == HOME:
            self.home.pack(fill="both", expand=True)
            self.center.focus_set()
        else:
            self.page.configure(image=photo)
            self.page.place(relx=.5, rely=.5, anchor="center")
            self.stage.focus_set()
        self.status.set("Offline preview   ·   " + ("New tab" if url == HOME else "Bundled page · Snapshot"))
        self.restore()
        self.controls()

    def close(self):
        self.cancel()
        self.root.after_cancel(self.timer)
        self.root.destroy()


def renderer(worker):
    def fetch(token):
        return verify(worker, capture=lambda cmd, **kw: capture(cmd, cancel=token, **kw))
    return fetch


if __name__ == "__main__":
    if (sys.platform, platform.machine()) not in {("linux", "x86_64"), ("darwin", "arm64")}:
        sys.exit("The confined preview requires Linux x86-64 or macOS arm64")
    host, worker = build_host(), build_worker()
    root = tk.Tk()
    Browser(root, host, renderer(worker))
    root.mainloop()
