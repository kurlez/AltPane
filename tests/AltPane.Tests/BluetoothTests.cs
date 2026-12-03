using AltPane.Core.Bluetooth;
using AltPane.Core.Models;
using AltPane.Core.Settings;
using Xunit;

namespace AltPane.Tests;

public class BluetoothTests
{
    static readonly DateTime Now = new(2026, 12, 3, 17, 0, 0, DateTimeKind.Utc);

    static BluetoothDeviceInfo Device(ulong address, string name, uint cod = 0x240404, bool connected = false, DateTime? lastUsed = null) =>
        new() { Address = address, Name = name, ClassOfDevice = cod, Connected = connected, LastUsedUtc = lastUsed };

    static string TempPath() => Path.Combine(Path.GetTempPath(), "altpane-tests", Guid.NewGuid().ToString("N"), "bluetooth.json");

    [Fact]
    public void Address_formats_parses_and_round_trips()
    {
        const ulong address = 0x001122AABBCC;
        Assert.Equal("00:11:22:AA:BB:CC", BluetoothAddress.Format(address));
        Assert.Equal("001122AABBCC", BluetoothAddress.Compact(address));
        Assert.True(BluetoothAddress.TryParse("00:11:22:aa:bb:cc", out var a));
        Assert.Equal(address, a);
        Assert.True(BluetoothAddress.TryParse("00-11-22-AA-BB-CC", out a));
        Assert.Equal(address, a);
        Assert.True(BluetoothAddress.TryParse("001122AABBCC", out a));
        Assert.Equal(address, a);
        Assert.False(BluetoothAddress.TryParse("00:11:22:AA:BB", out _));
        Assert.False(BluetoothAddress.TryParse("00:11:22:AA:BB:CC:DD", out _));
        Assert.False(BluetoothAddress.TryParse("GG:11:22:AA:BB:CC", out _));
        Assert.False(BluetoothAddress.TryParse(null, out _));
        Assert.Equal("00:11:22:AA:BB:CC", BluetoothAddress.Format(0xFFFF_001122AABBCCUL));
    }

    [Fact]
    public void Address_is_found_in_instance_ids_and_interface_paths_only_as_a_whole_token()
    {
        const ulong address = 0x001122AABBCC;
        Assert.True(BluetoothAddress.Mentions(@"BTHENUM\DEV_001122AABBCC\7&1A2B3C4D&0&BLUETOOTHDEVICE_001122AABBCC", address));
        Assert.True(BluetoothAddress.Mentions(@"\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}_vid&0001054c_pid&0d58#8&2c6c7ad&0&001122aabbcc_c00000000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\sink", address));
        Assert.False(BluetoothAddress.Mentions(@"BTHENUM\DEV_F001122AABBCC\x", address));
        Assert.False(BluetoothAddress.Mentions(@"BTHENUM\DEV_001122AABBCC0\x", address));
        Assert.False(BluetoothAddress.Mentions(@"BTHHFENUM\BthHFPAudio\8&2c6c7ad&0&97", address));
        Assert.False(BluetoothAddress.Mentions(null, address));
    }

    [Theory]
    [InlineData(0x240404u, BluetoothDeviceKind.Headphones)] // WH-1000XM5 style wearable headset
    [InlineData(0x240418u, BluetoothDeviceKind.Headphones)] // headphones
    [InlineData(0x240414u, BluetoothDeviceKind.Speaker)]    // loudspeaker
    [InlineData(0x000540u, BluetoothDeviceKind.Keyboard)]
    [InlineData(0x002580u, BluetoothDeviceKind.Mouse)]
    [InlineData(0x0005C0u, BluetoothDeviceKind.Keyboard)]   // keyboard + pointer combo
    [InlineData(0x000508u, BluetoothDeviceKind.Gamepad)]
    [InlineData(0x5A020Cu, BluetoothDeviceKind.Phone)]
    [InlineData(0x3C010Cu, BluetoothDeviceKind.Computer)]
    [InlineData(0x000704u, BluetoothDeviceKind.Wearable)]
    [InlineData(0x000000u, BluetoothDeviceKind.Other)]
    public void Class_of_device_picks_the_kind(uint cod, BluetoothDeviceKind kind)
    {
        Assert.Equal(kind, BluetoothClass.Kind(cod));
    }

