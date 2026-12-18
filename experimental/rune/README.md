# AltPane Rune 实验版

这是一个可以和 AltPane WPF 版并排运行的 Windows x64 窗口切换器。使用 Rust、[Rune](https://github.com/anomalyco/rune/tree/ee8292efbc2fae95cba793cdda7db67c8221f25f) 和 Win32。Rune 固定到 [OpenCode 2.6.0](https://opencode.ai/changelog/v2.6.0) 桌面客户端使用的提交。实验版保留系统和原版的 Alt+Tab 行为，不读写原版设置，也不会注册开机启动项。

<img src="preview.png" alt="AltPane Rune 的示例窗口列表" width="612">

上图由 Rune 使用示例数据渲染。Windows 版读取系统窗口及图标，读取不到图标时会使用图中所示的备用样式。

## 试用

解压后运行 `AltPane-Rune.exe`，第一次启动会显示切换面板。切换成功、点击面板外部或在搜索框为空时按 Esc，面板会收起到托盘。按 **Ctrl+Alt+空格** 或点击托盘图标可再次打开。如果快捷键已被占用，可通过托盘打开，也可以再次运行程序。托盘不可用时，收起面板会退出进程。

| 操作 | 效果 |
| --- | --- |
| Ctrl+Alt+空格 | 唤起面板。面板可见时继续选择下一个窗口 |
| 直接打字 | 搜索标题、进程名或拼音首字母。空格分隔的词需要同时匹配 |
| Ctrl+E 或点击“仅文件夹” | 在全部窗口和资源管理器文件夹窗口之间切换，保留搜索词 |
| ↑、↓、Tab、Shift+Tab、滚轮 | 前后循环选择 |
| Page Up、Page Down | 向上或向下移动六项 |
| Enter 或点击窗口行 | 切换到目标窗口，必要时还原最小化窗口 |
| F5 | 重新枚举窗口，保留当前搜索词与筛选范围 |
| Esc | 先清空搜索，搜索为空时收起面板 |
| Ctrl+Q 或托盘菜单“退出 AltPane Rune” | 退出实验版 |

例如，分别在独立的资源管理器窗口里打开“下载”和“文档”。按 Ctrl+Alt+空格，再按 Ctrl+E，输入 `xz`，按 Enter 即可切到“下载”。也可以在全部窗口中直接输入 `explorer xz`。

## 实验范围

- 面板使用不透明窗口，允许 Rune 先在 CPU 上绘制，再视设备情况启用 GPU。固定中文标签内置了备用字形。窗口标题里其他汉字仍依赖系统字体。
- 每次唤起或刷新时，按桌面 Z 顺序枚举可见的顶层窗口。排除任务栏、桌面、工具窗口和被 DWM 隐藏的窗口。默认选中当前窗口之后的下一项。
- 资源管理器按文件夹窗口识别，使用 `CabinetWClass` 和 `ExploreWClass`。Windows 11 同一窗口里的多个标签页共用一条记录。仅搜索当前窗口标题和应用名称，未读取完整路径或未激活的标签页。
- 每次枚举只查询同一进程的可执行文件名一次。只绘制当前可见的六行。图标在单个后台线程读取，向目标发送的 WM_GETICON 消息设置 30 毫秒超时。关闭或刷新会取消排队请求，迟到的结果不会覆盖新列表。
- 切换前重新检查窗口句柄、进程和窗口类型。已关闭的窗口或 Windows 拒绝的前台切换可能导致操作失败，此时会刷新列表并显示提示。建议以普通权限运行。
- 面板采用简体中文界面。再次唤起时在鼠标所在屏幕显示单个面板。文件对话框跳转、文件索引、拖放、多屏同步面板和设置界面仍需使用原版。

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
