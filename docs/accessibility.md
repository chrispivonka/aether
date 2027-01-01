# Keyboard and screen reader checks

## Snapshot preview

Start the [Tk preview](../README.md) with a disposable profile. Use keyboard
navigation on macOS and Fn if the keyboard reserves F6 for system controls.

1. From the new tab field press Tab to reach Open welcome page. Shift+Tab
   returns to the field. Follow the focus outline as you move. On macOS
   check the native focus ring. Elsewhere check the dark outline on the
   mint button and the mint highlight on the entry, list and snapshot.
2. Press F6 from the field to select the address, again to reach the tab
   list and again to return to the field. Reverse with Shift+F6. Toggle
   the sidebar with Ctrl+Shift+S (Command+Shift+S on macOS). Both directions
   should skip the hidden list. Region changes preserve drafts.
3. Press Space on Open welcome page. The snapshot is a single focus stop.
   F6 or Ctrl+L (Command+L on macOS) leaves it. Escape cancels any pending
   load, restores the committed address and returns to content. Enter on
   the tab list also returns to content.
4. With two tabs, change selection with the arrow keys in the list. Check
   the selected row, tab count, address and enabled Back and Forward states.
   Close a tab and confirm focus remains in the surviving tab.

Run `python3 scripts/test_browser.py` on a disposable graphical session
after building the desktop app. This checks Tk focus, not spoken output.

## Native verification for #12

Record commit, OS, reader version, navigation mode, shortcut and actual
announcement separately for each surface. Check names and roles for the
address and new tab text fields, navigation buttons and list. Confirm
selection, disabled states, load status and focus announcements on each
transition. A visual label alone does not establish an accessible name.

| Reader | Inspect with | Tk host | Default Servo window |
| --- | --- | --- | --- |
| VoiceOver on macOS | Accessibility Inspector | Pending | Pending |
| Orca on Linux | Accerciser | Pending | Pending |
| NVDA on Windows | Accessibility Insights | Pending | Pending |

The Tk snapshot contains pixels only. Missing page semantics there are a
host limitation. The default desktop has no Tk controls. In that window
check for the Aether heading and bundled paragraph, then use Ctrl+T,
Ctrl+Tab and Ctrl+W (Command+T and Command+W on macOS) to verify tab changes.

## Isolating engine issues

Use the standalone fixtures in a local Servo test shell and a reference
browser on the same system. Keep file and web navigation disabled in Aether.

- [Document](fixtures/document.html) checks heading navigation, reading
  order and omission of the decorative mark.
- [Controls](fixtures/controls.html) checks the field label, checked state
  after Space, and skipping the disabled button on Tab.

No engine defect is confirmed yet. If a failure reproduces in standalone
Servo, file a separate engine issue with the smallest failing fixture,
engine revision, reader details and expected and actual output. Link it
from #12. Keep host-only failures on #12.
