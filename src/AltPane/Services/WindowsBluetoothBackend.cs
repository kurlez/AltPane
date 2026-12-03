using System.ComponentModel;
using System.Runtime.InteropServices;
using AltPane.Core.Bluetooth;
using static AltPane.BluetoothNative;

namespace AltPane;

/// <summary>
/// Classic Bluetooth through the Win32 Bluetooth API, without elevation.
/// Lists remembered (paired) devices. Audio devices connect and disconnect through the
/// Bluetooth audio driver's one-shot KS properties, the same request the Windows sound
/// flyout's Connect button sends; other devices use the service-state and radio IOCTL paths.
/// Bluetooth LE devices are not listed: the classic API does not return them.
/// No method here removes a pairing.
/// </summary>
internal sealed class WindowsBluetoothBackend : IBluetoothBackend
{
    const int ErrorNoMoreItems = 259;
    readonly object _gate = new();
    DeviceTree? _tree;
    DateTime _treeUtc;

    public static bool HasRadio()
    {
        try
        {
            var radios = Radios();
            foreach (var radio in radios) CloseHandle(radio);
            return radios.Count > 0;
        }
        catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException)
        {
            return false;
        }
    }

    public IReadOnlyList<BluetoothDeviceInfo> Enumerate()
    {
        var raw = Find();
        DeviceTree? tree = null;
        try { tree = Tree(maxAge: TimeSpan.FromSeconds(20)); }
        catch (Exception ex) { AppLog.Info("Bluetooth: device tree failed: " + ex.Message); }
        var list = new List<BluetoothDeviceInfo>(raw.Count);
        foreach (var info in raw)
        {
            var device = ToDevice(info);
            if (tree?.BatteryFor(info.Address) is { } battery)
                device = device with { Battery = battery };
            list.Add(device);
        }
        return list;
    }

    public BluetoothDeviceInfo? Refresh(ulong address)
    {
        foreach (var info in Find())
        {
            if ((info.Address & BluetoothAddress.Mask) == (address & BluetoothAddress.Mask))
                return ToDevice(info);
        }
        return null;
    }

    public IReadOnlyList<BluetoothMethod> ConnectMethods(BluetoothDeviceInfo device)
    {
        var list = new List<BluetoothMethod>();
        if (device.IsAudio)
            list.Add(new BluetoothMethod("KS ONESHOT_RECONNECT", () => KsOneShot(device, KsPropertyOneshotReconnect)));
        list.Add(new BluetoothMethod("BluetoothSetServiceState(enable)", () => EnableServices(device)));
        return list;
    }

    public IReadOnlyList<BluetoothMethod> DisconnectMethods(BluetoothDeviceInfo device)
    {
        var list = new List<BluetoothMethod>();
        if (device.IsAudio)
            list.Add(new BluetoothMethod("KS ONESHOT_DISCONNECT", () => KsOneShot(device, KsPropertyOneshotDisconnect)));
        list.Add(new BluetoothMethod("IOCTL_BTH_DISCONNECT_DEVICE", () => RadioDisconnect(device)));
        return list;
    }

    static BluetoothDeviceInfo ToDevice(DeviceInfo info) => new()
    {
        Address = info.Address & BluetoothAddress.Mask,
        Name = info.szName ?? "",
        ClassOfDevice = info.ulClassofDevice,
        Connected = info.fConnected != 0,
        LastUsedUtc = info.stLastUsed.ToUtc()
    };

    static List<DeviceInfo> Find()
    {
        var result = new List<DeviceInfo>();
        var search = new DeviceSearchParams
        {
            dwSize = (uint)Marshal.SizeOf<DeviceSearchParams>(),
            fReturnAuthenticated = 1,
            fReturnRemembered = 1,
            fReturnConnected = 1,
            fReturnUnknown = 0,
            fIssueInquiry = 0,
            cTimeoutMultiplier = 0,
            hRadio = 0
        };
        var info = DeviceInfo.Create();
        var find = BluetoothFindFirstDevice(ref search, ref info);
        if (find == 0)
        {
            var error = Marshal.GetLastWin32Error();
            if (error != ErrorNoMoreItems && error != 0)
                AppLog.Info($"Bluetooth: BluetoothFindFirstDevice error {error} ({new Win32Exception(error).Message}).");
            return result;
        }
        try
        {
            var seen = new HashSet<ulong>();
            do
            {
                // Remembered is a paired device. A connected but unpaired one is not offered.
                if (info.fRemembered != 0 && seen.Add(info.Address & BluetoothAddress.Mask))
                    result.Add(info);
                info = DeviceInfo.Create();
            }
            while (BluetoothFindNextDevice(find, ref info));
        }
        finally
        {
            BluetoothFindDeviceClose(find);
        }
        return result;
    }

    static List<nint> Radios()
    {
        var radios = new List<nint>();
        var search = new FindRadioParams { dwSize = (uint)Marshal.SizeOf<FindRadioParams>() };
        var find = BluetoothFindFirstRadio(ref search, out var radio);
        if (find == 0) return radios;
        try
        {
            radios.Add(radio);
            while (BluetoothFindNextRadio(find, out radio))
                radios.Add(radio);
        }
        finally
        {
            BluetoothFindRadioClose(find);
        }
        return radios;
    }

    static BluetoothAttempt RadioDisconnect(BluetoothDeviceInfo device)
    {
        var radios = Radios();
        if (radios.Count == 0) return new BluetoothAttempt("", false, "no Bluetooth radio");
        var details = new List<string>();
        var ok = false;
        try
        {
            foreach (var radio in radios)
            {
                var address = device.Address;
                if (DeviceIoControl(radio, IoctlBthDisconnectDevice, ref address, sizeof(ulong), 0, 0, out _, 0))
                {
                    ok = true;
                    details.Add("radio ok");
                    break;
                }
                var error = Marshal.GetLastWin32Error();
                details.Add($"radio error {error} ({new Win32Exception(error).Message})");
            }
        }
        finally
        {
            foreach (var radio in radios) CloseHandle(radio);
        }
        return new BluetoothAttempt("", ok, string.Join("; ", details));
    }

    static BluetoothAttempt EnableServices(BluetoothDeviceInfo device)
    {
        var radios = Radios();
        if (radios.Count == 0) return new BluetoothAttempt("", false, "no Bluetooth radio");
        try
        {
            var info = DeviceInfo.Create(device.Address);
            var radio = radios[0];
            foreach (var candidate in radios)
            {
                var probe = DeviceInfo.Create(device.Address);
                if (BluetoothGetDeviceInfo(candidate, ref probe) == 0)
                {
                    radio = candidate;
                    info = probe;
                    break;
                }
            }

            var services = InstalledServices(radio, ref info);
            var wanted = device.IsAudio
                ? new[] { AudioSink, HandsFree, Headset }
                : new[] { HumanInterfaceDevice };
            var targets = services.Where(s => wanted.Contains(s)).ToList();
            if (targets.Count == 0)
                targets = services.Count > 0 ? services : wanted.ToList();

            var details = new List<string>();
            var ok = false;
            foreach (var service in targets)
            {
                var guid = service;
                var code = BluetoothSetServiceState(radio, ref info, ref guid, ServiceEnable);
                details.Add($"{Short(service)}={(code == 0 ? "ok" : code + " " + new Win32Exception((int)code).Message)}");
                if (code == 0) ok = true;
            }
            return new BluetoothAttempt("", ok, string.Join(", ", details));
        }
        finally
        {
            foreach (var radio in radios) CloseHandle(radio);
        }
    }

    static List<Guid> InstalledServices(nint radio, ref DeviceInfo info)
    {
        uint count = 0;
        BluetoothEnumerateInstalledServices(radio, ref info, ref count, null);
        if (count == 0 || count > 64) return new List<Guid>();
        var buffer = new Guid[count];
        if (BluetoothEnumerateInstalledServices(radio, ref info, ref count, buffer) != 0) return new List<Guid>();
        return buffer.Take((int)Math.Min(count, (uint)buffer.Length)).ToList();
    }

    static string Short(Guid service)
    {
        var bytes = service.ToByteArray();
        var tail = ServiceGuid(0).ToByteArray().AsSpan(4).SequenceEqual(bytes.AsSpan(4));
        return tail ? "0x" + BitConverter.ToUInt32(bytes, 0).ToString("X4") : service.ToString();
    }

    BluetoothAttempt KsOneShot(BluetoothDeviceInfo device, uint property)
    {
        DeviceTree tree;
        try { tree = Tree(maxAge: TimeSpan.Zero); }
        catch (Exception ex) { return new BluetoothAttempt("", false, "device tree: " + ex.Message); }
        var container = tree.ContainerFor(device.Address);
        var filters = AudioFilters(device.Address, container);
        if (filters.Count == 0)
            return new BluetoothAttempt("", false, "no Bluetooth audio KS filter for this device" + (container is null ? " (no container)" : ""));

        var details = new List<string>();
        var ok = false;
        foreach (var path in filters)
        {
            var handle = Open(path, out var openError);
            if (handle is null)
            {
                details.Add($"open error {openError}");
                continue;
            }
            using (handle)
            {
                var request = new KsProperty { Set = KsPropSetIdBtAudio, Id = property, Flags = KsPropertyTypeGet };
                if (DeviceIoControl(handle, IoctlKsProperty, ref request, (uint)Marshal.SizeOf<KsProperty>(), 0, 0, out _, 0))
                {
                    ok = true;
                    details.Add("ok");
                }
                else
                {
                    var error = Marshal.GetLastWin32Error();
                    details.Add($"error {error} ({new Win32Exception(error).Message})");
                }
            }
        }
        return new BluetoothAttempt("", ok, $"{filters.Count} filter(s): {string.Join(", ", details)}");
    }

    static Microsoft.Win32.SafeHandles.SafeFileHandle? Open(string path, out int error)
    {
        error = 0;
        foreach (var access in new[] { GenericRead | GenericWrite, GenericRead, 0u })
        {
            var handle = CreateFileW(path, access, FileShareRead | FileShareWrite, 0, OpenExisting, 0, 0);
            if (!handle.IsInvalid) return handle;
            error = Marshal.GetLastWin32Error();
            handle.Dispose();
        }
        return null;
    }

    /// <summary>KS audio filters that belong to the device: by address in the path or instance id, or by container id.</summary>
    static List<string> AudioFilters(ulong address, Guid? container)
    {
        var result = new List<string>();
        var category = KsCategoryAudio;
        var set = SetupDiGetClassDevsW(ref category, null, 0, DigcfPresent | DigcfDeviceInterface);
        if (set == 0 || set == -1) return result;
        try
        {
            for (uint i = 0; ; i++)
            {
                var data = new SpDeviceInterfaceData { cbSize = (uint)Marshal.SizeOf<SpDeviceInterfaceData>() };
                if (!SetupDiEnumDeviceInterfaces(set, 0, ref category, i, ref data)) break;
                var devinfo = new SpDevinfoData { cbSize = (uint)Marshal.SizeOf<SpDevinfoData>() };
                var path = InterfacePath(set, ref data, ref devinfo);
                if (path is null) continue;
                var instance = InstanceId(set, ref devinfo) ?? "";
                if (!instance.StartsWith("BTH", StringComparison.OrdinalIgnoreCase)
                    && !path.Contains("bth", StringComparison.OrdinalIgnoreCase))
                    continue;
                var match = BluetoothAddress.Mentions(path, address) || BluetoothAddress.Mentions(instance, address);
                if (!match && container is { } wanted && ContainerOf(set, ref devinfo) == wanted)
                    match = true;
                if (match) result.Add(path);
            }
        }
        finally
        {
            SetupDiDestroyDeviceInfoList(set);
        }
        return result;
    }

    static string? InterfacePath(nint set, ref SpDeviceInterfaceData data, ref SpDevinfoData devinfo)
    {
        SetupDiGetDeviceInterfaceDetailW(set, ref data, 0, 0, out var required, ref devinfo);
        if (required == 0 || required > 32 * 1024) return null;
        var buffer = Marshal.AllocHGlobal((int)required);
        try
        {
            // SP_DEVICE_INTERFACE_DETAIL_DATA_W.cbSize is 8 on 64-bit, 6 on 32-bit; the path starts at offset 4.
            Marshal.WriteInt32(buffer, IntPtr.Size == 8 ? 8 : 6);
            if (!SetupDiGetDeviceInterfaceDetailW(set, ref data, buffer, required, out _, ref devinfo)) return null;
            return Marshal.PtrToStringUni(buffer + 4);
        }
        finally
        {
            Marshal.FreeHGlobal(buffer);
        }
    }

    static string? InstanceId(nint set, ref SpDevinfoData devinfo)
    {
        var buffer = new char[512];
        if (!SetupDiGetDeviceInstanceIdW(set, ref devinfo, buffer, (uint)buffer.Length, out var required)) return null;
        var length = Array.IndexOf(buffer, '\0');
        return new string(buffer, 0, length < 0 ? (int)Math.Min(required, (uint)buffer.Length) : length);
    }

    static Guid? ContainerOf(nint set, ref SpDevinfoData devinfo)
    {
        var key = ContainerIdKey;
        var buffer = new byte[16];
        if (!SetupDiGetDevicePropertyW(set, ref devinfo, ref key, out _, buffer, 16, out var required, 0) || required != 16)
            return null;
        var guid = new Guid(buffer);
        return guid == Guid.Empty ? null : guid;
    }

    static int? BatteryOf(nint set, ref SpDevinfoData devinfo)
    {
        var key = BatteryKey;
        var buffer = new byte[8];
        if (!SetupDiGetDevicePropertyW(set, ref devinfo, ref key, out _, buffer, (uint)buffer.Length, out var required, 0) || required < 1)
            return null;
        int value = buffer[0];
        return value is >= 0 and <= 100 ? value : null;
    }

    DeviceTree Tree(TimeSpan maxAge)
    {
        lock (_gate)
        {
            if (_tree is not null && DateTime.UtcNow - _treeUtc <= maxAge) return _tree;
        }
        var tree = DeviceTree.Read();
        lock (_gate)
        {
            _tree = tree;
            _treeUtc = DateTime.UtcNow;
        }
        return tree;
    }

    /// <summary>Bluetooth device nodes: which container each address is in, and any battery level in that container.</summary>
    sealed class DeviceTree
    {
        readonly List<(string Instance, Guid? Container, int? Battery)> _nodes = new();

        public static DeviceTree Read()
        {
            var tree = new DeviceTree();
            var set = SetupDiGetClassDevsW(0, null, 0, DigcfAllClasses | DigcfPresent);
            if (set == 0 || set == -1) return tree;
            try
            {
                for (uint i = 0; ; i++)
                {
                    var devinfo = new SpDevinfoData { cbSize = (uint)Marshal.SizeOf<SpDevinfoData>() };
                    if (!SetupDiEnumDeviceInfo(set, i, ref devinfo)) break;
                    var instance = InstanceId(set, ref devinfo);
                    if (instance is null || !instance.StartsWith("BTH", StringComparison.OrdinalIgnoreCase)) continue;
                    tree._nodes.Add((instance, ContainerOf(set, ref devinfo), BatteryOf(set, ref devinfo)));
                }
            }
            finally
            {
                SetupDiDestroyDeviceInfoList(set);
            }
            return tree;
        }

        public Guid? ContainerFor(ulong address)
        {
            foreach (var node in _nodes)
            {
                if (node.Container is not null && BluetoothAddress.Mentions(node.Instance, address))
                    return node.Container;
            }
            return null;
        }

        public int? BatteryFor(ulong address)
        {
            var container = ContainerFor(address);
            foreach (var node in _nodes)
            {
                if (node.Battery is null) continue;
                if (BluetoothAddress.Mentions(node.Instance, address) || container is not null && node.Container == container)
                    return node.Battery;
            }
            return null;
        }
    }
}
