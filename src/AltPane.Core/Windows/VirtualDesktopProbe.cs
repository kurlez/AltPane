using System.Runtime.InteropServices;

namespace AltPane.Core.Windows;

/// <summary>
/// One probe per COM apartment. Cache a working manager, but let the next window
/// after a short cooldown reconnect if Explorer was unavailable or restarted.
/// </summary>
public sealed class VirtualDesktopProbe
{
    public delegate (int HResult, bool Current) Query(nint hwnd);
    public const int RetryDelayMs = 2000;

    readonly Func<Query?> _connect;
    readonly Func<long> _now;
    Query? _query;
    long _retryAfter;
    bool _busy;

    public VirtualDesktopProbe(Func<Query?> connect, Func<long>? nowMs = null)
    {
        _connect = connect;
        _now = nowMs ?? (() => Environment.TickCount64);
    }

    /// <summary>1 for this desktop, 0 for another, -1 if the filter should rely on DWM alone.</summary>
    public int Read(nint hwnd)
    {
        // A COM call on an STA may pump messages and re-enter window enumeration.
        if (_busy || (_query is null && _now() < _retryAfter)) return -1;
        _busy = true;
        try
        {
            _query ??= _connect();
            if (_query is null) return BackOff();
            var (hr, current) = _query(hwnd);
            if (hr == 0) return current ? 1 : 0;
            // A closed or inaccessible HWND says nothing about the next one.
            return ServerUnavailable(hr) ? BackOff() : -1;
        }
        catch (Exception ex)
        {
            if (_query is null || ex is InvalidComObjectException || ServerUnavailable(ex.HResult))
                return BackOff();
            return -1;
        }
        finally
        {
            _busy = false;
        }
    }

    int BackOff()
    {
        _query = null;
        _retryAfter = _now() + RetryDelayMs;
        return -1;
    }

    static bool ServerUnavailable(int hr) => unchecked((uint)hr) is
        0x80010001 or // RPC_E_CALL_REJECTED
        0x80010007 or // RPC_E_SERVER_DIED
        0x80010012 or // RPC_E_SERVER_DIED_DNE
        0x80010108 or // RPC_E_DISCONNECTED
        0x8001010A or // RPC_E_SERVERCALL_RETRYLATER
        0x8001010B or // RPC_E_SERVERCALL_REJECTED
        0x800401FD or // CO_E_OBJNOTCONNECTED
        0x800706BA or // RPC_S_SERVER_UNAVAILABLE
        0x800706BB or // RPC_S_SERVER_TOO_BUSY
        0x800706BE or // RPC_S_CALL_FAILED
        0x800706BF or // RPC_S_CALL_FAILED_DNE
        0x80080008;   // CO_E_SERVER_STOPPING
}
