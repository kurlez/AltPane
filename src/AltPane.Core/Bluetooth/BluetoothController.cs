namespace AltPane.Core.Bluetooth;

/// <summary>The outcome of one connect or disconnect attempt by one method.</summary>
public readonly record struct BluetoothAttempt(string Method, bool Accepted, string Detail);

/// <summary>One way to connect or disconnect, tried in order until the state changes.</summary>
public sealed record BluetoothMethod(string Name, Func<BluetoothAttempt> Run);

/// <summary>
/// The radio. The Windows implementation lives in the app; tests use a fake.
/// The method lists are tried in order: when a method is accepted the controller waits for the
/// state to change, and moves to the next method only when it did not. No method unpairs.
/// </summary>
public interface IBluetoothBackend
{
    IReadOnlyList<BluetoothDeviceInfo> Enumerate();
    BluetoothDeviceInfo? Refresh(ulong address);
    IReadOnlyList<BluetoothMethod> ConnectMethods(BluetoothDeviceInfo device);
    IReadOnlyList<BluetoothMethod> DisconnectMethods(BluetoothDeviceInfo device);
}

public enum BluetoothToggleOutcome
{
    Connected,
    Disconnected,
    /// <summary>A method accepted the request but the state did not change before the wait ended.</summary>
    Pending,
    Failed
}

public sealed record BluetoothToggleResult(
    BluetoothDeviceInfo Device,
    bool WantedConnected,
    BluetoothToggleOutcome Outcome,
    IReadOnlyList<BluetoothAttempt> Attempts);

/// <summary>
/// Lists ranked devices and toggles one: connected becomes disconnected and the other way round.
/// Every attempt is written to the log callback. Waits are injected so tests do not sleep.
/// </summary>
public sealed class BluetoothController
{
    readonly IBluetoothBackend _backend;
    readonly BluetoothUsageStore _usage;
    readonly Action<string> _log;
    readonly Func<DateTime> _now;
    readonly Action<TimeSpan> _sleep;

    public BluetoothController(IBluetoothBackend backend, BluetoothUsageStore usage, Action<string> log,
        Func<DateTime>? nowUtc = null, Action<TimeSpan>? sleep = null)
    {
        _backend = backend;
        _usage = usage;
        _log = log;
        _now = nowUtc ?? (() => DateTime.UtcNow);
        _sleep = sleep ?? Thread.Sleep;
    }

    public BluetoothUsageStore Usage => _usage;
    /// <summary>How long to wait for the state to change after each accepted method.</summary>
    public TimeSpan SettleTime { get; init; } = TimeSpan.FromSeconds(6);
    public TimeSpan PollInterval { get; init; } = TimeSpan.FromMilliseconds(500);

    /// <summary>Enumerates, records what it saw, and ranks. Never throws; an error gives an empty list.</summary>
    public IReadOnlyList<RankedBluetoothDevice> List(bool includeHidden = false)
    {
        IReadOnlyList<BluetoothDeviceInfo> devices;
        try
        {
            devices = _backend.Enumerate();
        }
        catch (Exception ex)
        {
            _log("Bluetooth: enumerate failed: " + ex.Message);
            return Array.Empty<RankedBluetoothDevice>();
        }
        var now = _now();
        _usage.Observe(devices, now);
        return BluetoothRanking.Rank(devices, _usage.Snapshot(), now, includeHidden);
    }

    /// <summary>Records connects that happened outside AltPane. Cheap; used by a slow timer.</summary>
    public void ObserveOnly()
    {
        try { _usage.Observe(_backend.Enumerate(), _now()); }
        catch (Exception ex) { _log("Bluetooth: observe failed: " + ex.Message); }
    }

