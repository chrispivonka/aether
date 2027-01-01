# SPDX-License-Identifier: MPL-2.0
"""Exercise the host on a disposable display, never on a user's desktop."""
import subprocess
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch
import threading
import time
import tkinter as tk

from browser import Browser, HOME, WELCOME, MAC, renderer
from check_boundary import ROOT, build_worker
from preview import capture
from places import Places


def wait(root, ready):
    deadline = time.monotonic() + 115
    while not ready():
        if time.monotonic() > deadline:
            raise TimeoutError("No result from the preview host")
        root.update()
        time.sleep(.01)
    root.update()


def check(root):
    # An untrusted frame can draw a lookalike toolbar inside its own rectangle.
    frame = b"P6\n480 320\n255\n" + b"\x11\x28\x45" * (480*320)
    host = ROOT / "target/debug/aether"
    app = Browser(root, host, lambda _: frame)
    root.update()
    root.focus_force()
    root.update()
    mod = "Command" if MAC else "Control"

    def press(sequence):
        root.event_generate(sequence)
        root.update()

    original = app.tab
    app.open(WELCOME)
    # The result is queued on the main thread after the tab switch.
    app.new_tab()
    wait(root, lambda: original.pending is None)
    assert original.title == "Welcome" and app.tab.title == "New tab"
    assert app.address.get() == HOME and app.back.instate(["disabled"])
    assert app.rows.curselection() == (1,) and app.stop.instate(["disabled"])
    assert app.center.winfo_ismapped() and not app.page.winfo_ismapped()
    if "--capture-xvfb" in sys.argv:
        subprocess.run(["import", "-window", str(root.winfo_id()), "new-tab.png"], check=True)
    press(f"<{mod}-d>")
    panel = app.panel
    panel.name.delete(0, "end")
    panel.name.insert(0, "My start page")
    panel.name.focus_force()
    root.update()
    panel.name.event_generate("<Return>")
    root.update()
    panel.query.set("START")
    assert panel.selected()[1:] == ("My start page", HOME)
    panel.rows.focus_force()
    root.update()
    panel.rows.event_generate("<F2>")
    root.update()
    assert panel.editor.winfo_ismapped()
    panel.url.set(WELCOME)
    panel.name.delete(0, "end")
    panel.name.insert(0, "Welcome")
    panel.save()
    root.update()
    assert panel.selected()[1:] == ("Welcome", WELCOME)
    if "--capture-xvfb" in sys.argv:
        with tempfile.TemporaryDirectory() as tmp:
            image = str(Path(tmp) / "library.png")
            subprocess.run(["import", "-window", str(panel.window.winfo_id()), image], check=True)
            subprocess.run(["convert", "new-tab.png", image, "+append", "new-tab.png"], check=True)
    panel.rows.focus_force()
    root.update()
    panel.rows.event_generate("<Delete>")
    root.update()
    assert not app.places.find()
    panel.close()
    print("LIBRARY_KEYS_OK")
    app.center.focus_force()
    root.update()
    press("<Tab>")
    assert root.focus_get() == app.open_demo
    press("<F6>")
    assert root.focus_get() == app.address and app.address.selection_present()
    press("<F6>")
    assert root.focus_get() == app.rows
    press("<Return>")
    assert root.focus_get() == app.center
    press("<Shift-F6>")
    assert root.focus_get() == app.rows
    press("<F6>")
    assert root.focus_get() == app.center
    app.center.insert(0, "tab two draft")
    press("<Control-Tab>")
    assert app.tab is original and app.address.get() == WELCOME
    assert app.back.instate(["!disabled"])
    assert root.focus_get() == app.stage
    press("<F6>")
    assert root.focus_get() == app.address
    press("<Shift-F6>")
    assert root.focus_get() == app.stage
    press("<Control-Shift-Tab>")
    assert app.center.get() == "tab two draft"
    app.toggle.invoke()
    root.update()
    assert not app.side.winfo_ismapped() and root.focus_get() == app.toggle
    press("<F6>")
    assert root.focus_get() == app.center and app.center.get() == "tab two draft"
    press("<Shift-F6>")
    assert root.focus_get() == app.address
    press("<Escape>")
    assert root.focus_get() == app.center
    app.toggle.invoke()
    root.update()
    assert app.side.winfo_ismapped() and root.focus_get() == app.rows
    press("<Up>")
    assert app.tab is original and app.rows.curselection() == (0,)
    press(f"<{mod}-9>")
    assert app.center.get() == "tab two draft"
    app.open(WELCOME)
    stale = app.tab.pending
    app.close_tab()
    assert stale.is_set()
    app.results.put((stale, None, frame))
    wait(root, app.results.empty)
    assert app.tab is original and app.tab.history == [HOME, WELCOME]
    for _ in range(8):
        press(f"<{mod}-t>")
        assert len(app.tabs) == 2 and app.tab.history == [HOME]
        press(f"<{mod}-w>")
        assert len(app.tabs) == 1 and app.tab is original
    app.new_tab()
    app.step(-1)
    app.close_tab()
    root.update()
    assert app.tab.history == [HOME]
    root.event_generate("<Command-l>" if MAC else "<Control-l>")
    root.update()
    assert root.focus_get() == app.address and app.address.selection_present()

    def submit(field, text):
        field.delete(0, "end")
        field.insert(0, text)
        field.event_generate("<Return>")
        root.update()

    submit(app.address, "javascript:alert(1)")
    assert app.address.get() == HOME and "Invalid" in app.status.get()
    app.center.focus_force()
    root.update()
    submit(app.center, "https://example.org/")
    assert app.tab.history == [HOME] and "disabled" in app.status.get()
    submit(app.center, WELCOME)
    wait(root, lambda: app.tab.pending is None)
    assert app.address.get() == WELCOME and app.page.winfo_ismapped()
    fake = tk.Entry(app.page)
    fake.insert(0, "https://imitator.invalid/")
    fake.place(x=0, y=0, width=480)
    root.update()
    assert fake.winfo_rooty() >= app.address.winfo_rooty() + app.address.winfo_height()
    assert app.address.get() == WELCOME
    fake.destroy()
    app.back.invoke()
    assert app.address.get() == HOME
    app.forward.invoke()
    wait(root, lambda: app.tab.pending is None)
    assert app.address.get() == WELCOME
    app.reload.invoke()
    wait(root, lambda: app.tab.pending is None)
    assert app.tab.history == [HOME, WELCOME]
    app.back.invoke()
    app.forward.invoke()
    token = app.tab.pending
    app.stop.invoke()
    assert token.is_set()
    app.results.put((token, 1, frame))
    wait(root, app.results.empty)
    assert app.address.get() == HOME and app.tab.index == 0
    app.fetch = lambda _: None
    app.forward.invoke()
    wait(root, lambda: app.tab.pending is None)
    assert app.address.get() == HOME and "unavailable" in app.status.get()
    if "--confined" in sys.argv:
        app.fetch = renderer(build_worker())
        app.open_demo.invoke()
        wait(root, lambda: app.tab.pending is None)
        assert app.address.get() == WELCOME and app.tab.photo.width() == 480
    app.close_tab()
    print("TRUSTED_BAR_OK")


