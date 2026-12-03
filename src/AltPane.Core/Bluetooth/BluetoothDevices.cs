using System.Globalization;

namespace AltPane.Core.Bluetooth;

/// <summary>What a paired device is, from its Class of Device. Only used for the label and the icon.</summary>
public enum BluetoothDeviceKind
{
    Other,
    Headphones,
    Speaker,
    Microphone,
    Keyboard,
    Mouse,
    Gamepad,
    Phone,
    Computer,
    Wearable
}

/// <summary>
/// A paired (remembered) Bluetooth device as the system reports it right now.
/// Address is the 48-bit BD_ADDR. LastUsedUtc is the system's own last-used time, when known.
/// Battery is 0–100, or null when the system does not report it.
/// </summary>
public sealed record BluetoothDeviceInfo
{
    public required ulong Address { get; init; }
    public string Name { get; init; } = "";
    public uint ClassOfDevice { get; init; }
    public bool Connected { get; init; }
    public DateTime? LastUsedUtc { get; init; }
    public int? Battery { get; init; }

    public BluetoothDeviceKind Kind => BluetoothClass.Kind(ClassOfDevice);
    public bool IsAudio => BluetoothClass.IsAudio(ClassOfDevice);
    public string Key => BluetoothAddress.Format(Address);
    public string DisplayName => string.IsNullOrWhiteSpace(Name) ? BluetoothAddress.Format(Address) : Name.Trim();
}

public static class BluetoothAddress
{
    public const ulong Mask = 0xFFFF_FFFF_FFFFUL;

    /// <summary>"AA:BB:CC:DD:EE:FF", upper case. The usage store and the log use this form.</summary>
    public static string Format(ulong address)
    {
        address &= Mask;
        Span<char> text = stackalloc char[17];
        for (var i = 0; i < 6; i++)
        {
            var b = (byte)(address >> (8 * (5 - i)));
            text[i * 3] = Hex(b >> 4);
            text[i * 3 + 1] = Hex(b & 0xF);
            if (i < 5) text[i * 3 + 2] = ':';
        }
        return new string(text);
    }

    /// <summary>"AABBCCDDEEFF", upper case. Windows device instance ids and interface paths use this form.</summary>
    public static string Compact(ulong address) => (address & Mask).ToString("X12", CultureInfo.InvariantCulture);

    /// <summary>Accepts "AA:BB:CC:DD:EE:FF", "AA-BB-…", or twelve hex digits.</summary>
    public static bool TryParse(string? text, out ulong address)
    {
        address = 0;
        if (string.IsNullOrWhiteSpace(text)) return false;
        var digits = 0;
        ulong value = 0;
        foreach (var c in text.Trim())
        {
            if (c is ':' or '-') continue;
            var nibble = c switch
            {
                >= '0' and <= '9' => c - '0',
                >= 'a' and <= 'f' => c - 'a' + 10,
                >= 'A' and <= 'F' => c - 'A' + 10,
                _ => -1
            };
            if (nibble < 0) return false;
            if (++digits > 12) return false;
            value = (value << 4) | (uint)nibble;
        }
        if (digits != 12) return false;
        address = value;
        return true;
    }

    /// <summary>
    /// Finds the address in a device instance id or interface path, such as
    /// <c>BTHENUM\DEV_001122AABBCC\7&amp;…</c> or <c>…&amp;0&amp;001122AABBCC_C00000000#{…}</c>.
    /// Returns true only when the twelve digits appear as their own token.
    /// </summary>
    public static bool Mentions(string? path, ulong address)
    {
        if (string.IsNullOrEmpty(path)) return false;
        var needle = Compact(address);
        var start = 0;
        while (true)
        {
            var at = path.IndexOf(needle, start, StringComparison.OrdinalIgnoreCase);
            if (at < 0) return false;
            var before = at == 0 ? '\\' : path[at - 1];
            var afterIndex = at + needle.Length;
            var after = afterIndex >= path.Length ? '\\' : path[afterIndex];
            if (!Uri.IsHexDigit(before) && !Uri.IsHexDigit(after)) return true;
            start = at + 1;
        }
    }

    static char Hex(int nibble) => (char)(nibble < 10 ? '0' + nibble : 'A' + nibble - 10);
}

/// <summary>Bluetooth Class of Device (CoD) fields. See the Bluetooth Assigned Numbers, "Baseband".</summary>
public static class BluetoothClass
{
    public static int Major(uint cod) => (int)((cod >> 8) & 0x1F);
    public static int Minor(uint cod) => (int)((cod >> 2) & 0x3F);
    public static bool HasAudioService(uint cod) => (cod & (1u << 21)) != 0;

    public static bool IsAudio(uint cod) => Major(cod) == 0x04 || HasAudioService(cod) && Major(cod) is 0x00 or 0x1F;

    public static BluetoothDeviceKind Kind(uint cod)
    {
        var minor = Minor(cod);
        switch (Major(cod))
        {
            case 0x01: return BluetoothDeviceKind.Computer;
            case 0x02: return BluetoothDeviceKind.Phone;
            case 0x04:
                return minor switch
                {
                    0x04 => BluetoothDeviceKind.Microphone,
                    0x05 or 0x0A => BluetoothDeviceKind.Speaker,
                    _ => BluetoothDeviceKind.Headphones
                };
            case 0x05:
                // Peripheral: bits 6–7 of the minor field say keyboard and/or pointer, bits 2–5 the subtype.
                var pointing = (minor & 0x20) != 0;
                var keyboard = (minor & 0x10) != 0;
                if (keyboard) return BluetoothDeviceKind.Keyboard;
                if (pointing) return BluetoothDeviceKind.Mouse;
                return (minor & 0x0F) is 0x01 or 0x02 ? BluetoothDeviceKind.Gamepad : BluetoothDeviceKind.Other;
            case 0x07: return BluetoothDeviceKind.Wearable;
            default:
                return HasAudioService(cod) ? BluetoothDeviceKind.Headphones : BluetoothDeviceKind.Other;
        }
    }
}
