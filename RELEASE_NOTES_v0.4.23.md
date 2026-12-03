# AltPane 0.4.23

## 中文

这一版只做资源占用优化，功能和界面不变，不会改变任何目标窗口的大小或状态。

- **窗口列表后台线程不再每 200 毫秒醒一次。** 以前 `AltPane.Windows` 线程每秒醒 5 次，检查前台停留和几个标记。现在它一直睡到下一个截止时间（前台停留满 1 秒、每 15 秒一次的兜底全量扫描、或待写的使用记录）；窗口事件、设置变化和应用索引更新会立刻叫醒它。桌面空闲时，每分钟只醒几次，以前是每分钟 300 次。
- **`usage.json` 不再每 15 秒重写一次。** 兜底扫描“看到”已知应用时，衰减后的专注时间不变，所以不需要保存；只有出现新应用、或者专注时间真的增加时才写文件。
- **枚举窗口时先做便宜的检查。** 先看窗口样式、所有者和类名，把绝大多数看不见的辅助窗口排除掉，再去读标题、DWM 隐藏状态，以及要跨进程问 Explorer 的“是否在当前虚拟桌面”（只有不显示其他桌面窗口时才问）。每个窗口的进程路径也只查一次，以前查两次。
- **显示器名称缓存。** 每批窗口事件都会读显示器信息，其中 `EnumDisplayDevices` 要问显卡驱动，开销最大。现在名称按设备缓存，显示器变化时清空，最多 10 分钟自动刷新。
- **系统钩子跳过 AltPane 自己的窗口事件**（`WINEVENT_SKIPOWNPROCESS`），这些事件原本也会被丢掉。
- **内置文件索引：**
  - 改任何设置都会触发一次全盘重扫的问题已修复：现在只有「内置文件索引」开关、索引文件夹或排除路径改变时才重扫。
  - 文件增删后不再每次都重写整个索引快照，改为安静 2 分钟后写一次，退出时也会写。快照只用来加快下次启动（启动时本来就会重新扫描）。
  - 关闭内置文件索引时不再启动它的后台线程；运行中关闭会释放内存里的索引。
  - 每分钟一次的“Everything 是否在运行”检查不再读注册表和磁盘找 Everything 的安装位置。
- **应用索引：** 每 30 分钟的定时重扫如果结果和上次完全一样，就不再重写 `apps.json`、重建名称表和重排侧栏。
- **切换器隐藏后的内存回收**改为停 12 秒后做一次（以前是 3 秒）。连续切换时不会每次都强制做一次压缩 GC，下一次打开也更快；空闲时内存照样会降下来。
- 验证情况：在 Linux 上测试全部通过（新增 10 个测试：后台线程等待时间、前台停留截止时间、已知应用不触发保存且衰减结果不变、窗口快速检查不会漏掉应该显示的窗口、索引设置标记、应用列表比较），Windows 目标编译通过。**尚未在 Windows 实机测量。**

## English

This release only reduces resource use. Features and UI are unchanged, and no target window's size or state is touched.

- **The window-list thread no longer polls every 200 ms.** `AltPane.Windows` used to wake five times a second to check the foreground dwell and a few flags. It now sleeps until its next deadline (a one-second dwell commit, the 15-second safety scan, or a pending usage save). WinEvents, settings changes and app-index updates wake it at once. On an idle desktop that is a few wakes a minute instead of 300.
- **`usage.json` is no longer rewritten every 15 seconds.** When the safety scan "sees" a known app, the decayed focus total does not change, so there is nothing to save. The file is written only for a new app or real focus time.
- **Window enumeration does the cheap checks first.** Style, owner and class drop most invisible helper windows before AltPane reads the title, the DWM cloak bit, or asks Explorer (a cross-process call) whether the window is on the current virtual desktop. That last call is now skipped when other desktops are shown anyway. Each window's process path is queried once instead of twice.
- **Monitor names are cached.** Every batch of window events reads the monitor list, and `EnumDisplayDevices` asks the display driver. Names are now cached per device, cleared on a display change, and refreshed at least every 10 minutes.
- **The WinEvent hooks skip AltPane's own windows** (`WINEVENT_SKIPOWNPROCESS`). Those events were dropped anyway.
- **Built-in file index:**
  - Saving any setting used to start a full disk rescan. Now only the index switch, the index folders or the exclusions do.
  - An incremental file change no longer rewrites the whole snapshot. It is written after 2 quiet minutes, and on exit. The snapshot only speeds up the next start, which rescans anyway.
  - With the built-in index off, its worker thread is not started. Turning it off while running frees the in-memory index.
  - The once-a-minute "is Everything running" check no longer reads the registry and disk to find Everything's install folder.
- **App index:** when the 30-minute rescan finds exactly the same apps, it no longer rewrites `apps.json`, rebuilds the display-name table or re-ranks the sidebar.
- **Memory trim after the switcher hides** now runs after 12 quiet seconds instead of 3. A burst of Alt+Tab presses no longer forces a compacting GC each time, and the next open stays warm. Idle memory still comes down.
- Verification: all tests pass on Linux (10 new: the cache thread's wait, the dwell deadline, a known app not asking for a save with an unchanged decayed total, the cheap window check never dropping a window the full filter keeps, the index settings stamp, and the app-list comparison). The Windows target builds. **Not yet measured on Windows.**