    [Fact]
    public void Audio_is_the_audio_major_class_or_an_unclassified_device_with_the_audio_service_bit()
    {
        Assert.True(BluetoothClass.IsAudio(0x240404));
        Assert.True(BluetoothClass.IsAudio(0x200000));
        Assert.False(BluetoothClass.IsAudio(0x002580));
        Assert.False(BluetoothClass.IsAudio(0x5A020C)); // a phone has the audio service bit but is not a sink
    }

    [Fact]
    public void Ranking_puts_pinned_then_connected_then_most_used_then_system_last_used()
    {
        var store = new BluetoothUsageStore(null);
        var sony = Device(1, "WH-1000XM5");
        var ows = Device(2, "Oladance OWS");
        var mouse = Device(3, "MX Anywhere", 0x002580, connected: true);
        var keyboard = Device(4, "Keychron", 0x000540, lastUsed: Now.AddDays(-1));
        var old = Device(5, "Old speaker", 0x240414, lastUsed: Now.AddDays(-30));
        for (var i = 0; i < 5; i++) store.RecordConnectRequest(ows, Now.AddDays(-2));
        store.RecordConnectRequest(sony, Now.AddDays(-2));
        store.SetPinned(old.Key, old.Name, true);

        var ranked = BluetoothRanking.Rank(new[] { sony, ows, mouse, keyboard, old }, store.Snapshot(), Now);
        Assert.Equal(new[] { "Old speaker", "MX Anywhere", "Oladance OWS", "WH-1000XM5", "Keychron" }, ranked.Select(r => r.Device.Name));
    }

    [Fact]
    public void Old_connects_decay_so_a_recent_habit_wins()
    {
        var store = new BluetoothUsageStore(null);
        var a = Device(1, "A");
        var b = Device(2, "B");
        for (var i = 0; i < 10; i++) store.RecordConnectRequest(a, Now.AddDays(-120));
        for (var i = 0; i < 3; i++) store.RecordConnectRequest(b, Now.AddDays(-1));
        var ranked = BluetoothRanking.Rank(new[] { a, b }, store.Snapshot(), Now);
        Assert.Equal("B", ranked[0].Device.Name);
        Assert.Equal(0.5, BluetoothRanking.Decayed(1, Now.AddDays(-BluetoothRanking.HalfLifeDays), Now), 6);
    }

    [Fact]
    public void Hidden_devices_are_left_out_unless_asked_and_duplicates_are_dropped()
    {
        var store = new BluetoothUsageStore(null);
        var a = Device(1, "A");
        var b = Device(2, "B");
        store.SetHidden(b.Key, b.Name, true);
        Assert.Equal(new[] { "A" }, BluetoothRanking.Rank(new[] { a, b, a }, store.Snapshot(), Now).Select(r => r.Device.Name));
        var all = BluetoothRanking.Rank(new[] { a, b }, store.Snapshot(), Now, includeHidden: true);
        Assert.Equal(2, all.Count);
        Assert.True(all.Single(r => r.Device.Name == "B").Hidden);
    }

    [Fact]
    public void Observe_counts_a_connection_once_per_transition()
    {
        var store = new BluetoothUsageStore(null);
        var off = Device(1, "WH-1000XM5");
        var on = off with { Connected = true };
        store.Observe(new[] { off }, Now);
        Assert.Equal(0, store.Snapshot()["00:00:00:00:00:01"].ConnectCount);
        store.Observe(new[] { on }, Now.AddMinutes(1));
        store.Observe(new[] { on }, Now.AddMinutes(2));
        store.Observe(new[] { on }, Now.AddMinutes(30));
        Assert.Equal(1, store.Snapshot()["00:00:00:00:00:01"].ConnectCount);
        Assert.Equal(Now.AddMinutes(30), store.Snapshot()["00:00:00:00:00:01"].LastConnectedUtc);
        store.Observe(new[] { off }, Now.AddMinutes(40));
        store.Observe(new[] { on }, Now.AddMinutes(50));
        Assert.Equal(2, store.Snapshot()["00:00:00:00:00:01"].ConnectCount);
    }

