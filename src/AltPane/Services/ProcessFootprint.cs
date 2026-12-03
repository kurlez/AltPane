namespace AltPane;

internal static class ProcessFootprint
{
    static Timer? _trim;

    /// <summary>
    /// After a burst of switching each hide pushes this back, so a forced compacting GC and
    /// a working-set trim run once the burst is over instead of after every Alt+Tab.
    /// </summary>
    public static readonly TimeSpan IdleTrimDelay = TimeSpan.FromSeconds(60);

    /// <summary>
    /// Set by the switcher deck. The idle trim first lets it drop the hidden rows on the UI
    /// thread, then it queues <see cref="RunIdleTrim"/>. Without a hook the trim runs directly.
    /// </summary>
    public static Action? IdleHook { get; set; }

    public static void RunIdleTrim()
    {
        try
        {
            TrimOnce();
            AppLog.Info($"working set idle {Megabytes()} MB, private {PrivateMegabytes()} MB");
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
    }

    /// <summary>Return idle pages once the switcher has stayed hidden for a while, off the UI thread.</summary>
    public static void ScheduleTrim()
    {
        _trim ??= new Timer(_ =>
        {
            var hook = IdleHook;
            if (hook is null) RunIdleTrim();
            else
            {
                try { hook(); }
                catch (Exception ex) { AppLog.Error(ex); }
            }
        }, null, Timeout.Infinite, Timeout.Infinite);
        try { _trim.Change(IdleTrimDelay, Timeout.InfiniteTimeSpan); } catch { }
    }

    public static void Trim()
    {
        GC.Collect(2, GCCollectionMode.Forced, blocking: true, compacting: true);
        GC.WaitForPendingFinalizers();
        GC.Collect(2, GCCollectionMode.Forced, blocking: true, compacting: true);
        NativeMethods.SetProcessWorkingSetSize(NativeMethods.GetCurrentProcess(), (nint)(-1), (nint)(-1));
    }

    /// <summary>One compacting collection after a file-index scan, then return idle pages.</summary>
    public static void TrimOnce()
    {
        GC.Collect(GC.MaxGeneration, GCCollectionMode.Forced, blocking: true, compacting: true);
        NativeMethods.SetProcessWorkingSetSize(NativeMethods.GetCurrentProcess(), (nint)(-1), (nint)(-1));
    }

    public static long Megabytes()
    {
        var process = System.Diagnostics.Process.GetCurrentProcess();
        process.Refresh();
        return process.WorkingSet64 / (1024 * 1024);
    }

    public static long PrivateMegabytes()
    {
        var process = System.Diagnostics.Process.GetCurrentProcess();
        process.Refresh();
        return process.PrivateMemorySize64 / (1024 * 1024);
    }
}
