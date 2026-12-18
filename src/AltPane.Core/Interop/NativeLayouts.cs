using System.Runtime.InteropServices;

namespace AltPane.Core.Interop;

[StructLayout(LayoutKind.Sequential)]
public struct NativeRect
{
    public int Left;
    public int Top;
    public int Right;
    public int Bottom;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativePoint
{
    public int X;
    public int Y;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeKeyboardInput
{
    public ushort VirtualKey;
    public ushort Scan;
    public uint Flags;
    public uint Time;
    public nuint ExtraInfo;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeMouseInput
{
    public int Dx;
    public int Dy;
    public uint MouseData;
    public uint Flags;
    public uint Time;
    public nuint ExtraInfo;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeHardwareInput
{
    public uint Message;
    public ushort ParamL;
    public ushort ParamH;
}

[StructLayout(LayoutKind.Explicit)]
public struct NativeInputUnion
{
    [FieldOffset(0)] public NativeMouseInput Mouse;
    [FieldOffset(0)] public NativeKeyboardInput Keyboard;
    [FieldOffset(0)] public NativeHardwareInput Hardware;
}

/// <summary>
/// Win32 INPUT. On x64 the type field is padded so the union is 8-aligned and the
/// whole struct is 40 bytes. SendInput rejects a wrong size.
/// </summary>
[StructLayout(LayoutKind.Sequential)]
public struct NativeInput
{
    public uint Type;
    public NativeInputUnion Data;
}

/// <summary>
/// IPropertyStore.GetValue writes a full PROPVARIANT even when the caller only
/// reads strings. The union must fit a counted array, including pointer alignment.
/// </summary>
[StructLayout(LayoutKind.Explicit)]
public struct NativePropVariant
{
    [FieldOffset(0)] public ushort Vt;
    [FieldOffset(8)] public nint Pointer;
    [FieldOffset(8)] CountedArray _vector;

    [StructLayout(LayoutKind.Sequential)]
    struct CountedArray
    {
        public uint Count;
        public nint Data;
    }
}
