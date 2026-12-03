# AltPane 0.4.22

## 中文

- **蓝牙设备快捷连接。** 右键托盘图标，打开「蓝牙设备」，列出已配对的经典蓝牙设备（耳机、耳塞、音箱、键盘、鼠标等），每次打开都会重新读取。排序：置顶（📌）的在最前，然后是已连接的（打勾），再按你连接的频率（每次连接计一次，按 14 天半衰期衰减，加上最近使用的加分），最后按 Windows 记录的最近使用时间。前 8 个直接显示，其余在「更多设备」里。每一行显示设备类型图标、名称、「已连接」，以及 Windows 提供的电量（如「电量 80%」）。
- **点一下就连接或断开。** 点设备（或用方向键选中后按 Enter）即可切换连接状态，托盘通知会提示「正在连接…」和结果（已连接、已断开、已请求但还没连上、失败）。
- **连接方式（不需要管理员权限，不会取消配对，也不会停用任何服务）：**
  - 音频设备（耳机、耳塞、音箱，如 WH-1000XM5、Oladance OWS）：向该设备的蓝牙音频驱动发送一次性的重连 / 断开请求（`KSPROPSETID_BtAudio` 的 `ONESHOT_RECONNECT` / `ONESHOT_DISCONNECT`），与 Windows 声音面板里的「连接」按钮相同。约 6 秒内状态没变时，连接改用 `BluetoothSetServiceState` 启用音频服务，断开改用蓝牙适配器的 `IOCTL_BTH_DISCONNECT_DEVICE`。
  - 其他经典蓝牙设备（键盘、鼠标）：连接时请求启用 HID 服务；大多数键盘鼠标要靠自己唤醒重连，所以按一下键或动一下鼠标。断开使用 `IOCTL_BTH_DISCONNECT_DEVICE`。
  - 每次尝试和结果都写入 `%APPDATA%\AltPane\altpane.log`，以 `Bluetooth:` 开头。
- 「管理」里每个设备都有「置顶」和「隐藏」；「打开 Windows 蓝牙设置」直接跳到系统设置。使用记录、置顶和隐藏保存在 `%APPDATA%\AltPane\bluetooth.json`。AltPane 每 3 分钟看一次哪些设备已连接，所以在别处连接的设备也会往前排。
- 设置新增「蓝牙设备快捷连接」（默认开启，关闭后托盘菜单里不再显示「蓝牙设备」）。设置文件升级到第 13 版，新增 `bluetoothQuickConnect`；旧文件缺少这一项时默认开启，已经保存的关闭保持不变。
- 限制：只支持低功耗蓝牙（BLE）的设备不会列出（经典 Win32 接口不返回它们，例如不少新款鼠标键盘），请用 Windows 设置。处于休眠或关机状态的鼠标键盘无法从电脑端唤醒；断开后的键盘鼠标在你使用时可能会自己重新连上。
- 验证情况：在 Linux 上测试全部通过（新增地址解析和匹配、设备类型判定、排序、隐藏、使用记录保存和容错、连接次数统计、用模拟适配器测试连接/断开及回退、等待和失败结果、设置第 13 版迁移等测试），Windows 目标编译通过。**尚未在 Windows 实机验证**：真实耳机和键盘鼠标的连接与断开、电量显示，以及蓝牙关闭时的提示。

## English

- **Bluetooth quick connect.** Right-click the tray icon and open **蓝牙设备 / Bluetooth devices**. It lists paired classic Bluetooth devices (headphones, earbuds, speakers, keyboards, mice), read fresh each time it opens. Order: pinned (📌) first, then connected (checked), then the devices you connect most often (each connect counts, with a 14-day half-life and a recency bonus), then the time Windows last used the device. The top eight are shown; the rest are under **更多设备 / More devices**. Each row has a device-class icon, the name, 已连接 / connected, and the battery level when Windows reports it.
- **Click to connect or disconnect.** Click a device (or select it and press Enter) to toggle it. A tray notification shows the attempt and the result (connected, disconnected, requested but not yet connected, or failed).
- **How (no administrator rights; nothing is unpaired and no service is disabled):**
  - Audio devices (headphones, earbuds, speakers such as WH-1000XM5 or Oladance OWS): the Bluetooth audio driver's one-shot properties (`KSPROPSETID_BtAudio`, `ONESHOT_RECONNECT` / `ONESHOT_DISCONNECT`) on the device's kernel-streaming audio filters, the same request the Windows sound flyout's Connect button sends. If the state does not change in about 6 seconds, connect falls back to `BluetoothSetServiceState` (enable) on the audio services and disconnect falls back to `IOCTL_BTH_DISCONNECT_DEVICE` on the radio.
  - Other classic devices (keyboards, mice): connect asks `BluetoothSetServiceState` to enable the HID service; most keyboards and mice reconnect themselves when woken, so press a key or move the mouse. Disconnect uses `IOCTL_BTH_DISCONNECT_DEVICE`.
  - Every attempt and its result is written to `%APPDATA%\AltPane\altpane.log`, prefixed `Bluetooth:`.
- **管理 / Manage** has 置顶 (pin) and 隐藏 (hide) per device; **打开 Windows 蓝牙设置** opens Windows Settings. Usage, pins and hides are stored in `%APPDATA%\AltPane\bluetooth.json`. AltPane checks every three minutes which devices are connected, so devices you connect elsewhere move up as well.
- New setting **蓝牙设备快捷连接 / Bluetooth quick connect**, on by default; off removes the tray submenu. Settings schema 13 adds `bluetoothQuickConnect`: a file without it gets on, a saved off is kept.
- Limits: Bluetooth Low Energy-only devices (many newer mice and keyboards) are not listed, because the classic Win32 API does not return them; use Windows Settings for those. A sleeping or switched-off mouse or keyboard cannot be woken from the PC, and a disconnected one may reconnect on its own when used.
- Validation: all tests pass on Linux (new tests cover address parsing and matching, device kind from the Class of Device, ranking, hiding, the usage file round trip and bad input, connect counting, toggling with a fake radio including fallback, pending and failed outcomes, and schema 13 migration); the Windows targets compile. **Not yet verified on Windows**: connecting and disconnecting real headphones, keyboards and mice, the battery display, and the message when Bluetooth is off.
