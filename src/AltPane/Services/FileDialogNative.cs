using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

namespace AltPane;

internal static class FileDialogNative
{
    public const int WsExNoActivate = 0x08000000;
    public const int WsExToolWindow = 0x00000080;
    public const int WmSetText = 0x000C;
    public const int WmGetText = 0x000D;
    public const int WmGetTextLength = 0x000E;
    public const int WmKeyDown = 0x0100;
    public const int WmKeyUp = 0x0101;
    public const int WmCommand = 0x0111;
    public const int DmGetDefId = 0x0400;
    public const int DcHasDefId = 0x534B;
    public const int VkReturn = 0x0D;
    public const int EnChange = 0x0300;
    public const int CbnEditChange = 5;
    public const int WmNextDlgCtl = 0x0028;
    const uint SendFlags = 0x0002 | 0x0020; // SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT
    const uint TimeoutMs = 350;

    [DllImport("user32.dll")]
    public static extern int GetDlgCtrlID(nint hwnd);

    [DllImport("user32.dll")]
    public static extern nint GetParent(nint hWnd);

    [DllImport("user32.dll")]
    public static extern nint GetDlgItem(nint hDlg, int nIDDlgItem);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern nint FindWindowEx(nint parent, nint child, string? className, string? window);

    // A delivered WM_COMMAND often returns zero. Only the API's return value
    // indicates a failed send, in which case it is unsafe to continue the jump.
    public static nint SendMessage(nint hwnd, int msg, nint wParam, nint lParam)
    {
        var sent = NativeMethods.SendMessageTimeout(hwnd, msg, wParam, lParam, SendFlags, TimeoutMs, out var result);
        CheckDelivery(sent, msg);
        return result;
    }

    // Only system messages below WM_USER marshal text between processes.
    public static bool SetText(nint hwnd, string text)
    {
        var sent = SendMessageTimeoutW(hwnd, WmSetText, 0, text, SendFlags, TimeoutMs, out var result);
        CheckDelivery(sent, WmSetText);
        return result != 0;
    }

    public static string GetText(nint hwnd)
    {
        var length = SendMessage(hwnd, WmGetTextLength, 0, 0);
        if (length == 0) return "";
        if (length < 0 || length > 32767) throw new InvalidDataException("Invalid dialog text length.");
        // Leave one extra character to detect growth between the two messages.
        var buffer = new StringBuilder((int)length + 2);
        var sent = SendMessageTimeoutW(hwnd, WmGetText, buffer.Capacity, buffer, SendFlags, TimeoutMs, out var copied);
        CheckDelivery(sent, WmGetText);
        if (copied <= 0 || copied > length || copied != buffer.Length)
            throw new InvalidDataException("The dialog text changed during the read.");
        return buffer.ToString();
    }

    static void CheckDelivery(nint sent, int msg)
    {
        if (sent != 0) return;
        var error = Marshal.GetLastPInvokeError();
        throw new Win32Exception(error, $"Dialog message 0x{msg:X} failed or timed out (error {error}).");
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    static extern nint SendMessageTimeoutW(nint hwnd, int msg, nint wParam, string text, uint flags, uint timeout, out nint result);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    static extern nint SendMessageTimeoutW(nint hwnd, int msg, nint wParam, StringBuilder text, uint flags, uint timeout, out nint result);
}
