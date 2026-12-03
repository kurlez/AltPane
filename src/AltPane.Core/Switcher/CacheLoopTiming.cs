namespace AltPane.Core.Switcher;

/// <summary>
/// How long the window-cache thread may sleep. It used to wake every 200 ms to poll a
/// one-second dwell and a few dirty flags. Now it sleeps until the earliest deadline:
/// the pending dwell commit, the next safety full scan, or a pending usage save.
/// WinEvents and other threads wake it early.
/// </summary>
public static class CacheLoopTiming
{
    public const int MaxWaitMs = 15000;

    public static int NextWaitMs(
        long now,
        long? dwellDueMs,
        bool scanNeeded,
        long lastScanMs,
        int fullScanIntervalMs,
        long retryAfterMs,
        bool usageDirty,
        long nextUsageSaveMs)
    {
        long due = now + MaxWaitMs;
        if (dwellDueMs is { } dwell) due = Math.Min(due, dwell);

        var scan = scanNeeded ? now : lastScanMs + fullScanIntervalMs;
        if (retryAfterMs != 0 && retryAfterMs > scan) scan = retryAfterMs;
        due = Math.Min(due, scan);

        if (usageDirty) due = Math.Min(due, Math.Max(now, nextUsageSaveMs));

        var wait = due - now;
        if (wait < 1) return 1;
        if (wait > MaxWaitMs) return MaxWaitMs;
        return (int)wait;
    }
}