    [Fact]
    public void Usage_store_saves_and_reloads_and_ignores_bad_entries()
    {
        var path = TempPath();
        var store = new BluetoothUsageStore(path);
        var sony = Device(0xAABBCCDDEEFF, "WH-1000XM5");
        store.RecordConnectRequest(sony, Now);
        store.SetPinned(sony.Key, sony.Name, true);

        var again = new BluetoothUsageStore(path).Snapshot();
        Assert.True(again.TryGetValue("aa:bb:cc:dd:ee:ff", out var record));
        Assert.Equal(1, record!.ConnectCount);
        Assert.True(record.Pinned);
        Assert.Equal("WH-1000XM5", record.Name);

        File.WriteAllText(path, """{ "version": 1, "devices": { "not-an-address": { "connectCount": 3 }, "AABBCCDDEEFF": { "connectCount": -4, "score": -1 } } }""");
        var cleaned = new BluetoothUsageStore(path).Snapshot();
        Assert.Single(cleaned);
        Assert.Equal(0, cleaned["AA:BB:CC:DD:EE:FF"].ConnectCount);
        Assert.Equal(0, cleaned["AA:BB:CC:DD:EE:FF"].Score);

        File.WriteAllText(path, "{ not json");
        Assert.Empty(new BluetoothUsageStore(path).Snapshot());
    }

    sealed class FakeBackend : IBluetoothBackend
    {
        public readonly Dictionary<ulong, BluetoothDeviceInfo> Devices = new();
        public readonly List<string> Calls = new();
        public Func<BluetoothDeviceInfo, string, BluetoothAttempt>? Behavior;
        public bool ThrowOnEnumerate;

        public IReadOnlyList<BluetoothDeviceInfo> Enumerate()
        {
            if (ThrowOnEnumerate) throw new DllNotFoundException("BluetoothApis.dll");
            return Devices.Values.ToList();
        }

        public BluetoothDeviceInfo? Refresh(ulong address) => Devices.TryGetValue(address, out var d) ? d : null;

        public IReadOnlyList<BluetoothMethod> ConnectMethods(BluetoothDeviceInfo device) =>
            device.IsAudio
                ? new[] { Method("ks-reconnect", device), Method("service-enable", device) }
                : new[] { Method("service-enable", device) };

        public IReadOnlyList<BluetoothMethod> DisconnectMethods(BluetoothDeviceInfo device) =>
            device.IsAudio
                ? new[] { Method("ks-disconnect", device), Method("radio-disconnect", device) }
                : new[] { Method("radio-disconnect", device) };

        BluetoothMethod Method(string name, BluetoothDeviceInfo device) => new(name, () =>
        {
            Calls.Add(name);
            return Behavior?.Invoke(device, name) ?? new BluetoothAttempt(name, false, "no");
        });
    }

    static (BluetoothController, FakeBackend, List<string>) Controller()
    {
        var backend = new FakeBackend();
        var log = new List<string>();
        var controller = new BluetoothController(backend, new BluetoothUsageStore(null), log.Add, () => Now, _ => { })
        {
            SettleTime = TimeSpan.FromSeconds(2),
            PollInterval = TimeSpan.FromMilliseconds(500)
        };
        return (controller, backend, log);
    }

    [Fact]
    public void Toggle_connects_a_disconnected_headset_with_the_first_method_that_works_and_logs_it()
    {
        var (controller, backend, log) = Controller();
        var sony = Device(1, "WH-1000XM5");
        backend.Devices[1] = sony;
        backend.Behavior = (device, method) =>
        {
            if (method == "ks-reconnect") backend.Devices[1] = device with { Connected = true };
            return new BluetoothAttempt(method, true, "");
        };

        var result = controller.Toggle(sony);
        Assert.True(result.WantedConnected);
        Assert.Equal(BluetoothToggleOutcome.Connected, result.Outcome);
        Assert.Equal(new[] { "ks-reconnect" }, backend.Calls);
        Assert.Contains(log, line => line.Contains("connect WH-1000XM5 [00:00:00:00:00:01]"));
        Assert.Contains(log, line => line.Contains("ks-reconnect: accepted"));
        Assert.Equal(1, controller.Usage.Snapshot()["00:00:00:00:00:01"].ConnectCount);
    }

    [Fact]
    public void Toggle_falls_back_when_the_first_method_is_accepted_but_nothing_changes()
    {
        var (controller, backend, log) = Controller();
        var sony = Device(1, "WH-1000XM5", connected: true);
        backend.Devices[1] = sony;
        backend.Behavior = (device, method) =>
        {
            if (method == "radio-disconnect") backend.Devices[1] = device with { Connected = false };
            return new BluetoothAttempt(method, true, "");
        };

        var result = controller.Toggle(sony);
        Assert.False(result.WantedConnected);
        Assert.Equal(BluetoothToggleOutcome.Disconnected, result.Outcome);
        Assert.Equal(new[] { "ks-disconnect", "radio-disconnect" }, backend.Calls);
        Assert.Contains(log, line => line.Contains("ks-disconnect: state did not change"));
    }

