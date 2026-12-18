# AltPane

AltPane is a Windows desktop task switcher that replaces the built-in Alt+Tab UI while it is running. It lists the windows that would normally appear in Alt+Tab, on every connected monitor at once, and stays open when you release the trigger key. Enter, or a click, switches to the selected window. There is no live thumbnail.

The interface follows the Windows display language when it is Chinese, and can be switched between Simplified Chinese and English in Settings.

This is an independent project. It is not affiliated with NTWind or the commercial product Alt-Tab Terminator. It is released under the [MIT License](LICENSE). Copyright (c) 2026 Wenfeng Liu.

Publishing steps, including winget and a future SignPath signature, are in [RELEASING.md](RELEASING.md). The assembly version, company (`kurlez`), product name, and copyright come from `Directory.Build.props`.

## Features

**0.4.24** fixes the switcher opening with its frame first and the rows a moment later: the
window is cloaked until the first frame with content is committed, realized rows are kept
while hidden, and the memory trim waits 60 idle seconds. The log has a new
`open hotkey→content` line. See the [release notes](RELEASE_NOTES_v0.4.24.md).

**0.4.23** lowers idle CPU, disk writes and wakeups without changing features: the
window-list thread sleeps until its next deadline instead of polling every 200 ms,
`usage.json` is no longer rewritten every 15 seconds, window enumeration does cheap checks
before the costly ones, and the built-in file index no longer rescans the disk when an
unrelated setting is saved. See [Resource use (0.4.23)](#resource-use-0423) and the
[release notes](RELEASE_NOTES_v0.4.23.md).

**0.4.22** adds a Bluetooth quick-connect list. Right-click the tray icon and open
**蓝牙设备 / Bluetooth devices**: paired devices, connected and most-used first, with a
kind icon and battery when Windows reports it. Click a device to connect or disconnect it.
**管理 / Manage** pins or hides devices. Settings has **蓝牙设备快捷连接 / Bluetooth quick
connect**, on by default. See [Bluetooth devices](#bluetooth-devices-0422) and the
[release notes](RELEASE_NOTES_v0.4.22.md).

**0.4.21** lets you drop files into a window through the switcher. While dragging
files from Explorer or the desktop, Alt+Tab still opens AltPane (without taking
the foreground, so the drag is not cancelled). Hover over a window, a side-by-side
pair, or a frequent app that already has a window for about 700 ms; that window is
raised, the switcher hides, and you can drop into it. Settings has
**拖动悬停激活窗口 / Activate a window by hovering during a file drag**, on by default.
See [File-drag hover](#file-drag-hover-0421) and the [release notes](RELEASE_NOTES_v0.4.21.md).

**0.4.20** makes the switcher dark by default (深色风格), whatever the app theme is. Settings has
**切换窗口风格 / Switcher style** to make it follow the theme again.
See [Dark switcher](#dark-switcher-0420) and the [release notes](RELEASE_NOTES_v0.4.20.md).

**0.4.19** replaces the Codex-based Improve window with **提需求… / Submit a request…**:
the request becomes a GitHub issue in kurlez/AltPane that the maintainer's automation implements and releases.
AltPane now also checks GitHub for a newer release and installs it after a SHA256 check.
See [Requests and updates](#requests-and-updates-0419) and the [release notes](RELEASE_NOTES_v0.4.19.md).

- Low-level keyboard hook overrides Alt+Tab and Alt+Shift+Tab. By default, releasing the trigger key leaves the switcher open (sticky mode). Enter or a click activates the selected window. Esc, or a click outside the switcher, cancels and restores the previous foreground window. Classic release-to-switch is a setting.
- The hotkey is configurable. Win+Tab opens AltPane as well, unless that setting is turned off. A settings file written by 0.1.0 stored Win+Tab as off because that was the old implicit default. Loading that file turns Win+Tab capture, sticky mode, and the other 0.2 defaults on, and keeps the hotkey, theme, exclusions, and startup choice. A file that already contains `stickySwitcher` keeps an explicit off. The schema version is then stamped as 9. Schema 9 adds file-dialog quick jump (on by default, Ctrl+G, panel on the bottom edge). Settings shows whether Win+Tab is on or off. `showPreview`, `previewMinimized`, and `showOtherMonitorHints` from older files are ignored and left out of the next save. A file that was still on the old default, initial letter or stable grouped, moves to Focus time. An explicit Recent, app name, CPU, or memory choice stays. App name is still in the sort list, and choosing it again keeps it.
- The switcher lists visible top-level windows in Z-order, with icon, title, and process name. Tool windows, cloaked UWP ghosts, owned popups, and a small shell-class denylist are filtered out. ApplicationFrameHost windows use the hosted CoreWindow for the real process name, icon, and “end task” target.
- Type-to-search filters by window title or process name (substring, acronym, and pinyin). After the trigger key is released, the search box takes keyboard focus, so an IME can compose without Ctrl+F. Esc clears the search box when it has text and leaves the caret there; a second Esc, or Esc on an empty box, cancels. While a Chinese IME has a real composition string, the first Esc goes to the IME and does not clear the query or close the switcher. An IME that is only focused, or a key marked ImeProcessed with an empty composition, does not count. This is the same while Alt is held, after release in sticky mode, and in a Win+Tab session. The hook takes that Esc itself, so clearing and closing do not depend on the switcher being the foreground window. Every Esc while the switcher is open or still visible is written to `%APPDATA%\AltPane\altpane.log` at INFO. An IME candidate window does not count as a click outside. If the window is still visible after the open flag was cleared, Esc still clears or closes.
- The same box also launches installed apps, in the style of Listary. Open windows stay first. A separate Launch section lists matching Start Menu shortcuts, Microsoft Store apps, and desktop shortcuts (PATH executables are optional and off by default). `vsc` matches Visual Studio Code; `wx` or `weixin` matches 微信. Enter launches the app and closes the switcher, or switches to it when a window is already open (shown with an Open badge). Ctrl+Enter runs it as administrator. The context menu can open the file location. The index is built in the background at startup, cached in `%APPDATA%\AltPane\apps.json`, and refreshed by a shortcut watcher plus a full scan every 30 minutes, so opening the switcher never waits on it. A folder that cannot be opened, including the hidden Chinese Start Menu junction `程序`, is skipped. That does not discard the rest of the Start Menu, the common Start Menu, desktop, PATH, or Store apps. After each full scan the log records how many entries came from the Start Menu, desktop, PATH, and Store. How often you launch or switch to an app is stored in `launches.json` and nudges ranking when match quality is close. An empty query lists windows only.
- If [Everything](https://www.voidtools.com/) is running, a query with no matching window also asks it for `exe`, `lnk`, `url`, and `appref-ms` files. Results are not written into `apps.json`. Start Menu and desktop names win over a raw executable with the same target. Installer, WinSxS, temp, and `node_modules` paths are skipped. Everything’s own query is a literal filename match, so `wx` will not find `微信.exe` there; the built-in index still matches pinyin. If Everything is missing or stopped, the built-in index is used and the log records that once. The Launch heading then notes that Everything is not running. Settings can start it, change the extensions, and add folders to skip. Typing is debounced and a hung Everything is abandoned after a short timeout.
- While the switcher is open it shows machine CPU and memory, and each task’s CPU and working set. The row order is fixed when the switcher opens, and every monitor shows that same order. The default is Focus time (按使用时长). The first row is the most recent window you switched to yourself, other than the one in front, so Alt+Tab and then Enter — or a quick tap, when that setting is on — returns to it. Alt+Shift+Tab selects the last row. The opening key does not advance again, because that first row is already the previous window. The window that was in front stays in the list. A foreground change counts only when a key or click landed within about half a second before it, or when AltPane itself activated the window, and only after that window stays in front for at least a second. A VPN or tray popup that grabs the foreground and is dismissed does not become the previous window and does not earn focus time. Decayed focus minutes, with a 7-day half-life, are stored in `%APPDATA%\AltPane\usage.json`. Apps at or above the threshold (10 minutes by default; Settings offers 1, 5, 10, and 30) and pinned apps form the main list, ordered by that recent-use history. A pin keeps an app in the main list; it does not jump ahead of a window you used more recently. Apps below the threshold, apps you demote, and a built-in list of VPN and tray tools (飞连 / CorpLink, Clash, v2rayN, OpenVPN, GlobalProtect, Cisco AnyConnect, and a few similar names) stay under a Rarely used separator, also in recent-use order, and never take the first row while a main-list window exists. An app drops out of the main list only after it falls below 80 percent of the threshold. For the first day, and whenever there is no usage yet, an app stays in the main list and the order follows Z-order, so the first launch does not push every window down. Ctrl+Shift+P pins the selected app, Ctrl+Shift+B demotes it, and Ctrl+Shift+U restores the default. The same commands are on the row menu, and both lists are editable in Settings. The order is fixed when the switcher opens. An explicit pin or demote applies immediately. Search still finds every window, including demoted ones. Recent, app name, CPU, and memory are still in the sort control. A settings file on the old default, initial letter or stable grouped, moves to Focus time. An explicit Recent, app name, CPU, or memory choice is kept. Schema 7 adds `pinnedApps`, `demotedApps`, and `focusThresholdMinutes`. Schema 8 adds the frequent-apps sidebar (`showFrequentSidebar`, `frequentSidebarCount`, `sidebarPinnedApps`, `sidebarHiddenApps`). Each row shows an index taken from the application name: Chrome is c, and 微信 is wx. The first window of an application keeps that code and the next windows add 2, 3, and so on. Typing the code selects that first window. A shared prefix between different applications still grows by one more letter. The index stays until the next time the switcher opens. Arrow keys, Tab, and the wheel stop at the first and last row. Later samples update the numbers and the heat bar in place and do not reorder, rebuild, or move the selection. The list is sorted again only when you change the sort, and the selected window stays selected. A window that closes is removed where it was, and the selection moves to the neighbor. A window that opens while the switcher is visible waits until the next time you open it, so it is never inserted in the middle. Search hides non-matching rows and keeps the remaining ones in that same order; clearing the search puts the hidden rows back. Helper processes are rolled into the window that owns them (browsers, and UWP apps hosted by ApplicationFrameHost). Heavy tasks get a warm or hot bar. Sort by focus time, recent use, application name, CPU, or memory. Sampling runs on a background thread only while the switcher is visible.
- Keyboard and mouse navigation, plus close, end task on each row, minimize, maximize, and restore. Space activates the selected window, including one that is minimized. Nothing is moved off-screen for a preview.
- The same switcher is shown on every monitor at once, per-monitor DPI aware (v2). One list, one selection, one search box, and the same index badges and load numbers. Typing or moving the selection on any monitor updates the others. The keyboard starts on the monitor under the cursor, or the monitor of the active window. A click on a row in any copy activates that row.
- With more than one monitor, each row’s badge is relative to the monitor that copy is on. A window already on that monitor reads “This screen” (当前屏幕). Otherwise the badge is that window’s display number. The number is the Windows `\\.\DISPLAYn` index from `EnumDisplayMonitors` when those indexes are unique, and left-to-right then top-to-bottom otherwise. The same numbering is used on every copy. A window that spans displays uses the one with the largest overlap. A minimized window uses its restore position. The color follows the window’s display. Ctrl+Shift+D, or the This display button, lists only the windows on the copy that has the keyboard. One monitor, or the setting, hides the badges.
- Choosing a window moves it onto the monitor you used: the copy you clicked, or the monitor under the mouse when you press Enter. Position and size are scaled to the target work area, so a DPI change is not applied twice. A maximized window stays maximized. A minimized window restores there, or maximizes if it was maximized before it was minimized. A window snapped to an edge is snapped the same way on the target. Shift+Enter, or the context menu “Switch without moving”, leaves it where it is. “Move to this display” moves it even when the setting is off. A window AltPane cannot move (elevated, or exclusive fullscreen) is still activated. An app launched from search is moved onto that monitor if its window appears within a few seconds.
- System tray menu: open the switcher, Settings, pause/resume the override, start with Windows, exit. A second launch asks the running instance to open Settings.
- Settings are stored as JSON in `%APPDATA%\AltPane\settings.json`. A corrupt file is copied to `settings.json.bak` and defaults are loaded.
- Pausing, exiting, or an unhandled exception removes the hook. If the process is killed, Windows drops the hook as well, so the native switcher works again.
- Switcher windows are created at startup, one per monitor, and kept hidden. A background hook keeps the window list up to date, so opening paints that list instead of constructing a new window or walking every process. Icons are cached per executable. Each open writes one INFO line to `%APPDATA%\AltPane\altpane.log`: hotkey→visible milliseconds, enumeration milliseconds, and the row count. The working set is logged at startup and every 30 minutes.

## Resource use (0.4.23)

What runs while the switcher is hidden:

- `AltPane.Windows` (one thread): three WinEvent hooks (foreground, create/destroy/show/hide,
  name change; AltPane's own windows skipped). It sleeps until a WinEvent, a wake from another
  thread, or its next deadline: a one-second foreground dwell, the 15-second safety scan, or a
  usage save (at most every 5 seconds, and only when something changed).
- `AltPane.FileIndex` (one low-priority thread, only while the built-in index is on): waits on
  file-system watchers. Incremental changes update memory at once and the snapshot file after
  2 quiet minutes. It rechecks once a minute whether Everything is running only while it is.
- The UI thread: the low-level keyboard hook and the file-dialog WinEvent hooks.
- Thread-pool timers: app rescan every 30 minutes (skipped republish when unchanged), Bluetooth
  check every 3 minutes (when on), update check every 6 hours, working-set log every 30 minutes,
  and a memory trim 60 seconds after the switcher hides (it also drops the hidden rows).
- Nothing animates or samples CPU while the switcher is hidden; the CPU/memory sampler runs only
  while it is open.

## Bluetooth devices (0.4.22)

Right-click the tray icon, then **蓝牙设备 / Bluetooth devices**. The submenu lists paired
classic Bluetooth devices (headphones, earbuds, speakers, keyboards, mice), read each time it
opens. Order: pinned (📌) first, then connected (checked), then the devices you connect most
often (each connect counts, with a 14-day half-life, plus a recency bonus), then the time
Windows last used the device. The top eight are shown; the rest are under **更多设备 / More
devices**. Each row has an icon for the device class, ` · 已连接` when connected, and
` · 电量 80%` when Windows reports a battery level. Click a row (or select it and press
Enter) to toggle it; a tray notification reports the result. **管理 / Manage** has 置顶 (pin)
and 隐藏 (hide) for each device, and **打开 Windows 蓝牙设置** opens Windows Settings.

How it connects, without administrator rights (each attempt is written to `altpane.log`):

- Audio devices (headphones, earbuds, speakers): the Bluetooth audio driver's one-shot
  `KSPROPSETID_BtAudio` properties (`ONESHOT_RECONNECT`, `ONESHOT_DISCONNECT`) on the device's
  kernel-streaming audio filters, the same request the Windows sound flyout sends. If the state
  does not change within about 6 seconds, connect falls back to `BluetoothSetServiceState`
  (enable) on the audio services, and disconnect falls back to `IOCTL_BTH_DISCONNECT_DEVICE`
  on the radio.
- Other classic devices (keyboards, mice): connect asks `BluetoothSetServiceState` to enable
  the HID service; most keyboards and mice reconnect by themselves when woken, so press a key
  or move the mouse. Disconnect uses `IOCTL_BTH_DISCONNECT_DEVICE`.
- Nothing is ever unpaired, and no service is ever disabled.

Usage, pins and hides are stored in `%APPDATA%\AltPane\bluetooth.json`. AltPane also checks
every three minutes which devices are connected, so devices you connect elsewhere move up too.
Settings schema 13 adds `bluetoothQuickConnect` (on when missing; an explicit off is kept).

Limits: Bluetooth Low Energy-only devices (many newer mice, keyboards and some earbuds' LE
side) are not listed, because the classic Win32 API does not return them; use Windows
Settings for those. A mouse or keyboard that is asleep or off cannot be connected from the PC,
and one that is disconnected may reconnect by itself when you use it.

## File-drag hover (0.4.21)

While an OLE file drag from Explorer or the desktop is in progress, Alt+Tab (and
the configured hotkey, and Win+Tab) still opens the switcher. A mouse button held
down is not a reason for the hook to ignore the chord. The switcher is shown
without becoming the foreground window and without focusing the search box, so
the drag is not cancelled. Hovering the dragged files over a window row, a
side-by-side pair, or a frequent-apps sidebar entry that already has a window,
for the dwell (700 ms by default), raises that window with the existing safe
activation path (`SWP_NOSIZE | SWP_NOMOVE`, restore only if minimized,
`AttachThreadInput` and the usual foreground workarounds), hides the switcher,
and leaves the drag in place so you can drop. The window is not moved. The
switcher reports `DragDropEffects.None` and never reads the data, so a release
over AltPane itself does not take the files. A progress fill is shown on the
hovered row during the dwell. Settings schema 12 adds `dragHoverActivate` (on
when missing) and `dragHoverDwellMilliseconds` (700 when missing, clamped to
300–2000). An explicit off or dwell is kept. A non-elevated Explorer still cannot
drop onto an elevated window, which is a Windows UIPI limit, not something
AltPane can lift. See [RELEASE_NOTES_v0.4.21.md](RELEASE_NOTES_v0.4.21.md).

## Dark switcher (0.4.20)

The switcher window, including its frequent-apps sidebar, search line, window list, selection highlight, action hint
and borders, uses the dark palette by default: a near-black background, light text, a blue selection band and a
light-blue edge. The Windows frame (dark mode, border and caption colors) follows the same choice. Settings, About and
the file-dialog bar keep following **主题 / Theme**. **切换窗口风格 / Switcher style** in Settings offers
**深色（默认） / Dark (default)** and **跟随主题 / Follow the theme**. Settings schema 11 adds `switcherStyle`; a file
without it gets the dark switcher, and an explicit `FollowTheme` is kept.

## Requests and updates (0.4.19)

**提需求… / Submit a request…** (tray menu) opens a small window with a title, a description and **提交**.
Submitting runs the GitHub CLI directly, without a shell, each argument passed separately:

```
gh label create altpane-request --repo kurlez/AltPane --force      (failure ignored)
gh issue create --repo kurlez/AltPane --title <title> --body-file <temp file> --label altpane-request --assignee @me
```

The body is the description plus a footer with the AltPane version and the OS version. It is written to a temporary
file, which is deleted afterwards. The new issue's link is shown with **打开**. The window explains in Chinese when gh is
not installed (`winget install GitHub.cli`), not signed in (`gh auth login`), or the account lacks permission.
Assigned issues are picked up by the maintainer's automation, which implements the change and publishes a release.

**Updates.** About 30 seconds after startup and every six hours, AltPane reads
`https://api.github.com/repos/kurlez/AltPane/releases/latest`. When that release is newer it asks
「发现新版本 X，是否安装？」 (an automatic check asks once per version per session; **检查更新** in the tray always asks
and also reports "already up to date"). On yes it downloads `AltPane-X-win-x64.zip` and its `.sha256`, refuses to
install if the checksum is missing or different, extracts `AltPane.exe`, and starts a hidden PowerShell script. The script
waits for AltPane to exit, keeps the old file as `AltPane.exe.old`, copies the new one in and starts it. If the folder
needs administrator rights the old file stays, the reason goes to `%TEMP%\altpane-update-error.txt`, and the next start
shows it in a tray notification.

0.4.18's Codex agent, private clone, `improve/*` branches and branch-build installs are gone. Its settings keys
(`improvementsRemote`, `improvementsBaseBranch`, `codexExecutable`, `improvementsFullAccess`) are ignored when read and
left out of the next save.

## File-dialog jump safety, window size, and memory (0.4.15)

Clicking a folder in a legacy Open dialog no longer reads an `IShellBrowser` pointer from the other process. That read was an access violation and took the whole app down, because `AccessViolationException` cannot be caught. Jumps now use only the filename box (a trailing `\`, then the default button) and the address bar. Common-item Save and Open dialogs use the same order. Each attempt is written to `altpane.log` before the call returns, with the window class, the dialog kind, the method, the path, and why it failed. Unhandled managed exceptions are logged there too.

Switching to a window no longer calls `ShowWindow(SW_SHOW)` on one that is already visible, and no longer uses `SwitchToThisWindow(true)`, both of which can unsnap or unmaximize onto a tiny restore rectangle. Only a minimized window is restored. Z-order changes pass `SWP_NOSIZE` and `SWP_NOMOVE` and run in the target window's DPI context. If the rectangle still changes, it is put back, and the before/after rectangle is logged. A cross-monitor move that would shrink a large window to a stamp is skipped.

The process asks the workstation GC to return memory (`ConserveMemory` 9, concurrent GC off). After the switcher hides, the row visuals are released and the working set is trimmed. The icon cache is smaller. On the PC that reported 211 MB working set and 187 MB private after seven minutes, the idle private size should be well under that; this environment cannot measure a Windows process. See [RELEASE_NOTES_v0.4.15.md](RELEASE_NOTES_v0.4.15.md).

## File-dialog jump (0.4.14)

Choosing a folder in the quick-jump bar now changes the Open or Save dialog. Enter, a click on a row, and the 跳转 button on the right of the search line all jump to the highlighted folder, or the first match, or a typed full path. The list stays open until that jump has been sent, so a click cannot dismiss it first. The dialog was tried in order: the shell folder view, then the filename box plus Enter (a Save dialog still gets its filename back), then the address bar. 0.4.15 removed the shell-view step after it crashed the process. A path that is not a real folder is left alone. Every attempt is written to `altpane.log` with the dialog class, the method, the path, and whether it worked. See [RELEASE_NOTES_v0.4.14.md](RELEASE_NOTES_v0.4.14.md).

## Compact file-dialog bar (0.4.13)

The folder jump on an Open or Save dialog is a slim one-line search bar on the dialog's bottom edge, about the height of a text box and narrow enough to stay out of the way. It sits at the bottom-left by default, or the bottom-right when that option is chosen, just outside the dialog so it does not cover the filename or the buttons. The folder list stays hidden until Ctrl+G or a click, then opens upward. Esc, a successful jump, or returning focus to the dialog closes the list again. Up, Down, Enter, pinyin, and multi-word search are unchanged, and a Save dialog still keeps the filename that was already typed. The same three settings remain: on/off, hotkey, and position (now the two bottom corners). See [RELEASE_NOTES_v0.4.13.md](RELEASE_NOTES_v0.4.13.md).

## Side-by-side raise (0.4.12)

Choosing a combined row brings **both** windows above the other windows on that monitor. 0.4.11 only raised the one that received focus: after the switcher hid, Windows ignored `SetWindowPos(HWND_TOP)` for the other process, so the partner stayed buried. 0.4.12 attaches to the foreground thread, places the partner directly under the focused window, and if it is still covered lifts both with a temporary topmost band (then clears it, so neither window is left always-on-top). Positions and sizes are not changed. A second check runs after the switcher has finished hiding. Each attempt is written to `altpane.log` with both window titles, handles, and the z-order that was actually in front. See [RELEASE_NOTES_v0.4.12.md](RELEASE_NOTES_v0.4.12.md).

## Side-by-side windows (0.4.11)

When two visible windows on the same monitor share an edge and together fill the work area — snapped left and right, or top and bottom, including a manual tile that is only roughly aligned — the switcher adds one extra row for both of them. Each window stays in the list as its own row. The combined row shows both icons and a title such as Chrome ｜ VS Code. It takes a number, so Ctrl+number selects it, and it shows 当前屏幕 or the monitor number like any other row. Search, including pinyin, matches either window. It is ordered by the more recently used of the two, and it does not replace the previous window on the first row.

Choosing it brings both windows forward without moving or resizing them, and leaves focus on the one you used more recently. Minimized, cloaked, hidden, overlapping, and tiny windows are ignored. The rectangles come from `DWMWA_EXTENDED_FRAME_BOUNDS`, so the invisible DWM border is not treated as a gap, and the slack scales with the work area. Three or more tiles become one extra row per shared edge (neighbors in a three-column snap, or the four edges of a 2×2 grid), not a single row of every window. Settings has 并排窗口作为额外的一组切换, on by default. Schema 10. See [RELEASE_NOTES_v0.4.11.md](RELEASE_NOTES_v0.4.11.md).

## File dialog quick jump (0.4.10)

When a standard Open or Save As dialog is the foreground window, AltPane shows a small panel on its bottom edge (or the right edge). The panel does not take focus. It lists folders open in File Explorer, then recent folders (folders AltPane has jumped to, plus directory targets from the Windows Recent folder). Ctrl+G, or the hotkey chosen in Settings, focuses the search box. Typing filters with substring, AND, and pinyin initials, asking Everything for `folder:` and otherwise the built-in index. Up and Down select, Enter or a click navigates the dialog to that folder, and Esc returns focus to the dialog. Save dialogs keep the filename that was already typed. The panel follows the dialog, including per-monitor DPI, and hides when the dialog closes or loses the foreground. Nothing is enumerated until a dialog is actually showing. Settings schema 9. See [RELEASE_NOTES_v0.4.10.md](RELEASE_NOTES_v0.4.10.md).

## Shell icons (0.4.9)

File rows from Everything or the built-in index show the real shell icon for that file, not a letter tile. Ordinary types share an icon per extension. `.exe`, `.lnk`, `.ico`, and `.url` keep their own. Icons load on a background thread and fill in after the list is on screen. Window rows, the frequent-apps sidebar, and the Win-key app list use the same loader: the window's own big icon, then the executable at the monitor's DPI (at least 32 pixels times the scale, jumbo image list when needed), then the shortcut. Packaged and ApplicationFrameHost windows resolve the real app through its AUMID (`shell:AppsFolder` or the manifest's Square44x44Logo). Chrome, Edge, and other shared hosts prefer the window icon or the relaunch icon. A changed executable path drops the cached icon. The cache is bounded. See [RELEASE_NOTES_v0.4.9.md](RELEASE_NOTES_v0.4.9.md).

## Frequent apps sidebar (0.4.8)

Every switcher, on every monitor, has a narrow column on the left listing the apps you have actually used. Rank is real foreground time over a rolling 7 days, computed in the background so opening stays as fast as before. Icons are cached ahead of time. Demoted apps, the built-in VPN and tray list, AltPane itself, and windows that grab the foreground on their own are excluded. Each item shows an icon, a short name, and a dot when a window is open. A click, or F1–F8 (Alt+F1–F8 while Alt is held), activates that app's most recent window, or launches the exe or shortcut stored with the stats. Right-click can pin, unpin, or hide an item. Pins stay first, in the order you set. The column stays in that order while the switcher is open. Arrow keys still move only the main list, and a resting pointer does not highlight a row during keyboard navigation. Ctrl+1–0 and the Ctrl+Enter / Ctrl+Shift+Enter / Ctrl+C shortcuts are unchanged. Settings schema 8 adds 显示常用应用侧栏 (on by default), the item count (6, 7, or 8), and the pin and hide lists. See [RELEASE_NOTES_v0.4.8.md](RELEASE_NOTES_v0.4.8.md).

## Search encoding, transport, and the file index (0.4.7)

Chinese paths from Everything's HTTP JSON stay Chinese on the secondary line. The body is decoded as UTF-8 (or an explicit Unicode charset), and the search is percent-encoded as UTF-8. IPC uses the Unicode query and list only. A transport counts as connected only after a reply message arrives, so the tray window's empty `WM_COPYDATA` no longer hides a working `http:8080`. The built-in index does not walk the disk while Everything is reachable. Its watcher ignores AltPane's own files and AppData, applies single-path updates, and waits at least five minutes after a buffer overflow before a full rescan. File rows show the row number only. See [RELEASE_NOTES_v0.4.7.md](RELEASE_NOTES_v0.4.7.md).

## Built-in file index and Win key (0.4.6)

File search still asks Everything first (IPC, then the tray and main windows, then the local HTTP server). When Everything is not running or does not answer, AltPane searches a built-in index instead. That index is on by default and does not need administrator rights. A background thread at low priority scans `%USERPROFILE%`, skipping hidden and system directories, `AppData`, and the same agent folders as Everything (`.gemini`, `.claude`, `.cursor`, `node_modules`, and the rest). Desktop, Documents, Downloads, Pictures, Videos, Music, OneDrive, and the Start Menu folders are included when they sit outside that walk. Settings can add more folders. The exclusion list is the one already used for Everything. File names and a parent-directory table are kept in memory, and a snapshot is stored in `%LOCALAPPDATA%\AltPane\file-index.bin` so the next start can search before the scan finishes. `FileSystemWatcher` applies changes after a short debounce, and a full rescan runs if the watcher buffer overflows. Search is a case-insensitive substring, AND across words, plus pinyin initials. Document types and the `f ` / `file:` prefix are unchanged. The file group is labeled 内置索引 or Everything. Each scan logs its duration, entry count, and memory at INFO.

A second setting, off by default, is 单按 Win 键打开 AltPane. A Win press and release with no other key in between opens an app list (Start Menu shortcuts and Store apps, with icons) instead of the Start menu. The Win key-up is swallowed and an unassigned key (VK_E8) is injected so Windows does not open Start. Win+E, Win+R, Win+D, Win+Shift+S, and the other Win shortcuts are unchanged. Type to filter by name or pinyin initials. Enter launches. Ctrl+Shift+Enter runs as administrator. Esc closes. Alt+Tab is unchanged. See [RELEASE_NOTES_v0.4.6.md](RELEASE_NOTES_v0.4.6.md).

## File search (0.4.5)

Typing in the switcher asks a running [Everything](https://www.voidtools.com/) 1.4 instance for documents. The default types are doc, docx, xls, xlsx, ppt, pptx, pdf, txt, md, csv, rtf, odt, ods, odp, wps, et, dps, ofd, and epub. `f ` or `file:` searches every type. Results sit in their own group, at most 20, sorted by Everything's run count.

AltPane sends the documented `WM_COPYDATA` query to `EVERYTHING_IPC_WNDCLASS`. On some 1.4 installs that class does not exist (not even as a message-only window) while the tray class `EVERYTHING_TASKBAR_NOTIFICATION` does, and there is no `Everything64.dll` or `es.exe`. The same query is then sent to the tray window and, if Everything's main window is open, to `EVERYTHING`. A reply has to arrive before the timeout; an empty list counts, silence does not. If IPC never answers, AltPane queries Everything's HTTP server on localhost (`/?search=…&json=1&path_column=1&count=N`), port 80 by default and then 8080. Settings changes the port and can turn the 8080 retry off. The request runs on a background thread.

The switcher and Settings say which state it is: Everything is not running, Everything is running but IPC failed (enable **选项 → HTTP 服务器** in Everything), or connected over HTTP. The transport is logged at INFO (`file search N ms, rows N, transport http:80`).

File search always skips agent work directories with `!path:` terms, and drops any row that still comes back: `.gemini`, `.claude`, `.cursor`, `.codex`, `.copilot`, `.continue`, `.aider*`, `.ollama`, `.lmstudio`, `.windsurf`, `.codeium`, `.qwen`, `.kimi`, `.trae`, `.vscode\extensions`, and `node_modules`. Extra folders from Settings are added the same way. See [RELEASE_NOTES_v0.4.5.md](RELEASE_NOTES_v0.4.5.md).

To use the HTTP workaround in Everything: Tools → Options → HTTP Server → Enable HTTP server. Port 80 often needs an administrator. If it will not listen, set Everything's port to 8080. AltPane tries 8080 after 80, and the HTTP port in AltPane Settings can be 8080 directly.

## Keyboard shortcuts

| Action | Gesture |
| --- | --- |
| Jump in a file dialog | While an Open or Save dialog is in front, Ctrl+G (configurable) focuses AltPane's folder list. Enter or a click opens that folder. Esc returns to the dialog |
| Open and move to the previous window | Alt+Tab (or your hotkey). Win+Tab does this too, and is on by default |
| Open and move the other way | Alt+Shift+Tab, when Shift is not part of the hotkey. Win+Shift+Tab reverses a Win+Tab session |
| Win+Tab | Opens the switcher and leaves it open after both keys are released. Enter switches, Esc cancels. Tab or Win+Tab cycles. Task View does not open. A Windows key on its own still opens Start, unless Settings → 单按 Win 键打开 AltPane is on. Win+E, Win+D, and Win+Shift+S are unchanged |
| Every display | The full switcher is shown on every monitor at the same time. The list, selection, search, and load numbers stay in step. The keyboard starts on the display under the mouse, or the active window’s display |
| Window’s display | On each copy, a window already on that display is labeled This screen. Any other display is its Windows number. Ctrl+Shift+D shows only windows on the copy that has the keyboard |
| Activate the selection | Enter, or click a row on any monitor. Space does this when the search box is empty, including a minimized window. In classic mode (Settings), releasing the trigger modifier also activates |
| Launch an app | Type part of its name, move to the Launch row, and press Enter. If that app already has a window, Enter switches to it instead |
| Run as administrator | Ctrl+Shift+Enter on a Launch row, or the context menu. Store apps cannot be elevated. Cancelling the UAC prompt does not count as a launch |
| Open the app’s file location | Context menu on a Launch row |
| Keep the switcher open | Release the trigger modifier. This is the default. Alt+Tab while it is open keeps cycling |
| Cancel | Esc when the search box is empty, a second Esc after the first one cleared the query, or click outside every copy. While an IME is composing, Esc cancels the composition and nothing else |
| Clear search | Esc, when the search box has text. The previous window is selected again if it is still listed. Focus stays in the search box |
| Switch without moving | Shift+Enter, or the context menu. Plain Enter moves onto the copy you clicked, or the display under the mouse |
| Move the selection | Tab, Shift+Tab, Up, Down, Left, Home, End, Page Up, Page Down, and the mouse wheel. One wheel notch, or 120 of accumulated precision-touchpad delta, moves one row and stops on the first and last row. The selected row stays in view. Right opens the action menu when the search caret cannot move further. These work after the trigger key is released |
| Jump to a row | Ctrl+1 through Ctrl+9, and Ctrl+0 for the tenth visible row, activate that row and close the switcher. The number is shown beside the name index. This works while Alt is held and while the search box is focused |
| Frequent apps | F1 through F8, or Alt+F1 through Alt+F8 while Alt is held, activate the sidebar from top to bottom. A Win+Tab session that is still holding Win uses Win+F1 through Win+F8. The same keys are shown on the items and in the hint bar. These keys are not captured while the switcher is closed |
| Filter or find an app | Type, with or without holding the trigger. Backspace edits the query. Initials and pinyin match Chinese names (`wx`, `weixin`, and `yinyue` for 音乐). An empty box does not list the whole app catalog |
| Search with an IME | Release the trigger key. The search box is focused, so a Chinese IME can compose. Ctrl+F, or a click on the search box, does the same while the key is still held. Enter confirms |
| Close the window | Delete, the Close button, the context menu, or middle-click a row |
| End the task | Shift+Delete, the End task button on the row, or the context menu. When confirmation is on, press it again. Child processes are included when that setting is on |
| End the process tree | Context menu, even if the child-process setting is off |
| Minimize / maximize / restore | Ctrl+M, Ctrl+Shift+M, Ctrl+R, or the context menu |
| Pin the selected app | Ctrl+Shift+P, or the context menu. It stays in the main list and still follows recent use |
| Demote the selected app | Ctrl+Shift+B, or the context menu. It stays under Rarely used. Ctrl+Shift+U restores the default |
| Select under the pointer | Hover a row. After the keyboard or the wheel moves the selection, that highlight stays off until the input has been idle for about 600 ms and the cursor actually moves. A cursor already resting on a row when the switcher opens does not select it. Clicking still selects |
| Activate with the mouse | Click a row |

A very fast Alt+Tab, released before the window is drawn, leaves the switcher open in the default sticky mode. Settings has “Still switch on a very quick tap” for the old behavior: that tap activates the previous window without flashing the switcher. Classic mode (sticky off) always does that.

While the trigger is held, typed characters are read with `ToUnicode` and the Alt bits cleared. That path is for Latin letters, digits, and symbols (process names and English titles). Releasing the trigger focuses the real search box and passes keys through, including IME composition. Ctrl+F or a click on the search box does the same thing before the key is released. Press Enter to switch. The hook swallows the activation chord, and it does not swallow the keys the search box needs.

If the hotkey itself includes Shift, Shift does not reverse direction. Use the arrow keys.

## Run

Two win-x64 builds are published.

The smaller one is framework-dependent. Install the .NET 8 Desktop Runtime (x64) first, then run `AltPane.exe`. Download it from [dotnet.microsoft.com/download/dotnet/8.0](https://dotnet.microsoft.com/download/dotnet/8.0) (Desktop Runtime, Windows x64) or the direct installer: <https://aka.ms/dotnet/8.0/windowsdesktop-runtime-win-x64.exe>.

The self-contained build includes the runtime. Copy `AltPane.exe` to a Windows 10 or Windows 11 x64 machine and start it. No separate .NET install is required. The first launch unpacks native libraries and is slower than later launches.

Windows SmartScreen may warn because the executable is unsigned. Choose “More info”, then “Run anyway”, if you trust the binary you built.

AltPane starts in the notification area. The first launch shows a balloon. Right-click the icon for Settings, pause, startup, and exit. Left-click opens the switcher without stealing Alt+Tab (Enter confirms, Esc cancels).

A normal (non-admin) process cannot activate some elevated windows. Settings has **Restart as administrator**. The manifest stays `asInvoker`, so everyday use does not require elevation.

Startup registration writes the quoted path of the real executable to `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` under the value `AltPane`. A winget portable alias, or any other symlink used to start AltPane, is resolved with `File.ResolveLinkTarget` before that path is stored or used to restart as administrator.

Logs: `%APPDATA%\AltPane\altpane.log` (rotated to `altpane.log.old` around 1 MB). Startup records whether Win+Tab capture is on. Settings can also log each Win and Tab the hook sees. The tray menu has “Open log folder”.

The app index is `%APPDATA%\AltPane\apps.json`. Launch counts and last-used times are `%APPDATA%\AltPane\launches.json`. Decayed focus time for the default sort is `%APPDATA%\AltPane\usage.json`, rewritten a few seconds after it changes. Both are rewritten only after the background scan changes, so the first Alt+Tab after startup reads whatever is already in memory. Settings choose the sources (Start Menu, Store, Desktop, PATH) and an exclusion list. A name matches the display name, process name, or file name. A token that contains `\` or `/` hides every app under that folder. PATH indexing skips `Windows\System32`, `SysWOW64`, and `WinSxS`. Duplicate targets keep the Start Menu or Store name over a desktop shortcut.

## Build

Requires the .NET 8 SDK. On Windows:

```powershell
dotnet test tests/AltPane.Tests/AltPane.Tests.csproj -c Release
dotnet publish src/AltPane/AltPane.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true -o publish
```

`publish\AltPane.exe` is the self-contained app. `build.ps1` runs the same two commands.

Framework-dependent single file (requires the .NET 8 Desktop Runtime linked above):

```powershell
dotnet publish src/AltPane/AltPane.csproj -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o publish-fx
```

The WPF project sets `EnableWindowsTargeting`, so the same publish command also works on Linux when the Windows desktop targeting pack can be downloaded. The UI cannot be executed there.

## Layout

- `src/AltPane.Core` — net8.0 library with no UI: window-filter rules, search (including the embedded pinyin table), the installed-app catalog and shell-link parser, the hook gesture state machine, settings load/save, switcher session, localization tables, and native struct sizes.
- `src/AltPane` — WPF app (plus a WinForms tray icon): the low-level hook, window enumeration, one switcher window per monitor, and settings.
- `tests/AltPane.Tests` — xUnit tests for the core library.

The hook procedure only classifies the key and queues a small operation. Enumeration and UI work run on the dispatcher, so the hook stays inside Windows’ low-level hook timeout. The delegate is rooted for the lifetime of the service. Pause and exit call `UnhookWindowsHookEx`.

## Tests

```powershell
dotnet test tests/AltPane.Tests/AltPane.Tests.csproj -c Release
```

Covered without a Windows desktop session: the Bluetooth list (address parsing and matching in device paths, device kind from the Class of Device, ranking by pin, connection, decayed use and last use, hide, the usage file round trip and bad entries, connect counting on transitions, toggling with a fake radio including fallback to the next method, pending and failed outcomes, and settings schema 13); file-drag hover dwell timing and progress, file-format detection, whether the switcher takes the foreground or the keyboard while a mouse button is held, and settings schema 12 (defaults, migration of a v11 file, an explicit off and dwell, clamping); the compact file-dialog search bar (bottom-left, bottom-right, inside the corner when the screen has no room, and the list opening upward while the bar stays put), whether a side-by-side pair is still covered in z-order, side-by-side window pairing (halves, quarters, thirds, a half plus two quarters, gaps, invisible-border overlap, overlapping and tiny windows, minimized, cloaked, other monitors, and a tolerance that grows with the work area), plus search, pinyin, monitor filter, usage order, and schema 10; file-dialog classification (common item, legacy GetOpenFileName, and message boxes), folder MRU, substring/AND/pinyin folder matching, filename save/restore with a fake dialog, panel docking, and two-digit version ordering (0.4.10 after 0.4.9); the built-in file index (substring and pinyin search, document filter, `f ` prefix, directory exclusions, compact directory table, snapshot round-trip, root dedupe, watcher overflow) and the choice between Everything and that index; Everything file-search query text, built-in agent-folder exclusions, HTTP URL and JSON parsing, IPC reply parsing, and the transport fallback order (IPC class, tray window, main window, then HTTP 80 and 8080) with fakes; the Win-key state machine (a lone tap versus Win+E, Win+R, Win+Shift+S, and a key already held); inclusion rules (visibility, tool windows, cloak, owner, empty title, exclusion list, ApplicationFrameHost), search ranking, pinyin and acronym matching, app ranking against launch frequency, shell-link (`.lnk`) parsing, session movement across windows and launch rows, the list order staying put while CPU and memory numbers change, when a window is removed, and when a search filters and is cleared, hook interpretation (including sticky release, Win+Tab staying open, search mode, Ctrl+Enter, Shift+Enter, the two-step Esc state machine, and the activation chord), the Win-key suppression state machine, which display a window rect belongs to (largest overlap, minimized restore offset, GDI display numbers) and the relative “this screen” badge, moving a window rectangle onto another work area (scale, clamp, DPI, snap, maximized, minimized), Everything query text, noise filtering, and de-duplication, settings JSON round-trip, migration of a 0.1.0 file (including dropping the removed preview and other-monitor keys) and of stable grouped into focus time, focus-time thresholds with hysteresis, decay, the short tier staying last, corrupt-file recovery, symlink resolution for the executable path, kill-process policy, hotkey formatting, localization fallback, layout math, the opaque window-frame colors (no full-window glass margin), and the 40-byte `INPUT` layout.

Pinyin readings come from [mozillazg/pinyin-data](https://github.com/mozillazg/pinyin-data) (`pinyin.txt`, MIT). The compact table is `src/AltPane.Core/Search/pinyin.bin`. `ü` is stored as `v`, and a query may use `u` or `v` (`nu` and `nv` both match 女). Polyphonic characters keep their readings (乐 is `le` and `yue`).

Not covered here: the real hook, tray icon, per-monitor window placement, and activation. Those need a Windows machine. See the checklist below.

## Known limitations

- Win+Tab is taken by the low-level hook: Tab is not delivered, and an unassigned key (VK_E8) is injected while Win is still down so the later Win key-up does not open Start. Both Win keys are then released, so the Windows key is not left stuck. A low-level hook in a process that is not elevated does not see keystrokes while an elevated window is in front. Win+Tab then falls through to Task View until AltPane is restarted as administrator.
- Switching to an elevated window, or closing it, can fail with UIPI unless AltPane is running as administrator. The same rule applies to a file drop: a non-elevated Explorer cannot drop onto an elevated window, even after AltPane has raised it.
- A file drag cannot be dropped onto AltPane itself. The switcher refuses the drop (`DragDropEffects.None`) so the files are not consumed; after hover-activation, drop into the raised window.
- “Other virtual desktops” is approximate. The shell cloak bit and `IVirtualDesktopManager` are used when available. The application cloak bit (UWP ghost windows) is always hidden.
- Protected processes (`explorer`, `csrss`, `lsass`, `svchost`, `dwm`, and similar) and an unresolved ApplicationFrameHost window cannot be killed from the switcher. Ending an elevated process needs AltPane to be running as administrator; the switcher says so when access is denied. CPU percent needs two samples, so the first fraction of a second shows memory and then CPU. GPU and disk load are not shown. Per-task CPU is a share of the whole machine. Memory is the working set, with private bytes in the tooltip, summed across helper processes.
- The switcher keeps `AllowsTransparency` off. The window fill is opaque. Windows 11 rounds it with `DWMWA_WINDOW_CORNER_PREFERENCE`; Windows 10 keeps square corners. The outer edge is a 2px accent plus a 1px contrasting hairline, and DWM draws the shadow from a one-pixel frame extension. Mica and acrylic are not used, because a transparent client paints black when those effects are unavailable. `WM_NCACTIVATE` is handled so the borderless client does not paint black when a copy loses focus. Every copy hides together.
- The single-file executable is unsigned.
- Store apps are discovered through `shell:AppsFolder` on a background thread and that scan is best-effort. If it fails, Start Menu and desktop shortcuts are still indexed. A Store app is launched with `IApplicationActivationManager`, then `explorer.exe shell:AppsFolder\<aumid>` if that fails. Store apps have no “run as administrator” and no file location.
- Match quality outweighs habit when the gap is large: an exact name beats a heavily used loose match. Frequent use can lift a prefix above a never-used exact name. Pinyin covers the common readings in the embedded table, not every rare character.

## Manual test checklist

1. Start AltPane. Alt+Tab shows AltPane, not the Windows switcher. Release Alt: the switcher stays open, the search box has a caret, and Alt is not stuck and does not open a menu. Enter switches. Esc returns to the previous window. Clicking outside cancels. A quick tap also leaves the switcher open.
2. Hold Alt and press Tab / Shift+Tab. Arrows, Home, End, Page Up, and Page Down move the selection. After releasing Alt, the same keys still move it, and Alt+Tab cycles again. Turn off “Keep the switcher open…” and confirm releasing Alt switches immediately.
3. Type a process name while holding Alt and confirm the list filters. Release Alt and enter Chinese with an IME, then confirm with Enter. Ctrl+F still focuses search while Alt is held. Type `vsc` (or another installed app’s initials) and confirm a Launch row appears under the windows without a delay on open. Enter starts it and closes the switcher. If that app is already open, the row says so and Enter switches to it. Ctrl+Enter shows a UAC prompt for a normal shortcut and does nothing harmful if you cancel. The context menu opens the shortcut’s folder. `wx` or `weixin` finds 微信 when that shortcut is installed. Uncheck a source or add an exclusion in Settings and confirm the row disappears. Turn off “Suggest installed apps” and confirm only windows remain.
4. Delete sends close. Shift+Delete ends a normal task; with confirmation on, the second press ends it, including child processes when that setting is on. Explorer is refused. An elevated process reports access denied. Minimize, maximize, restore, right-click, and middle-click match their labels. CPU and memory numbers update while the switcher stays open. The rows do not jump.
5. Hover and the wheel change the selection without fighting the keyboard. The same selection moves on every monitor. There is no thumbnail.
6. Pause, then exit. Native Alt+Tab works in both cases. Kill `AltPane.exe` from Task Manager and confirm native Alt+Tab still works.
7. Change hotkey, theme, language, size, placement, and exclusions. Restart and confirm `%APPDATA%\AltPane\settings.json` was applied. An older file that still has `showPreview` or `showOtherMonitorHints` loads, and the next save omits those keys. Toggle start with Windows and check the HKCU Run key.
8. Launch a second copy and confirm it focuses Settings on the first instance.
9. With two monitors at different DPI, open the switcher. A sharp copy appears on both. The keyboard is on the monitor under the cursor. Typing in either search box filters both.
10. Win+Tab opens AltPane, not Task View, and releasing Win does not open Start or leave Win stuck. The switcher stays open; Tab cycles; Win+Shift+Tab reverses; Enter switches; Esc cancels. A Windows key alone still opens Start. Win+E, Win+D, and Win+Shift+S still work. Turn the setting off and confirm Task View is back. With an elevated window in front, such as Task Manager, Win+Tab reaches AltPane only after Restart as administrator.
11. In light and dark themes, at 100%, 125%, 150%, and 200% scaling, each copy has a solid fill and a crisp accent edge that stays readable on a light or dark desktop. Windows 11 corners are rounded; Windows 10 corners are square. There is no black band in the corners or along the frame, and the shadow is soft. Clicking the desktop or another window closes every copy and does not leave that window black.
12. With two or more monitors, opening the switcher by Alt+Tab or Win+Tab shows the full list on every monitor. Moving the selection or typing on one updates the others. Esc, Enter, Shift+Enter, end task, and a click outside behave the same no matter which copy is focused. Clicking a row on a copy activates that row and, when move is on, sends the window to that copy’s monitor. Unplug a monitor while it is open and that copy disappears. One monitor shows a single copy.
13. With two or more monitors, a window on the same monitor as that copy is labeled 当前屏幕 / This screen. A window on another monitor shows that monitor’s Windows number (1, 2, 3…). The number’s color follows the window’s display. A window dragged across the boundary is listed on the display that contains more of it. A minimized window is listed where it will restore. Ctrl+Shift+D, and the This display button, hide windows on the other displays; press it again to show them all. One monitor, or the setting turned off, hides the badges.
14. If `%APPDATA%\AltPane\settings.json` was written by 0.1.0, the first launch turns Win+Tab on and rewrites the file at schema 8. The hotkey, theme, and exclusions stay as they were. Settings says “Win+Tab: on”. A 0.2 file in which Win+Tab was turned off on purpose stays off. Preview and other-monitor reminder keys are not written back. A file that was on the initial-letter sort, or on stable grouped, moves to Focus time. Recent, app name, CPU, and memory stay as they were. The log line at startup records the effective value.
15. With text in the search box, Esc clears it and restores the window that was selected before typing, and the caret stays in the box. A second Esc closes the switcher. An empty box closes on the first Esc. This works while Alt is held, after release, and after Win+Tab, including when the switcher is not the foreground window. During a Chinese IME composition that has a composition string, the first Esc cancels the composition only. `%APPDATA%\AltPane\altpane.log` records each of those Esc decisions at INFO. A row’s index comes from the application name (Chrome is c, 微信 is wx), and typing it selects that row.
16. Put a normal window on the other monitor. Open the switcher and press Enter with the mouse on this monitor. The window moves here, keeping a similar size, and becomes active. Clicking that row on the other copy moves it there instead. A maximized window stays maximized. A minimized window restores on the target. Shift+Enter switches without moving. The context menu items do the same, including forcing a move when the setting is off. An elevated window that cannot be moved still activates if AltPane is allowed to. Launch an app from search and, if it opens on another monitor within a few seconds, it moves to the monitor you used.
17. With Everything running, a query that matches no window pre-selects the top program and Enter launches it. Matching windows stay above launch rows. Installer and WinSxS paths do not appear. Stop Everything and confirm the built-in index still works. Settings offers to start it when it is installed, and links to voidtools.com when it is not. Typing does not freeze.
18. Install from the winget portable package, or start AltPane through a symlink, and turn on start with Windows. The Run key value is the real `AltPane.exe`, not the alias.
19. Snap two windows to the left and right of the same monitor, or to the top and bottom. Open the switcher. An extra row shows both icons and a title such as Chrome ｜ VS Code, and each window is still listed on its own. That row has a number, says 当前屏幕 when you are on its monitor, and typing either name or its pinyin initials filters to it. Enter brings both forward without moving them, and focus stays on the one you used more recently. A minimized window, a window on another monitor, and two overlapping windows do not get a combined row. Three columns produce a combined row for each adjacent pair, not one row for all three. Turn off 并排窗口作为额外的一组切换 and the extra rows disappear. An older settings file turns the toggle on and is saved at schema 10.
20. Open the switcher sorted by CPU or memory and leave it open. The header CPU and memory keep changing, and each row’s numbers and heat bar change, but the row order and the selection stay where they were. Changing the sort button reorders once and keeps the same window selected. Closing a window removes that row and selects its neighbor. Typing a search hides rows without shuffling the ones that remain; clearing the search brings the same order back. A window that opens while the switcher is visible does not appear in the middle of the list. With the default Focus time order, the first row is the previous window you switched to yourself, and Enter returns to it. Windows you have used long enough follow recent use. Rarely used windows, and a VPN such as 飞连 that took the foreground on its own, stay under 不常用 and are not the first row. Further windows of one application share its index plus 2, 3, and typing the index selects the first of that application. Alt+Shift+Tab selects the last row. The same order is on every monitor. Right-click a row, or press Ctrl+Shift+B, and that app moves under 不常用. Ctrl+Shift+P puts it back in the main list. Ctrl+Shift+U clears the override.
21. Drag a file from Explorer, press Alt+Tab without releasing the mouse, and confirm the switcher opens and the drag cursor stays. Hover the file over a window row (and a side-by-side row, and a frequent app that already has a window) until the progress fill completes; that window is raised, the switcher hides, and dropping the file into it works. Releasing over AltPane itself does not take the file. Turn off 拖动悬停激活窗口 and hovering no longer activates. An elevated Notepad (or similar) still cannot receive a drop from a normal Explorer.
22. Right-click the tray icon and open 蓝牙设备. Paired headphones (for example WH-1000XM5), earbuds, a keyboard and a mouse are listed with icons, connected ones checked and first. Click a disconnected headset: it connects within a few seconds and a notification says so; click it again to disconnect. Battery shows for devices that report it. Pin and hide under 管理 change the order and the list. altpane.log has one `Bluetooth:` line per attempt. Turn off 蓝牙设备快捷连接 and the submenu disappears.
23. Open several Explorer folders. In both Open and Save As, press Ctrl+G, type and clear a query, then use the arrow keys while folders are loading. Confirm the selected folder stays selected as results arrive. Save As should keep the original filename after a jump.
24. With a slow or disconnected network folder in Recent, open Ctrl+G and immediately press Esc or switch dialogs. Alt+Tab should still respond. Late results must never reopen the panel, change another dialog or overwrite a newer query.
25. With windows on two virtual desktops and “Include windows on other virtual desktops” off, restart Windows Explorer from Task Manager. After Explorer returns, open and close folder windows on both desktops. Verify the switcher follows the current desktop and Ctrl+G lists the newly opened folders.
26. With “Move the chosen window onto the display you used” on, launch an app from the second display. Confirm a fast-launching app moves to that display and an existing window stays put. Cancel a file drag and check that the hovered window stays in the background after the dwell interval.

## 中文说明

AltPane 是一个 Windows 桌面窗口切换器。运行期间它会用低级键盘钩子接管 Alt+Tab（以及 Alt+Shift+Tab），系统自带的切换界面不会出现。Win+Tab 默认也会打开 AltPane，而不是任务视图；松开 Win 不会弹出开始菜单，也不会让 Windows 键卡住。单独按 Windows 键仍打开开始菜单（除非在设置里打开「单按 Win 键打开 AltPane」），Win+E、Win+D、Win+Shift+S 保持原样。默认松开触发键后切换器保持打开，Enter 或单击才切换到所选窗口，Esc 或点击外部取消。设置里可以改回松开即切换，也可以关闭 Win+Tab 接管。当前窗口以管理员身份运行时，需要同样以管理员身份启动 AltPane，钩子才能看到这个组合键。接了多台显示器时，每一台上都会同时出现完整的切换窗口，列表、选中项、搜索和负载数字是同一份。窗口就在这一台上时，标记为“当前屏幕”；否则显示那台显示器的序号，与 Windows 设置里的 1、2、3… 一致（`\\.\DISPLAYn` 编号唯一时，否则从左到右）。键盘落在鼠标所在的屏幕，或当前窗口所在的屏幕。在任意一份上单击一行都会激活它，并把窗口移到那一台（用键盘按 Enter 时移到鼠标所在的屏幕）。只有一台显示器时不显示屏幕标记。Ctrl+Shift+D 或“本显示器”按钮只列出当前拥有键盘的那一台上的窗口。

界面默认跟随系统语言：中文系统使用简体中文，也可在设置里改为 English。设置保存在 `%APPDATA%\AltPane\settings.json`。托盘图标可以打开切换器、设置、暂停接管、开机启动和退出。程序崩溃、暂停或结束后会卸下钩子，原生 Alt+Tab 恢复可用。

启动时就会为每台显示器建好切换窗口并保持隐藏，窗口列表由后台钩子增量维护。按下 Alt+Tab 后直接显示这份列表，而不是新建窗口或在打开时遍历每个进程。图标按可执行文件缓存。每次真正打开都会用一行 INFO 记下从热键到窗口可见的毫秒、枚举毫秒和行数。工作集在启动时和之后每 30 分钟各记一行，日志在 `%APPDATA%\AltPane\altpane.log`。

按住 Alt 时直接打字适合英文和进程名。松开 Alt 后搜索框会获得焦点，可以直接用中文输入法，再按 Enter 确认；按住时仍可用 Ctrl+F。搜索框里有文字时，Esc 先清空搜索并回到清空前选中的窗口，光标仍留在搜索框；再按一次 Esc，或搜索框本来就是空的，才退出切换器。中文输入法确实在组字（组字串非空）时，第一次 Esc 只取消组字，不会清空搜索，也不会关闭切换器。仅仅焦点在输入法上、或组字串为空，都不算组字。按住 Alt、松开后的粘滞模式，以及 Win+Tab 打开的会话都是这样。切换器可见时钩子直接处理 Esc，不依赖切换器是否处于前台。切换器打开或窗口仍可见时，每一次 Esc 都会以 INFO 写入 `%APPDATA%\AltPane\altpane.log`。输入法候选窗不算点击外部。若窗口还在而打开标记已被清掉，Esc 仍然会清空或关闭。窗口列表默认按使用时长排序。第一行是你自己切换到过的上一个窗口（不是当时在前台、也不是自己弹出来的那个），所以 Alt+Tab 再按 Enter（或开启“轻点即切换”时的快速点按）会回到它。Alt+Shift+Tab 选中最后一行。打开的那一下不会再往下移，因为第一行已经是上一个窗口。当时在前台的窗口仍留在列表里，不会被藏起来。只有你在它成为前台之前约半秒内按过键或点过鼠标，或者是 AltPane 自己激活的，并且它在前台停留至少一秒，才算一次使用。自己抢前台又马上消失的窗口（例如飞连）不会变成“上一个窗口”，也不会计入使用时长。使用时长按大约 7 天的半衰期衰减，存在 `%APPDATA%\AltPane\usage.json`。达到阈值（默认 10 分钟，设置里可选 1、5、10、30）的应用，以及置顶的应用，组成主列表，按最近使用排列。置顶只保证留在主列表，不会插到比它更近使用过的窗口前面。低于阈值的、你手动降低的，以及内置的 VPN 和托盘工具（飞连 / CorpLink、Clash、v2rayN、OpenVPN、GlobalProtect、Cisco AnyConnect 等）排在“不常用”分隔线下面，同样按最近使用，并且只要还有主列表窗口就不会占第一行。要掉出主列表，需要降到阈值的 80%，避免来回跳动。第一天、以及还没有使用记录时，应用留在主列表并按 Z 序排列，所以第一次打开不会把所有窗口都压到后面。Ctrl+Shift+P 置顶，Ctrl+Shift+B 降低优先级，Ctrl+Shift+U 恢复默认，右键菜单和设置里也可以改。打开时的顺序是固定的；当场置顶或降低会立刻重排。搜索仍能找到被降低的窗口。最近使用、应用名、CPU 和内存仍可在排序里选择。原先使用默认的首字母排序或稳定分组的设置会迁到按使用时长；已经选过最近使用、应用名、CPU 或内存的保持不变。设置架构 7 增加 `pinnedApps`、`demotedApps` 和 `focusThresholdMinutes`。设置架构 8 增加常用应用侧栏（`showFrequentSidebar`、`frequentSidebarCount`、`sidebarPinnedApps`、`sidebarHiddenApps`）。每一行左侧是应用名索引：Chrome 是 c，微信是 wx。同一应用的第一个窗口用这个索引，后面的窗口加上 2、3。输入该索引会选中该应用的第一个窗口。不同应用的前缀相同就再加一个字母。本次打开期间索引不变。方向键、Tab 和滚轮停在第一行和最后一行，不会绕回。点到任意一份切换窗口以外会把每一份都关掉。没有实时预览，也不会为了预览把最小化窗口挪到屏幕外。切换器外圈是两像素强调色加一像素对比细线。

搜索框同时可以启动已安装的应用：窗口仍排在前面，下面是“启动”分组。`vsc` 能找到 Visual Studio Code，`wx` 或 `weixin` 能找到微信。Enter 启动应用并关闭切换器；若该应用已有窗口，会标明“已打开”，Enter 改为切换过去。Ctrl+Enter 以管理员身份运行（商店应用不可以）。右键可打开文件所在位置。索引在后台建立，缓存在 `%APPDATA%\AltPane\apps.json`，使用次数在 `launches.json`，打开切换器不会等待扫描。打不开的文件夹会被跳过，包括中文开始菜单里的隐藏联接 `程序`，不会因此丢掉公共开始菜单、桌面、PATH 或商店应用。每次完整扫描会用一行 INFO 记下开始菜单、桌面、PATH 和商店各自的条目数。默认索引开始菜单、商店应用和桌面快捷方式，PATH 默认关闭。搜索框为空时不列出全部应用。若本机正在运行 [Everything](https://www.voidtools.com/)，没有匹配窗口的查询还会查找 `exe`、`lnk`、`url`、`appref-ms`。这些结果不会写入 `apps.json`。开始菜单和桌面上的名称优先于同一目标的原始可执行文件。安装包、WinSxS、临时目录和 `node_modules` 会被跳过。Everything 自己的查询是文件名的字面匹配，所以 `wx` 找不到 `微信.exe`；内置索引仍然支持拼音。Everything 未安装或未运行时，只用内置索引，并只记一行日志。启动分组会提示“Everything 未运行，使用内置索引”。设置里可以启动它、修改扩展名，以及增加要跳过的文件夹。输入会防抖，Everything 卡住时会在短时间后放弃。没有匹配窗口时，最上面的启动项会被预先选中，Enter 即启动。

文件搜索优先走 Everything。0.4.5 在找不到 `EVERYTHING_IPC_WNDCLASS` 时，会把同一条 `WM_COPYDATA` 查询发给托盘窗口 `EVERYTHING_TASKBAR_NOTIFICATION`，再发给主窗口 `EVERYTHING`，并在超时内确认有没有回应。IPC 都失败时改查本机 HTTP 服务器（默认端口 80，可再试 8080，设置里可以改）。界面会区分「Everything 未运行」、「Everything 在运行但 IPC 连接失败」（请到 Everything 的选项 → HTTP 服务器 中启用）和「已通过 HTTP 连接」。实际用的传输以 INFO 写入日志。用户目录下的代理工作目录（`.cursor`、`.claude`、`.gemini`、`.aider*`、`.vscode\extensions` 等）和 `node_modules` 会用 `!path:` 排除，设置里的额外文件夹仍然生效。在 Everything 中打开 HTTP：工具 → 选项 → HTTP 服务器 → 启用 HTTP 服务器。80 端口常常需要管理员；起不来就改成 8080。详见 [RELEASE_NOTES_v0.4.5.md](RELEASE_NOTES_v0.4.5.md)。

0.4.6 在 Everything 连不上时改用内置文件索引（默认开启，不需要管理员）。后台低优先级扫描用户目录，跳过隐藏和系统目录、AppData，以及上面的代理目录；桌面、文档、下载、图片、视频、音乐、OneDrive 和开始菜单会另外纳入。名字和父目录表放在内存里，快照在 `%LOCALAPPDATA%\AltPane\file-index.bin`。文件变化由 `FileSystemWatcher` 防抖更新，缓冲区溢出就整目录重扫。搜索不区分大小写，多个词是 AND，中文名可以用拼音首字母。`f ` 和文档类型过滤不变。结果分组标成「内置索引」或「Everything」。设置里可以关掉内置索引、追加文件夹，排除列表沿用原来的那一份。扫描耗时、条数和内存记在 INFO。

另有一项默认关闭的设置「单按 Win 键打开 AltPane」。只按下再松开 Win、中间没有别的键，会打开应用列表（开始菜单快捷方式和商店应用，带图标），而不是开始菜单。Win 的松开被吃掉，并注入一个未分配键（VK_E8），所以开始菜单不会弹出。Win+E、Win+R、Win+D、Win+Shift+S 以及其他组合键不变。输入名称或拼音首字母过滤，Enter 启动，Ctrl+Shift+Enter 以管理员运行，Esc 退出。Alt+Tab 的行为不变。详见 [RELEASE_NOTES_v0.4.6.md](RELEASE_NOTES_v0.4.6.md)。

0.4.24 修复按 Alt+Tab 时先出边框、后出内容的问题：打开时窗口先被 DWM 隐形，布局完成并提交第一帧带内容的画面后才显示；隐藏后保留已生成的行；空闲 60 秒后才回收内存。日志新增 `open hotkey→content` 一行。详见 [RELEASE_NOTES_v0.4.24.md](RELEASE_NOTES_v0.4.24.md)。

0.4.23 只做资源占用优化，功能不变：窗口列表后台线程不再每 200 毫秒轮询，而是睡到下一个截止时间或被窗口事件叫醒；`usage.json` 不再每 15 秒重写；枚举窗口先做便宜的检查，再读标题和问 Explorer 虚拟桌面；显示器名称缓存；内置文件索引只在索引相关设置改变时才重扫，增量变化 2 分钟后才写快照，关闭时不启动后台线程；应用索引定时重扫结果不变时不再重写文件；切换器隐藏 12 秒后才回收内存。详见 [RELEASE_NOTES_v0.4.23.md](RELEASE_NOTES_v0.4.23.md)。

0.4.22 新增「蓝牙设备」快捷连接。右键托盘图标，打开「蓝牙设备」：列出已配对的经典蓝牙设备（耳机、音箱、键盘、鼠标等），置顶的、已连接的和最常连接的排在前面，显示设备类型图标、「已连接」和电量（系统提供时）。点一下设备就连接或断开，结果在托盘通知里显示。「管理」里可以置顶或隐藏设备，「打开 Windows 蓝牙设置」可以跳到系统设置。音频设备用蓝牙音频驱动的一次性重连/断开请求（与系统声音面板的「连接」相同），不行再改用服务启用或断开链路；键盘鼠标连接时通常需要按一下键或动一下鼠标唤醒。不需要管理员权限，不会取消配对，每次尝试都会写进 altpane.log。仅支持低功耗蓝牙（BLE）的设备不会列出。设置新增「蓝牙设备快捷连接」（默认开启），设置架构 13 增加 `bluetoothQuickConnect`。详见 [RELEASE_NOTES_v0.4.22.md](RELEASE_NOTES_v0.4.22.md)。

0.4.21 支持在拖着文件时，通过切换器把文件放到目标窗口里。从资源管理器或桌面拖文件时，按 Alt+Tab（以及设置的热键、Win+Tab）仍会打开切换器，打开时不抢前台、也不把键盘交给搜索框，以免中断拖动。把文件停在某个窗口、并排组合，或已有窗口的常用应用上约 700 毫秒（设置里可改），就会切到那个窗口并收起切换器，然后可以继续把文件放进去。悬停时该行会有进度填充。AltPane 本身不接收放下的文件，也不会移动目标窗口。激活走现有的安全路径（不改大小和位置，只有最小化才还原）。设置新增「拖动悬停激活窗口」（默认开启）和「悬停时间」。设置架构 12 增加 `dragHoverActivate` 和 `dragHoverDwellMilliseconds`。普通权限的资源管理器仍然不能把文件放到以管理员身份运行的窗口里，这是 Windows 的 UIPI 限制。详见 [RELEASE_NOTES_v0.4.21.md](RELEASE_NOTES_v0.4.21.md)。

0.4.15 修了三件事。旧式打开对话框里点跳转会读到另一个进程的 `IShellBrowser` 指针，进程因访问违例直接退出；现在只通过文件名框和地址栏跳转，公共项和旧式对话框同一顺序，每一次尝试都把窗口类、种类、方法和失败原因写入 `altpane.log`。切换窗口时不再对已经可见的窗口调用 `SW_SHOW`，也不再使用会把最大化或贴边窗口还原成很小矩形的 `SwitchToThisWindow(true)`；只有最小化窗口才 `SW_RESTORE`。调整叠放顺序时带上不改大小和位置的标志，并在目标窗口自己的 DPI 上下文里调用。激活前后的矩形会写入日志，如果还是变了就放回去。跨屏幕移动若会把大窗口收成很小一块，则放弃这次移动。内存方面改用工作站 GC、关闭并发并尽量把空闲页还给系统；切换器隐藏后丢掉列表视觉树并裁剪工作集，图标缓存也缩小了。在报告 211 MB 工作集 / 187 MB 私有字节的那台机器上，空闲时应明显低于这个数；本环境无法在 Windows 上复测。详见 [RELEASE_NOTES_v0.4.15.md](RELEASE_NOTES_v0.4.15.md)。

0.4.14 修正快速跳转选了文件夹却没有生效的问题。Enter、点击列表里的一行，以及搜索条右侧的「跳转」按钮，都会把打开 / 另存为对话框带到那个文件夹。优先用当前选中的一行，否则用第一条匹配，再否则用输入的完整路径。点下去的时候列表不会先收起来。对话框会先被激活，然后按顺序试：资源管理器视图、文件名框加回车（另存为仍把文件名放回去）、地址栏。0.4.15 删掉了资源管理器视图这一步，因为它会把进程打崩。路径不是真实文件夹就不动对话框。每一次尝试都写入 `altpane.log`，包括窗口类、用的方法、路径和成败。详见 [RELEASE_NOTES_v0.4.14.md](RELEASE_NOTES_v0.4.14.md)。

0.4.13 把文件对话框上的快速跳转收成一条窄搜索条，高度大约就是一个输入框，默认贴在对话框底边的左下角（也可以改到右下角），挂在对话框外面，不挡住文件名和按钮。文件夹列表默认不显示。Ctrl+G 或点击之后才向上展开。Esc、跳转成功，或焦点回到对话框时，列表再收起。上下键、Enter、拼音和多词搜索不变，另存为仍保留已经输入的文件名。开关、热键和位置这三项设置还在，位置现在是两个底角。详见 [RELEASE_NOTES_v0.4.13.md](RELEASE_NOTES_v0.4.13.md)。

0.4.12 修正并排那一行只把其中一个窗口带到前面的问题。0.4.11 在切换器关掉之后再对另一个窗口调用 `SetWindowPos(HWND_TOP)`，这时本进程已经不是前台，Windows 会忽略这次置顶，所以只有获得焦点的那个窗口上来，旁边那个仍被别的窗口挡住。0.4.12 会先挂上前台线程，把另一个窗口插到焦点窗口正下方；如果它还是被挡住，就短暂放到最顶层再取消，避免变成永久置顶。位置和大小都不变。切换器完全隐藏之后会再检查一次。每次尝试都写入 `altpane.log`，包括两个窗口的标题、句柄，以及当时真正在前面的窗口。详见 [RELEASE_NOTES_v0.4.12.md](RELEASE_NOTES_v0.4.12.md)。

0.4.11 会把同一屏幕上左右或上下拼在一起、并且一起大致铺满工作区的两个窗口，额外收成一行（例如 Chrome ｜ VS Code），两个窗口本身仍各自留在列表里。这一行有序号，可以用 Ctrl+数字选中，屏幕标记、搜索和拼音跟普通行一样，排序按两个里最近使用的那个。选中后两个窗口一起置前，位置不变，焦点留给最近用过的那个。最小化、隐藏、重叠或很小的窗口不会成组。三个及以上只把贴边相邻的两两配成一组。测量用的是 `DWMWA_EXTENDED_FRAME_BOUNDS`，容差随工作区变大，避免把看不见的边框当成缝。设置里可以关闭「并排窗口作为额外的一组切换」，默认开启。设置架构 10。详见 [RELEASE_NOTES_v0.4.11.md](RELEASE_NOTES_v0.4.11.md)。

0.4.10 在标准的打开或另存为对话框处于前台时，在对话框底部（或右侧）显示一个不抢焦点的快速跳转面板。列表先是资源管理器里打开的文件夹，然后是最近跳转过的文件夹和 Windows 最近文件夹里指向目录的快捷方式。默认按 Ctrl+G 聚焦搜索，输入按子串、AND 和拼音首字母过滤（Everything 的 `folder:`，否则用内置索引）。方向键选择，Enter 或单击跳转，Esc 回到对话框。另存为会把原来输入的文件名放回去。面板跟随对话框移动，按显示器 DPI 定位，对话框关闭或失去前台时隐藏。没有对话框时不做枚举。设置里可以关闭「文件对话框快速跳转」、改热键和面板位置。设置架构 9。详见 [RELEASE_NOTES_v0.4.10.md](RELEASE_NOTES_v0.4.10.md)。

0.4.9 起，文件搜索结果、窗口列表、常用应用侧栏和 Win 键应用列表都使用系统里的真实图标。普通文件按扩展名缓存，`.exe`、`.lnk`、`.ico`、`.url` 按完整路径缓存。图标在后台加载，列表先显示，取不到才用字母方块。窗口优先用自己的大图标，其次是主程序的大号图标，最后是快捷方式。UWP 和带包标识的进程通过 AUMID 取 `shell:AppsFolder` 里的标志，或清单中的 `Square44x44Logo`。Chrome、Edge 等共用宿主的窗口优先用窗口自己的图标或重新启动图标。尺寸至少是 32 像素乘以 DPI 缩放，避免把 16 像素图标拉糊。可执行文件路径变化时丢掉旧图标，缓存有上限。详见 [RELEASE_NOTES_v0.4.9.md](RELEASE_NOTES_v0.4.9.md)。

0.4.8 在每台显示器的切换器左侧加上常用应用侧栏。名次按最近 7 天的真实使用时长计算，在后台算好，图标也提前缓存，所以打开不会变慢。降低优先级的应用、内置 VPN、AltPane 自己，以及自己抢前台的窗口不会出现。每一项显示图标和短名称，有窗口时带一个小圆点。单击或 F1–F8（按住 Alt 时为 Alt+F1–F8）会切到该应用最近的窗口，没有窗口就启动统计里记下的程序或快捷方式。右键可以固定到侧栏、取消固定或从侧栏移除。固定项按你的顺序排在前面。切换器开着时侧栏顺序不变，方向键仍然只移动主列表。设置里可以关闭侧栏、把数量改成 6、7 或 8，并编辑固定和隐藏名单。设置架构 8。详见 [RELEASE_NOTES_v0.4.8.md](RELEASE_NOTES_v0.4.8.md)。

极快地按一下 Alt+Tab 默认也会保持打开，设置中可改为立即切换。切换器打开时会显示整机和每个任务的 CPU、内存。打开那一刻的顺序（按使用时长、最近使用、应用名、CPU 或内存）会被固定，每台显示器上的顺序相同，之后只更新数字和热度条，不再重排，选中项也不会跳。只有改排序方式时才会重新排一次，并保持当前窗口仍被选中。窗口关闭后就地移除，选中移到相邻项。切换器开着时新出现的窗口要等下次打开才进入列表，不会插到中间。搜索只按这个顺序隐藏不匹配的行，清空后顺序不变。Shift+Delete 结束任务（可在设置中要求再按一次确认，并结束子进程）。搜索框为空时，空格会激活所选窗口，包括已经最小化的窗口。

在某一份切换窗口上选中另一个屏幕上的窗口时，会先把它移到那一份所在的屏幕再激活；用键盘按 Enter 时，目标是鼠标所在的屏幕。位置和大小按工作区比例缩放，DPI 不会被乘两次。最大化的窗口在目标屏幕上仍最大化，最小化的窗口在那里还原。Shift+Enter 或右键“不移动并切换”保持原位。“移到此显示器”即使设置关闭也会移动。无法移动的窗口（权限更高，或独占全屏）仍会尝试激活。从搜索启动的应用若在几秒内出现在别的屏幕上，也会尽量移到你使用的那一台。这项默认开启，可在设置中关闭。

0.1.0 保存的设置把 Win+Tab 记成关闭。0.3.0 第一次加载这种还没有 `stickySwitcher` 的文件时，会打开 Win+Tab 接管、粘滞模式和其他 0.2 的默认项，并保留热键、主题、排除项和开机启动。已经包含 `stickySwitcher` 的文件如果明确关闭了 Win+Tab，会保持关闭。设置里会显示“Win+Tab: 开/关”，启动时写入 `%APPDATA%\AltPane\altpane.log`。托盘可以打开日志文件夹。设置里可以记录钩子看到的 Win 和 Tab。

开机启动写入的是真实 `AltPane.exe` 的路径。通过 winget 便携别名或符号链接启动时，会先解析链接再写入注册表。版本号、公司名（`kurlez`）和版权在 `Directory.Build.props`。发布步骤见 [RELEASING.md](RELEASING.md)。本项目采用 MIT 许可证，Copyright (c) 2026 Wenfeng Liu。

窗口填充是不透明的主题色。外圈是两像素强调色，里面再加一像素对比细线，亮色和暗色桌面都能看清。Windows 11 由系统裁成圆角，Windows 10 保持直角。阴影来自 DWM，不再把整窗做成透明玻璃，因此边角不会出现黑块。点到其他窗口会关掉每一份切换窗口，目标窗口不会变黑。普通权限无法切换或结束以管理员身份运行的窗口，需要在设置中“以管理员身份重新启动”。

较小的发布包依赖本机已安装的 .NET 8 桌面运行时（x64）：<https://dotnet.microsoft.com/download/dotnet/8.0> ，安装包直链 <https://aka.ms/dotnet/8.0/windowsdesktop-runtime-win-x64.exe>。自包含的 `AltPane.exe` 不需要另外安装运行时；首次启动会解压本机库，会稍慢。文件未签名，SmartScreen 可能提示，确认来源后选择仍要运行。