    public BluetoothToggleResult Toggle(BluetoothDeviceInfo device)
    {
        var current = SafeRefresh(device.Address) ?? device;
        var connect = !current.Connected;
        var name = $"{current.DisplayName} [{current.Key}]";
        _log($"Bluetooth: {(connect ? "connect" : "disconnect")} {name}, kind {current.Kind}, audio {current.IsAudio}.");

        IReadOnlyList<BluetoothMethod> methods;
        try
        {
            methods = connect ? _backend.ConnectMethods(current) : _backend.DisconnectMethods(current);
        }
        catch (Exception ex)
        {
            _log("Bluetooth:   no methods: " + ex.Message);
            methods = Array.Empty<BluetoothMethod>();
        }
        if (connect) _usage.RecordConnectRequest(current, _now());

        var attempts = new List<BluetoothAttempt>();
        var accepted = false;
        var latest = current;
        foreach (var method in methods)
        {
            BluetoothAttempt attempt;
            try { attempt = method.Run(); }
            catch (Exception ex) { attempt = new BluetoothAttempt(method.Name, false, ex.Message); }
            if (string.IsNullOrEmpty(attempt.Method)) attempt = attempt with { Method = method.Name };
            attempts.Add(attempt);
            _log($"Bluetooth:   {attempt.Method}: {(attempt.Accepted ? "accepted" : "failed")}{(attempt.Detail.Length > 0 ? " — " + attempt.Detail : "")}");
            if (!attempt.Accepted) continue;
            accepted = true;
            var waited = TimeSpan.Zero;
            while (waited < SettleTime)
            {
                _sleep(PollInterval);
                waited += PollInterval;
                latest = SafeRefresh(current.Address) ?? latest;
                if (latest.Connected == connect) break;
            }
            if (latest.Connected == connect) break;
            _log($"Bluetooth:   {attempt.Method}: state did not change within {SettleTime.TotalSeconds:0.#} s.");
        }

        BluetoothToggleOutcome outcome;
        if (latest.Connected == connect && accepted)
            outcome = connect ? BluetoothToggleOutcome.Connected : BluetoothToggleOutcome.Disconnected;
        else if (accepted)
            outcome = BluetoothToggleOutcome.Pending;
        else
            outcome = BluetoothToggleOutcome.Failed;
        _log($"Bluetooth: {name} -> {outcome} (connected now: {latest.Connected}).");
        try { _usage.Observe(new[] { latest }, _now()); } catch { }
        return new BluetoothToggleResult(latest, connect, outcome, attempts);
    }

    BluetoothDeviceInfo? SafeRefresh(ulong address)
    {
        try { return _backend.Refresh(address); }
        catch (Exception ex)
        {
            _log("Bluetooth: refresh failed: " + ex.Message);
            return null;
        }
    }
}

/// <summary>Menu text for one device, e.g. "🎧 WH-1000XM5 · 已连接 · 80%".</summary>
public static class BluetoothLabels
{
    public static string Glyph(BluetoothDeviceKind kind) => kind switch
    {
        BluetoothDeviceKind.Headphones => "🎧",
        BluetoothDeviceKind.Speaker => "🔊",
        BluetoothDeviceKind.Microphone => "🎤",
        BluetoothDeviceKind.Keyboard => "⌨",
        BluetoothDeviceKind.Mouse => "🖱",
        BluetoothDeviceKind.Gamepad => "🎮",
        BluetoothDeviceKind.Phone => "📱",
        BluetoothDeviceKind.Computer => "💻",
        BluetoothDeviceKind.Wearable => "⌚",
        _ => "ᛒ"
    };

    public static string Row(RankedBluetoothDevice row, string connected, string batteryFormat)
    {
        var device = row.Device;
        var text = Glyph(device.Kind) + "  " + Escape(device.DisplayName);
        if (row.Pinned) text += " 📌";
        if (device.Connected) text += " · " + connected;
        if (device.Battery is { } battery and >= 0 and <= 100)
            text += " · " + string.Format(System.Globalization.CultureInfo.CurrentCulture, batteryFormat, battery);
        return text;
    }

    /// <summary>A menu item treats '&amp;' as a mnemonic marker. Double it so names show as written.</summary>
    public static string Escape(string text) => text.Replace("&", "&&", StringComparison.Ordinal);
}
