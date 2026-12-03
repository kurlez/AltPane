# AltPane 0.4.24

## 中文

按下 Alt+Tab 时，窗口边框和背景先出现、里面的内容稍后才出现，感觉迟钝。这一版修复这个问题。

- **原因：** 切换窗口每次打开都先 `Show()`，这一刻系统就把窗口画到了屏幕上，但 WPF 还没有布局和渲染，所以先看到空的边框和背景；随后才生成每一行、做布局、渲染。原先用 `Opacity = 0` 想把这一步藏起来，但没有开启透明的 WPF 窗口会忽略 `Opacity`，所以并没有生效。0.4.23 又把隐藏后的内存回收提前到 12 秒，并且每次隐藏都会清掉所有已生成的行，所以每次打开都要重新从模板生成全部行，连续切换时还会反复触发整进程的工作集回收，页面被换出后再换入，更慢。
- **修复一：打开时先用 DWM 把窗口“隐形”（cloak），完成布局并提交第一帧带内容的画面后再显示。** 边框和内容现在同时出现。如果系统不允许 cloak，则退回原来的行为。隐藏或再次打开时会取消待执行的显示，窗口不会一直隐形。
- **修复二：隐藏后保留已生成的行。** 下一次打开只是原地更新内容，不用重新从模板创建每一行。只有空闲 60 秒后才释放这些行并回收内存（0.4.23 是 12 秒，0.4.15–0.4.22 是 3 秒），所以连续使用时不会再被换出内存。长时间不用，内存照样降下来。
- **新增日志**（`%APPDATA%\AltPane\altpane.log`），每次打开两行：
  - `open hotkey→visible N ms, ...`（和以前一样，窗口被映射的时间）；
  - `open hotkey→content N ms (render a ms, show+layout b ms, enumeration c ms, rows r)`：从按键到“带内容的完整窗口出现在屏幕上”的时间，这才是你实际看到的延迟，后面是各阶段耗时。
- 空闲 CPU 不变：没有新增定时器，0.4.23 的优化都保留。窗口大小和状态不会被改动。
- 验证情况：Linux 上全部测试通过，Windows 目标编译通过。**未在 Windows 实机验证。** 请对比 0.4.23 和 0.4.24 的 `hotkey→content` 数值，并观察是否还有“先出框、后出内容”的闪烁。

## English

When Alt+Tab was pressed the switcher's frame and background appeared first and the rows a moment later, which felt sluggish. This release fixes that.

- **Cause:** every open called `Show()`, which put the window on screen before WPF had laid out or rendered it, so an empty frame and background showed first and the rows were built, laid out and rendered afterwards. The code tried to hide that with `Opacity = 0`, but a WPF window without transparency ignores `Opacity`, so it never worked. 0.4.23 also moved the post-hide memory trim from 3 to 12 seconds and every hide dropped all realized rows, so each open rebuilt every row from its template, and a burst of switching triggered repeated whole-process working-set trims whose paged-out memory then had to be faulted back in.
- **Fix 1: the window is DWM-cloaked while it opens and revealed only after layout is done and the first frame with content is committed.** Frame and content now appear together. If cloaking is refused the old behavior is used. A hide or a newer open cancels the pending reveal, so the window cannot stay invisible.
- **Fix 2: realized rows are kept while the switcher is hidden.** The next open edits them in place instead of rebuilding every row from the template. Rows are dropped and memory is returned only after 60 idle seconds (12 in 0.4.23, 3 in 0.4.15 to 0.4.22), so active use no longer pages the app out. Idle memory still comes down.
- **New log lines** (`%APPDATA%\AltPane\altpane.log`), two per open:
  - `open hotkey→visible N ms, ...` (as before: when the window is mapped);
  - `open hotkey→content N ms (render a ms, show+layout b ms, enumeration c ms, rows r)`: hotkey to the complete window on screen, which is the delay you actually see, with the stage times.
- Idle CPU is unchanged: no new timers, and the 0.4.23 gains stay. No target window's size or state is touched.
- Verification: all tests pass on Linux and the Windows target builds. **Not verified on Windows.** Compare `hotkey→content` between 0.4.23 and 0.4.24 and check that the frame-then-content flash is gone.