    [Fact]
    public void Toggle_reports_pending_when_accepted_but_never_connected_and_failed_when_nothing_accepted()
    {
        var (controller, backend, _) = Controller();
        var mouse = Device(3, "MX Anywhere", 0x002580);
        backend.Devices[3] = mouse;
        backend.Behavior = (_, method) => new BluetoothAttempt(method, true, "");
        Assert.Equal(BluetoothToggleOutcome.Pending, controller.Toggle(mouse).Outcome);

        backend.Calls.Clear();
        backend.Behavior = (_, method) => throw new InvalidOperationException("radio off");
        var failed = controller.Toggle(mouse);
        Assert.Equal(BluetoothToggleOutcome.Failed, failed.Outcome);
        Assert.Single(failed.Attempts);
        Assert.Contains("radio off", failed.Attempts[0].Detail);
    }

    [Fact]
    public void Toggle_uses_the_current_state_not_the_stale_menu_state()
    {
        var (controller, backend, _) = Controller();
        var stale = Device(1, "WH-1000XM5", connected: false);
        backend.Devices[1] = stale with { Connected = true };
        backend.Behavior = (device, method) =>
        {
            backend.Devices[1] = device with { Connected = false };
            return new BluetoothAttempt(method, true, "");
        };
        var result = controller.Toggle(stale);
        Assert.False(result.WantedConnected);
        Assert.Equal(BluetoothToggleOutcome.Disconnected, result.Outcome);
    }

    [Fact]
    public void List_survives_a_backend_error_and_records_connections()
    {
        var (controller, backend, log) = Controller();
        backend.ThrowOnEnumerate = true;
        Assert.Empty(controller.List());
        Assert.Contains(log, line => line.Contains("enumerate failed"));

        backend.ThrowOnEnumerate = false;
        backend.Devices[1] = Device(1, "WH-1000XM5", connected: true);
        backend.Devices[2] = Device(2, "Oladance OWS");
        var rows = controller.List();
        Assert.Equal("WH-1000XM5", rows[0].Device.Name);
        Assert.Equal(1, controller.Usage.Snapshot()["00:00:00:00:00:01"].ConnectCount);
    }

    [Fact]
    public void Labels_show_kind_name_pin_state_and_battery_and_escape_ampersands()
    {
        var row = new RankedBluetoothDevice(
            Device(1, "B&O H95", connected: true) with { Battery = 80 },
            new BluetoothUsageRecord { Pinned = true }, 1);
        Assert.Equal("🎧  B&&O H95 📌 · 已连接 · 电量 80%", BluetoothLabels.Row(row, "已连接", "电量 {0}%"));
        var bare = new RankedBluetoothDevice(Device(0xAABBCCDDEEFF, " ", 0x002580), null, 0);
        Assert.Equal("🖱  AA:BB:CC:DD:EE:FF", BluetoothLabels.Row(bare, "已连接", "电量 {0}%"));
    }

    [Fact]
    public void Settings_default_on_schema_13_and_migration_keeps_an_explicit_off()
    {
        Assert.Equal(13, AppSettings.CurrentSchema);
        Assert.True(AppSettings.CreateDefault().BluetoothQuickConnect);
        Assert.True(new AppSettings().BluetoothQuickConnect);

        var dir = Path.Combine(Path.GetTempPath(), "altpane-tests", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        var missing = Path.Combine(dir, "a.json");
        File.WriteAllText(missing, """{ "version": 12, "dragHoverActivate": false }""");
        var migrated = SettingsStore.Load(missing);
        Assert.True(migrated.Migrated);
        Assert.Equal(13, migrated.Settings.Version);
        Assert.True(migrated.Settings.BluetoothQuickConnect);
        Assert.False(migrated.Settings.DragHoverActivate);

        var off = Path.Combine(dir, "b.json");
        File.WriteAllText(off, """{ "version": 12, "bluetoothQuickConnect": false }""");
        Assert.False(SettingsStore.Load(off).Settings.BluetoothQuickConnect);

        var saved = Path.Combine(dir, "c.json");
        var settings = AppSettings.CreateDefault();
        settings.BluetoothQuickConnect = false;
        SettingsStore.Save(saved, settings);
        var reloaded = SettingsStore.Load(saved);
        Assert.False(reloaded.Migrated);
        Assert.False(reloaded.Settings.BluetoothQuickConnect);
    }
}
