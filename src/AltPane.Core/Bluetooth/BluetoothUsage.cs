using System.Text.Json;
using System.Text.Json.Serialization;

namespace AltPane.Core.Bluetooth;

/// <summary>What AltPane remembers about one device. Stored by address in bluetooth.json.</summary>
public sealed class BluetoothUsageRecord
{
    public string Name { get; set; } = "";
    /// <summary>Times AltPane saw the device go from disconnected to connected, or connected it.</summary>
    public int ConnectCount { get; set; }
    /// <summary>Decayed connect score at <see cref="ScoreUtc"/>. Half-life <see cref="BluetoothRanking.HalfLifeDays"/>.</summary>
    public double Score { get; set; }
    public DateTime ScoreUtc { get; set; }
    public DateTime? LastConnectedUtc { get; set; }
    /// <summary>The state at the last observation, so a later observation can see a new connection.</summary>
    public bool WasConnected { get; set; }
    public bool Pinned { get; set; }
    public bool Hidden { get; set; }
}

public sealed class BluetoothUsageData
{
    public int Version { get; set; } = 1;
    public Dictionary<string, BluetoothUsageRecord> Devices { get; set; } = new(StringComparer.OrdinalIgnoreCase);
}

/// <summary>
/// Remembers how often and how recently each paired device was connected, plus pin and hide.
/// Thread-safe. Nothing here talks to the radio; callers report what they observed.
/// </summary>
public sealed class BluetoothUsageStore
{
    static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
    };

    readonly object _gate = new();
    readonly string? _path;
    BluetoothUsageData _data;

    public BluetoothUsageStore(string? path)
    {
        _path = path;
        _data = Read(path);
    }

    public static string DefaultPath() =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "AltPane", "bluetooth.json");

    public IReadOnlyDictionary<string, BluetoothUsageRecord> Snapshot()
    {
        lock (_gate)
        {
            var copy = new Dictionary<string, BluetoothUsageRecord>(StringComparer.OrdinalIgnoreCase);
            foreach (var (key, value) in _data.Devices)
                copy[key] = Clone(value);
            return copy;
        }
    }

    /// <summary>
    /// Records the current state of every listed device. A device that is connected now and was not
    /// connected at the previous observation counts as one connect. The first observation of a device
    /// that is already connected also counts once. Returns true when something changed.
    /// </summary>
    public bool Observe(IEnumerable<BluetoothDeviceInfo> devices, DateTime nowUtc)
    {
        var changed = false;
        lock (_gate)
        {
            foreach (var device in devices)
            {
                var record = Get(device);
                if (!string.IsNullOrWhiteSpace(device.Name) && record.Name != device.Name)
                {
                    record.Name = device.Name;
                    changed = true;
                }
                if (device.Connected && !record.WasConnected)
                {
                    Bump(record, nowUtc);
                    changed = true;
                }
                else if (device.Connected && record.LastConnectedUtc is { } last && nowUtc - last > TimeSpan.FromMinutes(10))
                {
                    // Still connected: keep the recency fresh, without counting another connect.
                    record.LastConnectedUtc = nowUtc;
                    changed = true;
                }
                if (record.WasConnected != device.Connected)
                {
                    record.WasConnected = device.Connected;
                    changed = true;
                }
            }
        }
        if (changed) Save();
        return changed;
    }

    /// <summary>The user asked AltPane to connect this device. Counts as a use even if the radio is slow.</summary>
    public void RecordConnectRequest(BluetoothDeviceInfo device, DateTime nowUtc)
    {
        lock (_gate)
        {
            var record = Get(device);
            Bump(record, nowUtc);
            record.WasConnected = true;
        }
        Save();
    }

    public void SetPinned(string key, string name, bool pinned)
    {
        lock (_gate) Get(key, name).Pinned = pinned;
        Save();
    }

    public void SetHidden(string key, string name, bool hidden)
    {
        lock (_gate) Get(key, name).Hidden = hidden;
        Save();
    }

    public void Save()
    {
        if (_path is null) return;
        string json;
        lock (_gate) json = JsonSerializer.Serialize(_data, Options);
        try
        {
            var directory = Path.GetDirectoryName(_path);
            if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);
            var temporary = _path + ".tmp";
            File.WriteAllText(temporary, json);
            File.Move(temporary, _path, overwrite: true);
        }
        catch
        {
            // Usage is a ranking hint. A failed write must not break the menu.
        }
    }

    public static BluetoothUsageData Read(string? path)
    {
        try
        {
            if (path is null || !File.Exists(path)) return new BluetoothUsageData();
            var data = JsonSerializer.Deserialize<BluetoothUsageData>(File.ReadAllText(path), Options) ?? new BluetoothUsageData();
            var devices = new Dictionary<string, BluetoothUsageRecord>(StringComparer.OrdinalIgnoreCase);
            foreach (var (key, value) in data.Devices ?? new())
            {
                if (value is null || !BluetoothAddress.TryParse(key, out var address)) continue;
                if (value.ConnectCount < 0) value.ConnectCount = 0;
                if (double.IsNaN(value.Score) || double.IsInfinity(value.Score) || value.Score < 0) value.Score = 0;
                value.Name ??= "";
                devices[BluetoothAddress.Format(address)] = value;
            }
            data.Devices = devices;
            return data;
        }
        catch
        {
            return new BluetoothUsageData();
        }
    }

    BluetoothUsageRecord Get(BluetoothDeviceInfo device) => Get(device.Key, device.Name);

    BluetoothUsageRecord Get(string key, string name)
    {
        if (BluetoothAddress.TryParse(key, out var address)) key = BluetoothAddress.Format(address);
        if (!_data.Devices.TryGetValue(key, out var record))
        {
            record = new BluetoothUsageRecord { Name = name ?? "" };
            _data.Devices[key] = record;
        }
        return record;
    }

    static void Bump(BluetoothUsageRecord record, DateTime nowUtc)
    {
        record.Score = BluetoothRanking.Decayed(record.Score, record.ScoreUtc, nowUtc) + 1;
        record.ScoreUtc = nowUtc;
        record.ConnectCount++;
        record.LastConnectedUtc = nowUtc;
    }

    static BluetoothUsageRecord Clone(BluetoothUsageRecord r) => new()
    {
        Name = r.Name,
        ConnectCount = r.ConnectCount,
        Score = r.Score,
        ScoreUtc = r.ScoreUtc,
        LastConnectedUtc = r.LastConnectedUtc,
        WasConnected = r.WasConnected,
        Pinned = r.Pinned,
        Hidden = r.Hidden
    };
}

