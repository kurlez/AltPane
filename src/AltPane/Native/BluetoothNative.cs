using System.Runtime.InteropServices;

namespace AltPane;

/// <summary>
/// Win32 Bluetooth, SetupAPI and kernel-streaming declarations for the 「蓝牙设备」 list.
/// Everything here works for a standard user; nothing needs elevation.
/// </summary>
internal static class BluetoothNative
{
    const string Bth = "BluetoothApis.dll";

    [StructLayout(LayoutKind.Sequential)]
    public struct SystemTime
    {
        public ushort Year, Month, DayOfWeek, Day, Hour, Minute, Second, Milliseconds;

        public DateTime? ToUtc()
        {
            if (Year < 1601 || Month is < 1 or > 12 || Day is < 1 or > 31) return null;
            try { return new DateTime(Year, Month, Day, Hour, Minute, Second, Milliseconds, DateTimeKind.Utc); }
            catch { return null; }
        }
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct DeviceInfo
    {
        public uint dwSize;
        public ulong Address;
        public uint ulClassofDevice;
        public int fConnected;
        public int fRemembered;
        public int fAuthenticated;
        public SystemTime stLastSeen;
        public SystemTime stLastUsed;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 248)]
        public string szName;

        public static DeviceInfo Create(ulong address = 0) => new()
        {
            dwSize = (uint)Marshal.SizeOf<DeviceInfo>(),
            Address = address,
            szName = ""
        };
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct DeviceSearchParams
    {
        public uint dwSize;
        public int fReturnAuthenticated;
        public int fReturnRemembered;
        public int fReturnUnknown;
        public int fReturnConnected;
        public int fIssueInquiry;
        public byte cTimeoutMultiplier;
        public nint hRadio;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct FindRadioParams
    {
        public uint dwSize;
    }

    public const uint ServiceDisable = 0;
    public const uint ServiceEnable = 1;

    [DllImport(Bth, SetLastError = true)]
    public static extern nint BluetoothFindFirstDevice(ref DeviceSearchParams search, ref DeviceInfo info);

    [DllImport(Bth, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool BluetoothFindNextDevice(nint find, ref DeviceInfo info);

    [DllImport(Bth, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool BluetoothFindDeviceClose(nint find);

    [DllImport(Bth, SetLastError = true)]
    public static extern uint BluetoothGetDeviceInfo(nint radio, ref DeviceInfo info);

    [DllImport(Bth, SetLastError = true)]
    public static extern nint BluetoothFindFirstRadio(ref FindRadioParams search, out nint radio);

    [DllImport(Bth, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool BluetoothFindNextRadio(nint find, out nint radio);

    [DllImport(Bth, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool BluetoothFindRadioClose(nint find);

    [DllImport(Bth, SetLastError = true)]
    public static extern uint BluetoothSetServiceState(nint radio, ref DeviceInfo info, ref Guid service, uint flags);

    [DllImport(Bth, SetLastError = true)]
    public static extern uint BluetoothEnumerateInstalledServices(nint radio, ref DeviceInfo info, ref uint count, [Out] Guid[]? services);

    // ---- SetupAPI ----

    public const uint DigcfPresent = 0x2;
    public const uint DigcfAllClasses = 0x4;
    public const uint DigcfDeviceInterface = 0x10;

    [StructLayout(LayoutKind.Sequential)]
    public struct SpDevinfoData
    {
        public uint cbSize;
        public Guid ClassGuid;
        public uint DevInst;
        public nuint Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct SpDeviceInterfaceData
    {
        public uint cbSize;
        public Guid InterfaceClassGuid;
        public uint Flags;
        public nuint Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct DevPropKey
    {
        public Guid fmtid;
        public uint pid;

        public DevPropKey(Guid fmtid, uint pid)
        {
            this.fmtid = fmtid;
            this.pid = pid;
        }
    }

    public static readonly DevPropKey ContainerIdKey = new(new Guid("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c"), 2);
    /// <summary>DEVPKEY_Bluetooth_Battery as shown by Settings, a byte 0–100 on the device's hands-free or LE node.</summary>
    public static readonly DevPropKey BatteryKey = new(new Guid("104ea319-6ee2-4701-bd47-8ddbf425bbe5"), 2);

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern nint SetupDiGetClassDevsW(ref Guid classGuid, string? enumerator, nint parent, uint flags);

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern nint SetupDiGetClassDevsW(nint classGuid, string? enumerator, nint parent, uint flags);

    [DllImport("setupapi.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool SetupDiDestroyDeviceInfoList(nint set);

    [DllImport("setupapi.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool SetupDiEnumDeviceInfo(nint set, uint index, ref SpDevinfoData data);

    [DllImport("setupapi.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool SetupDiEnumDeviceInterfaces(nint set, nint devinfo, ref Guid interfaceGuid, uint index, ref SpDeviceInterfaceData data);

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool SetupDiGetDeviceInterfaceDetailW(nint set, ref SpDeviceInterfaceData data, nint detail, uint size, out uint required, ref SpDevinfoData devinfo);

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool SetupDiGetDeviceInstanceIdW(nint set, ref SpDevinfoData devinfo, char[] buffer, uint size, out uint required);

    [DllImport("setupapi.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool SetupDiGetDevicePropertyW(nint set, ref SpDevinfoData devinfo, ref DevPropKey key, out uint type, byte[] buffer, uint size, out uint required, uint flags);

    // ---- Files and IOCTLs ----

    public const uint GenericRead = 0x80000000;
    public const uint GenericWrite = 0x40000000;
    public const uint FileShareRead = 1;
    public const uint FileShareWrite = 2;
    public const uint OpenExisting = 3;

    /// <summary>IOCTL_BTH_DISCONNECT_DEVICE on a radio handle, input BTH_ADDR. FILE_ANY_ACCESS.</summary>
    public const uint IoctlBthDisconnectDevice = 0x0041000C;
    /// <summary>IOCTL_KS_PROPERTY, METHOD_NEITHER, FILE_ANY_ACCESS.</summary>
    public const uint IoctlKsProperty = 0x002F0003;
    public const uint KsPropertyTypeGet = 0x1;
    /// <summary>KSPROPSETID_BtAudio from bthhfpddi.h. Id 0 is ONESHOT_RECONNECT, 1 is ONESHOT_DISCONNECT.</summary>
    public static readonly Guid KsPropSetIdBtAudio = new("7fa06c40-b8f6-4c7e-8556-e8c33a12e54d");
    public const uint KsPropertyOneshotReconnect = 0;
    public const uint KsPropertyOneshotDisconnect = 1;
    public static readonly Guid KsCategoryAudio = new("6994ad04-93ef-11d0-a3cc-00a0c9223196");

    [StructLayout(LayoutKind.Sequential)]
    public struct KsProperty
    {
        public Guid Set;
        public uint Id;
        public uint Flags;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    public static extern Microsoft.Win32.SafeHandles.SafeFileHandle CreateFileW(string path, uint access, uint share, nint security, uint disposition, uint flags, nint template);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool DeviceIoControl(Microsoft.Win32.SafeHandles.SafeFileHandle device, uint code, ref KsProperty input, uint inputSize, nint output, uint outputSize, out uint returned, nint overlapped);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool DeviceIoControl(nint device, uint code, ref ulong input, uint inputSize, nint output, uint outputSize, out uint returned, nint overlapped);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool CloseHandle(nint handle);

    public static Guid ServiceGuid(ushort shortId) =>
        new(shortId, 0x0000, 0x1000, 0x80, 0x00, 0x00, 0x80, 0x5F, 0x9B, 0x34, 0xFB);

    public static readonly Guid AudioSink = ServiceGuid(0x110B);
    public static readonly Guid Headset = ServiceGuid(0x1108);
    public static readonly Guid HandsFree = ServiceGuid(0x111E);
    public static readonly Guid AvRemoteControl = ServiceGuid(0x110E);
    public static readonly Guid AvRemoteControlTarget = ServiceGuid(0x110C);
    public static readonly Guid HumanInterfaceDevice = ServiceGuid(0x1124);
}