def recovery(accept):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "test.sqlite"
        store = Places(path)
        store.configure(7, True)
        store.checkpoint([HOME, WELCOME], 1)
        store.db.close()
        root = tk.Tk()
        calls = []
        frame = b"P6\n1 1\n255\n" + b"xyz"

        def fetch(_):
            calls.append(True)
            return frame

        with patch("browser.messagebox.askyesno", return_value=accept) as prompt:
            app = Browser(root, None, fetch, Places(path))
            prompt.assert_called_once()
        wait(root, lambda: all(t.pending is None for t in app.tabs))
        assert len(calls) == int(accept)
        assert len(app.tabs) == (2 if accept else 1)
        assert app.address.get() == (WELCOME if accept else HOME)
        app.center.insert(0, "sensitive-draft-marker")
        app.new_tab()
        app.clear_library()
        assert all(len(t.history) == 1 and not t.draft for t in app.tabs)
        app.close()
        assert b"sensitive-draft-marker" not in path.read_bytes()
    print("RECOVERY_CONSENT_OK", accept)


if __name__ == "__main__":
    cancelled = threading.Event()
    cancelled.set()
    try:
        capture([sys.executable, "-c", "import time; time.sleep(5)"], cancel=cancelled)
    except InterruptedError:
        pass
    else:
        raise AssertionError("Cancelled renderer was accepted")
    subprocess.run([sys.executable, str(ROOT / "scripts/test_places.py")], check=True)
    check(tk.Tk())
    recovery(False)
    recovery(True)
