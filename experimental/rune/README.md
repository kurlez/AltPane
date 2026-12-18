# AltPane Rune 0.2.0 实验版

Windows x64 窗口切换器，使用 Rust、[Rune](https://github.com/anomalyco/rune/tree/ee8292efbc2fae95cba793cdda7db67c8221f25f) 和 Win32。Rune 固定到 [OpenCode 2.6.0](https://opencode.ai/changelog/v2.6.0) 桌面客户端使用的提交。WPF 版与实验版分开安装、分开保存设置。

<img src="preview.png" alt="AltPane Rune 的示例窗口、资源管理器路径和常用应用侧栏" width="764">

图中是用示例数据绘制的面板。Windows 版会读取窗口和图标，图标不可用时使用备用样式。

## 试用与升级

1. 在托盘退出旧版 Rune，解压后运行 `AltPane-Rune.exe`。建议使用普通权限。首次启动直接显示面板，使用 `--background` 参数可以直接进入托盘。
2. 按 **Ctrl+Alt+空格** 或点击托盘图标唤起。快捷键被占用时也可以再次运行程序。按 Esc 逐层返回、清空搜索、收起面板。按 Ctrl+Q 完全退出。
3. 默认保留 Windows 的 Alt+Tab、Win+Tab 和单独按 Win 的行为。需要替换时先退出 WPF 版，在右上角的“设置”里逐项打开。可从托盘菜单暂停接管，Ctrl+Alt+空格继续可用。两版都使用 Ctrl+G 时，请关掉其中一版的文件对话框快捷键。

**直接试一次 Explorer 跳转。** 打开一个“下载”文件夹窗口。按 Ctrl+Alt+空格，再按 Ctrl+E，输入 `xz`，按 Enter 切回下载目录。在记事本的“另存为”对话框里按 Ctrl+G，可以选择打开的文件夹、最近目录，也可以输入现有目录的完整路径。按 Enter 跳转后，仍由你决定文件名和是否保存。

## 切换与窗口操作

| 操作 | 效果 |
| --- | --- |
| Alt+Tab、Win+Tab（需开启） | 打开并循环选择，加 Shift 反向。默认松键后保留面板。可开启“松开 Alt 立即切换”，Win+Tab 始终等待确认 |
| ↑、↓、滚轮、Page Up、Page Down | 逐行或每次六行移动，首尾停止。Tab 和 Shift+Tab 可循环 |
| Enter、单击、搜索为空时按空格 | 激活所选窗口，必要时还原最小化窗口。Shift+Enter 保持所在屏幕 |
| Ctrl+1 到 Ctrl+9、Ctrl+0 | 直接激活标有对应数字的结果，0 对应第十项 |
| F1 到 F8 | 激活常用应用侧栏的对应窗口，侧栏按固定状态和前台使用时长排序 |
| Ctrl+E、Ctrl+Shift+D | 仅显示资源管理器文件夹窗口，或仅显示唤起面板所在屏幕的窗口。再次按键解除筛选 |
| Ctrl+F、Ctrl+F5 | 选中搜索词，或刷新窗口和搜索索引。侧栏没有第五项时，F5 也可以刷新 |
| 右键、行尾的 ···、光标在末尾时按 → | 查看当前结果的操作，按 ← 或 Esc 返回 |
| Ctrl+M、Ctrl+Shift+M、Ctrl+R | 最小化、最大化、还原 |
| Ctrl+Shift+P、Ctrl+Shift+B、Ctrl+Shift+U | 固定应用、设为不常用、恢复默认优先级 |
| 中键、空搜索时按 Delete | 向对应窗口发送正常的关闭请求 |
| Shift+Delete | 请求结束单个进程，需在 4 秒内按 Ctrl+Enter 或点击确认。可能丢失未保存的工作，系统进程及部分共享宿主受保护 |
| Ctrl+逗号 | 打开或关闭设置，更改自动保存 |

点击排序按钮可在最近使用、使用时长、应用名称、CPU 和内存之间切换。资源占用按进程和归属子进程统计，同一进程的多个窗口会显示同一个数值。采样不会自动重排列表。

多屏时默认同步显示列表。可选“切换时移到鼠标所在屏”。系统工作区里相邻的平铺窗口会作为额外组合出现在未搜索的列表末尾。拖动文件时使用已开启的 Alt+Tab 或 Win+Tab，悬停在窗口、组合或侧栏上约 700 毫秒可激活目标，之后继续拖放。

## 搜索与资源管理器

- **窗口**支持标题、进程名、活动文件夹路径、拼音首字母、全拼和多音字。空格分隔的词需要同时匹配。输入行内的短码可以优先选中同一应用的某个窗口。
- **应用**来自开始菜单、桌面快捷方式、部分系统工具和 Microsoft Store。进程名与应用名称或快捷方式文件名匹配时优先切换已有窗口。按 Ctrl+Shift+Enter 可请求以管理员身份启动普通桌面应用。商店应用不支持提权。
- **文件**在“全部”里默认搜索常用文档。输入 `f 样图` 或 `file:样图` 搜索其他文件类型，输入 `folder:项目` 搜索目录。右键可在资源管理器中定位。文件结果中的常见脚本、程序和快捷方式仅定位，文档经系统默认程序打开。
- **文件夹**标签页只列出已打开的 Explorer 窗口。每个顶层窗口一行，Windows 11 尝试识别活动标签页，路径不确定时保留窗口标题。普通切换会稍后才启动独立的路径读取进程，快速收起时取消。辅助进程最多等约 1.5 秒，超时保留已读到的完整记录。
- **Ctrl+G** 只在识别出的标准打开或保存对话框里响应。程序检查前台窗口、所属进程及地址栏控件，只向地址栏写入目录。如果找不到地址编辑框，可以先在原对话框按 Ctrl+L，再按 Ctrl+G。自绘对话框、提权窗口和特殊虚拟目录可能无法使用。

文件搜索优先通过本机 IPC 查询 Everything。没有可用结果时，使用内存索引，优先检查桌面、文档、下载、图片、音乐、视频、OneDrive 和用户目录。后台遍历最多收录 12,000 项，跳过隐藏、重解析、离线占位等项目。可在设置里分别关闭文件搜索、应用搜索和 Everything。内容搜索、全盘索引及 Everything HTTP 接口未启用。

## 本地数据与实验范围

设置会写入 `%APPDATA%\AltPaneRune\preferences.ini`。前台使用记录保存在同目录的 `usage.tsv`，最多 128 个进程名，保存按七天半衰期衰减的时长及更新时间。隐藏后停止 CPU 和内存采样，前台窗口变化仍用于更新时长。查询、标题、路径和文件索引只在内存里处理。实验版没有遥测或自动更新。

“登录时启动”默认关闭，开启后会写入当前用户的 `Run\AltPaneRune` 启动项。移除程序前先关闭该选项并退出托盘，删除程序目录即可。若还要清空设置和使用时长，请删除 `%APPDATA%\AltPaneRune`。WPF 版的 `%APPDATA%\AltPane` 可以保留。

与 WPF 版仍有差异。侧栏只列正在运行的应用，文件对话框面板按 Ctrl+G 唤出，拖动由鼠标主键状态判断，文件图标使用系统类型图标。暂未提供蓝牙设备菜单、完整自定义热键、主题与英文界面、进程树终止和在线更新。不同 DPI 的多屏、实际 Explorer 多标签、真实 OLE 文件拖动及各程序的文件对话框仍需在 Windows 上验证。

## 从源码构建

在 Windows x64 的 Visual Studio 开发者终端里使用稳定版 Rust、MSVC C++ 工具和 Windows SDK。从仓库根目录运行以下命令。首次构建会下载 Cargo.lock 固定的依赖。

```powershell
cd experimental/rune
cargo test --locked
cargo build --release --locked
.\target\release\altpane-rune.exe
```

构建会读取仓库里的应用图标及 AltPane.Core 拼音数据。发布时请附带 `THIRD-PARTY-NOTICES.txt` 和仓库根目录的 `LICENSE`。Windows 程序没有 Electron、WebView 或 .NET 运行时依赖。

仓库已包含固定标签使用的精简字体 `assets/AltPaneUI.otf`。如需在更改标签后重新生成，可在装有 Python fonttools 的环境中运行 `python tools/subset_font.py /path/to/NotoSansCJK-Regular.ttc`。字体来源和许可见 `THIRD-PARTY-NOTICES.txt`。

## 界面回归测试

在 Linux 上从本目录运行以下命令，可以使用示例窗口检查 Rune 布局、搜索、键盘和点击事件。示例数据不会编译进 Windows 版。渲染中文预览时需要系统已安装中文字体。

```sh
cargo test --locked --features preview
cargo run --locked --features preview -- --snap /tmp/altpane-rune.png
```

在真实 Windows 上评估时，建议同时记录首次启动和反复唤起的耗时、隐藏一分钟后的内存、图标加载时的按键响应。可用多个资源管理器窗口、最小化窗口、打开后随即关闭的窗口以及不同缩放比例的显示器分别复测。界面回归测试不能衡量 Windows 前台切换的成功率。

### 单独测量搜索耗时

可以用下面的命令只测量窗口列表在搜索索引建立后的筛选耗时，无需编译 Rune。

```powershell
rustc --edition 2024 -O tools/measure_search.rs -o measure-search.exe
.\measure-search.exe
```

脚本分别生成 100 个和 1,000 个窗口，预热后运行 51 轮。每轮计算十次筛选的平均耗时，最后报告各轮均值的中位数和第 95 百分位数。该数字不包含枚举窗口、初次建立搜索索引、读取图标、绘制或切换窗口的时间。
