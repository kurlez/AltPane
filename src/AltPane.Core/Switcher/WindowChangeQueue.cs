namespace AltPane.Core.Switcher;

/// <summary>
/// Pending WinEvent edits in first-seen order. The owner holds the cache lock.
/// Each edit re-reads the current window, so only one entry per handle is needed.
/// </summary>
public sealed class WindowChangeQueue
{
    public const int Capacity = 512;
    public const uint ObjectDestroy = 0x8001;
    public const uint ObjectHide = 0x8003;

    readonly HashSet<nint> _seen = new();
    readonly List<nint> _order = new();

    public bool NeedsScan { get; private set; } = true;
    public long Revision { get; private set; }

    /// <summary>Wake the worker for the first edit of a batch or a new overflow.</summary>
    public bool Enqueue(nint hwnd, uint eventType, uint processId, bool tracked)
    {
        if (hwnd == 0) return false;
        // Out-of-context notifications can arrive after the window has gone.
        if (processId == 0 && (!tracked || eventType is not (ObjectDestroy or ObjectHide))) return false;
        if (!_seen.Add(hwnd)) return false;
        if (_order.Count == Capacity)
        {
            Invalidate();
            return true;
        }
        _order.Add(hwnd);
        return _order.Count == 1;
    }

    public void Invalidate()
    {
        _seen.Clear();
        _order.Clear();
        NeedsScan = true;
        Revision++;
    }

    /// <summary>
    /// An invalidation or a competing scan supersedes an in-flight snapshot.
    /// Keep events received during enumeration for the next incremental pass.
    /// </summary>
    public bool CompleteScan(long revision)
    {
        if (revision != Revision) return false;
        NeedsScan = false;
        Revision++;
        return true;
    }

    public nint[] Drain()
    {
        if (NeedsScan || _order.Count == 0) return Array.Empty<nint>();
        var batch = _order.ToArray();
        _seen.Clear();
        _order.Clear();
        return batch;
    }
}
