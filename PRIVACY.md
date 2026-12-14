# AltPane Privacy Policy / 隐私政策

*Applies to every version of AltPane (kurlez.AltPane). Last updated: 2026-12-13.*

AltPane is a local Windows Alt+Tab replacement. It has **no telemetry, no analytics, no advertising, no accounts, and it never uploads the data described below.** Everything AltPane keeps stays on your PC, in your user profile.

## What AltPane reads

To build the switcher it enumerates the windows that are open on your PC (window title, owning process name, icon, position, which one has focus) and, for the launcher and file search, the Start Menu / Store app list, and the file and folder names of the folders you choose. These are used in memory to draw the switcher and are not sent anywhere.

## What AltPane stores on your PC

| File | Contents | Purpose |
|---|---|---|
| `%APPDATA%\AltPane\usage.json` | For up to 128 apps: the process name, display name, launch path, first-seen and last-updated times, accumulated focus minutes, and recent focus samples (timestamp and duration). Window titles are not stored here. | Order windows by how much you actually use each app (focus time), and show the frequent-apps sidebar. |
| `%APPDATA%\AltPane\settings.json` | Your settings: hotkeys, theme, language, layout options, and your lists of pinned, demoted, excluded and sidebar apps (process names) and indexed folders. | Remember your preferences. |
| `%APPDATA%\AltPane\altpane.log` (and `altpane.log.old`) | Diagnostic lines: startup, errors, and what the switcher did. Some lines include a window title (for example when you select a tiled pair or hover a window while dragging a file) or a folder path (file-dialog jump). Extra detail is written only if you turn on "verbose log" in Settings (off by default). The log is rotated at about 1 MB. | Troubleshooting. |
| `%APPDATA%\AltPane\folder-mru.json` | Up to 16 folder paths you jumped to. | The recent-folders list in file dialogs. |
| `%APPDATA%\AltPane\apps.json`, `launches.json` | The launcher's app index and which entries you launched. | Launcher results and ranking. |
| `%APPDATA%\AltPane\bluetooth.json` (0.4.22 and later) | Names of paired Bluetooth devices, connect counts, last-connected time, pinned/hidden flags. | Show your most-used devices first in the tray menu. |
| `%LOCALAPPDATA%\AltPane\file-index.bin` | File and folder names under the folders you chose for the built-in file index. | Fast file search. |

**Retention and deletion.** These files are kept until you delete them; the app keeps them bounded (for example 128 apps, 16 folders, a ~1 MB log). To erase everything, exit AltPane and delete the folders `%APPDATA%\AltPane` and `%LOCALAPPDATA%\AltPane`. Uninstalling the package removes the program but leaves these folders, so delete them too if you want the data gone. Deleting `usage.json` alone resets the usage history. AltPane does not read these files for any purpose other than the ones above.

## Network use

- **No telemetry.** AltPane does not send usage history, window titles, settings, logs, or device information to the author or to anyone else.
- **Update check (0.4.19 and later).** About 30 seconds after start, every 6 hours, and when you choose "Check for updates", AltPane makes an HTTPS GET to `https://api.github.com/repos/kurlez/AltPane/releases/latest`. The request carries only the standard HTTP information (your IP address, and a User-Agent of `AltPane/<version>`). Nothing from the files above is included. A new version is downloaded from the AltPane GitHub release, and installed only after you confirm, after its SHA256 is verified. Versions before 0.4.19, including 0.4.3, make no update check.
- **"Submit a request" (0.4.19 and later).** Only when you use this tray item and submit, AltPane runs the GitHub CLI (`gh`) signed in as you, and creates an issue in `github.com/kurlez/AltPane` with the title and description you typed plus the AltPane and Windows version. The issue is public on GitHub.
- **Everything integration.** If you use the voidtools Everything search tool, AltPane queries it locally (IPC, or HTTP on `127.0.0.1`). This traffic never leaves your PC.
- Links you click (for example the project page) open in your browser and are then subject to that site's own policy. GitHub's privacy statement: https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement

