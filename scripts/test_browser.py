# SPDX-License-Identifier: MPL-2.0
"""Exercise the host on a disposable display, never on a user's desktop."""
import subprocess
import sys
import threading
import time
import tkinter as tk

from browser import Browser, HOME, WELCOME, MAC, renderer
from check_boundary import ROOT, build_worker
from preview import capture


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
    if "--capture-xvfb" in sys.argv:
        subprocess.run(["import", "-window", str(root.winfo_id()), "new-tab.png"], check=True)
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
    assert app.history == [HOME] and "disabled" in app.status.get()
    submit(app.center, WELCOME)
    wait(root, lambda: app.pending is None)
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
    wait(root, lambda: app.pending is None)
    assert app.address.get() == WELCOME
    app.reload.invoke()
    wait(root, lambda: app.pending is None)
    assert app.history == [HOME, WELCOME]
    app.back.invoke()
    app.forward.invoke()
    token = app.pending
    app.stop.invoke()
    assert token.is_set()
    app.results.put((token, 1, frame))
    wait(root, app.results.empty)
    assert app.address.get() == HOME and app.index == 0
    app.fetch = lambda _: None
    app.forward.invoke()
    wait(root, lambda: app.pending is None)
    assert app.address.get() == HOME and "unavailable" in app.status.get()
    if "--confined" in sys.argv:
        app.fetch = renderer(build_worker())
        app.open_demo.invoke()
        wait(root, lambda: app.pending is None)
        assert app.address.get() == WELCOME and app.photo.width() == 480
    app.close()
    print("TRUSTED_BAR_OK")


if __name__ == "__main__":
    cancelled = threading.Event()
    cancelled.set()
    try:
        capture([sys.executable, "-c", "import time; time.sleep(5)"], cancel=cancelled)
    except InterruptedError:
        pass
    else:
        raise AssertionError("Cancelled renderer was accepted")
    check(tk.Tk())
