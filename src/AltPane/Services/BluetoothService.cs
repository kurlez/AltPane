using AltPane.Core.Bluetooth;
using AltPane.Core.Localization;
using AltPane.Core.Models;

namespace AltPane;

/// <summary>
/// Owns the 「蓝牙设备」 list: ranking, toggling in the background, and a slow timer that notices
/// connections made outside AltPane so the list learns which devices are used most.
/// </summary>
internal sealed class BluetoothService : IDisposable
{
    readonly Func<AppSettings> _settings;
    readonly Action<string> _notify;
    readonly WindowsBluetoothBackend _backend = new();
    readonly BluetoothController _controller;
    readonly HashSet<ulong> _busy = new();
    Timer? _observer;
    bool _disposed;

    public BluetoothService(Func<AppSettings> settings, Action<string> notify)
    {
        _settings = settings;
        _notify = notify;
        _controller = new BluetoothController(_backend, new BluetoothUsageStore(BluetoothUsageStore.DefaultPath()), AppLog.Info);
    }

    public bool Enabled => _settings().BluetoothQuickConnect;

    /// <summary>True when the last check found no Bluetooth radio (off, missing, or the API failed to load).</summary>
    public bool RadioMissing { get; private set; }

    public void ApplySettings()
    {
        if (_disposed) return;
        if (Enabled && _observer is null)
            _observer = new Timer(_ => Observe(), null, TimeSpan.FromSeconds(45), TimeSpan.FromMinutes(3));
        else if (!Enabled && _observer is not null)
        {
            _observer.Dispose();
            _observer = null;
        }
    }

    public IReadOnlyList<RankedBluetoothDevice> List(bool includeHidden = false)
    {
        try
        {
            RadioMissing = !WindowsBluetoothBackend.HasRadio();
            return _controller.List(includeHidden);
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            RadioMissing = true;
            return Array.Empty<RankedBluetoothDevice>();
        }
    }

    public bool IsBusy(ulong address)
    {
        lock (_busy) return _busy.Contains(address);
    }

    public void SetPinned(BluetoothDeviceInfo device, bool pinned) => _controller.Usage.SetPinned(device.Key, device.Name, pinned);
    public void SetHidden(BluetoothDeviceInfo device, bool hidden) => _controller.Usage.SetHidden(device.Key, device.Name, hidden);

    public void Toggle(BluetoothDeviceInfo device)
    {
        lock (_busy)
        {
            if (!_busy.Add(device.Address)) return;
        }
        var loc = Localizer.Current;
        var name = device.DisplayName;
        _notify(loc.Format(device.Connected ? "tray.bluetooth.disconnecting" : "tray.bluetooth.connecting", name));
        Task.Run(() =>
        {
            try
            {
                var result = _controller.Toggle(device);
                var key = result.Outcome switch
                {
                    BluetoothToggleOutcome.Connected => "tray.bluetooth.done.connected",
                    BluetoothToggleOutcome.Disconnected => "tray.bluetooth.done.disconnected",
                    BluetoothToggleOutcome.Pending => result.WantedConnected ? "tray.bluetooth.pending.connect" : "tray.bluetooth.pending.disconnect",
                    _ => result.WantedConnected ? "tray.bluetooth.failed.connect" : "tray.bluetooth.failed.disconnect"
                };
                if (!_disposed) _notify(loc.Format(key, name));
            }
            catch (Exception ex)
            {
                AppLog.Error(ex);
            }
            finally
            {
                lock (_busy) _busy.Remove(device.Address);
            }
        });
    }

    public static void OpenWindowsSettings()
    {
        try
        {
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("ms-settings:bluetooth") { UseShellExecute = true });
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
    }

    void Observe()
    {
        if (_disposed || !Enabled) return;
        try { _controller.ObserveOnly(); }
        catch (Exception ex) { AppLog.Error(ex); }
    }

    public void Dispose()
    {
        _disposed = true;
        _observer?.Dispose();
        _observer = null;
    }
}