## Children

AltPane does not collect personal information and is not directed at children.

## Changes and contact

If this policy changes, the new text will be published at this same URL (`https://github.com/kurlez/AltPane/blob/main/PRIVACY.md`) and the date above updated. Questions: open an issue at https://github.com/kurlez/AltPane/issues.

---

## 隐私政策（中文）

*适用于 AltPane（kurlez.AltPane）的所有版本。最后更新：2026-12-13。*

AltPane 是本地运行的 Windows Alt+Tab 替代工具。**它没有遥测、没有统计分析、没有广告、没有账号，也不会上传下面所述的任何数据。** AltPane 保存的所有数据都只在你自己电脑的用户目录里。

**读取的内容：** 为了绘制切换器，AltPane 会枚举当前打开的窗口（标题、进程名、图标、位置、是否有焦点），以及启动器和文件搜索所需的开始菜单/商店应用列表、你选定文件夹中的文件和文件夹名。这些信息只在内存中使用，不会发送出去。

**保存在本机的文件：**
- `%APPDATA%\AltPane\usage.json`：最多 128 个应用的进程名、显示名、启动路径、首次出现/更新时间、累计焦点分钟数和近期焦点采样（时间戳和时长），不含窗口标题。用途：按实际使用时长排序、显示常用应用侧栏。
- `%APPDATA%\AltPane\settings.json`：快捷键、主题、语言、布局以及置顶/降权/排除/侧栏应用（进程名）和索引文件夹等设置。
- `%APPDATA%\AltPane\altpane.log`（及 `.old`）：启动、错误和切换器操作的诊断记录；部分记录包含窗口标题（如选择并排窗口、拖动文件悬停）或文件夹路径（文件对话框跳转）。只有在设置中开启"详细日志"（默认关闭）才会写入更多细节；日志约 1 MB 时轮换。
- `%APPDATA%\AltPane\folder-mru.json`：最近跳转的最多 16 个文件夹路径。
- `%APPDATA%\AltPane\apps.json`、`launches.json`：启动器的应用索引和启动记录。
- `%APPDATA%\AltPane\bluetooth.json`（0.4.22 及以后）：已配对蓝牙设备名称、连接次数、最近连接时间、置顶/隐藏标记。
- `%LOCALAPPDATA%\AltPane\file-index.bin`：内置文件索引所选文件夹下的文件和文件夹名。

**保留与删除：** 这些文件会一直保留到你删除为止，且大小有上限。要彻底清除，请退出 AltPane，删除 `%APPDATA%\AltPane` 和 `%LOCALAPPDATA%\AltPane` 两个文件夹。卸载程序不会自动删除它们。只删除 `usage.json` 即可重置使用历史。

**网络：**
- 没有遥测，不会向作者或任何第三方发送使用历史、窗口标题、设置、日志或设备信息。
- 检查更新（0.4.19 及以后）：启动约 30 秒后、每 6 小时以及点击"检查更新"时，向 `https://api.github.com/repos/kurlez/AltPane/releases/latest` 发起 HTTPS GET 请求，只包含标准 HTTP 信息（IP 地址和 User-Agent `AltPane/<版本号>`），不含上述任何文件内容。只有你确认后才会下载并安装新版本，并校验 SHA256。0.4.19 之前的版本（包括 0.4.3）不检查更新。
- "提需求"（0.4.19 及以后）：仅当你主动提交时，AltPane 以你已登录的 GitHub CLI（`gh`）在 `kurlez/AltPane` 创建 issue，内容为你输入的标题和描述以及 AltPane 与 Windows 版本，该 issue 在 GitHub 上公开。
- Everything 集成：如使用 voidtools Everything，AltPane 仅在本机通过 IPC 或 `127.0.0.1` 的 HTTP 查询，流量不出本机。

**联系：** 在 https://github.com/kurlez/AltPane/issues 提交 issue。政策如有变更，会在同一 URL 更新。