public sealed record RankedBluetoothDevice(BluetoothDeviceInfo Device, BluetoothUsageRecord? Usage, double Score)
{
    public bool Pinned => Usage?.Pinned == true;
    public bool Hidden => Usage?.Hidden == true;
}

/// <summary>
/// Order for the 「蓝牙设备」 list: pinned first, then connected, then by decayed connect count
/// (14-day half-life) with a small recency bonus, then by the system's last-used time, then by name.
/// Hidden devices are left out unless <paramref name="includeHidden"/> is set.
/// </summary>
public static class BluetoothRanking
{
    public const double HalfLifeDays = 14;

    public static double Decayed(double score, DateTime fromUtc, DateTime nowUtc)
    {
        if (score <= 0) return 0;
        var days = (nowUtc - fromUtc).TotalDays;
        if (days <= 0) return score;
        return score * Math.Pow(0.5, days / HalfLifeDays);
    }

    public static double ScoreOf(BluetoothUsageRecord? usage, DateTime nowUtc)
    {
        if (usage is null) return 0;
        var score = Decayed(usage.Score, usage.ScoreUtc, nowUtc);
        if (usage.LastConnectedUtc is { } last)
        {
            var hours = Math.Max(0, (nowUtc - last).TotalHours);
            score += 2.0 / (1.0 + hours / 24.0);
        }
        return score;
    }

    public static IReadOnlyList<RankedBluetoothDevice> Rank(
        IEnumerable<BluetoothDeviceInfo> devices,
        IReadOnlyDictionary<string, BluetoothUsageRecord> usage,
        DateTime nowUtc,
        bool includeHidden = false)
    {
        var seen = new HashSet<ulong>();
        var list = new List<RankedBluetoothDevice>();
        foreach (var device in devices)
        {
            if (!seen.Add(device.Address)) continue;
            usage.TryGetValue(device.Key, out var record);
            if (record?.Hidden == true && !includeHidden) continue;
            list.Add(new RankedBluetoothDevice(device, record, ScoreOf(record, nowUtc)));
        }

        list.Sort((a, b) =>
        {
            var c = b.Pinned.CompareTo(a.Pinned);
            if (c != 0) return c;
            c = b.Device.Connected.CompareTo(a.Device.Connected);
            if (c != 0) return c;
            c = b.Score.CompareTo(a.Score);
            if (c != 0) return c;
            c = Nullable.Compare(b.Device.LastUsedUtc, a.Device.LastUsedUtc);
            if (c != 0) return c;
            c = string.Compare(a.Device.DisplayName, b.Device.DisplayName, StringComparison.CurrentCultureIgnoreCase);
            return c != 0 ? c : a.Device.Address.CompareTo(b.Device.Address);
        });
        return list;
    }
}
