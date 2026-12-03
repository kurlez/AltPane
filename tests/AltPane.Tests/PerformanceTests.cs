using System.Text.Json;
using AltPane.Core.Apps;
using AltPane.Core.Filtering;
using AltPane.Core.Models;
using AltPane.Core.Search;
using AltPane.Core.Switcher;
using Xunit;

namespace AltPane.Tests;

/// <summary>0.4.23: the idle-cost changes keep behavior the same.</summary>
public class PerformanceTests
{
    static readonly DateTime Start = new(2026, 3, 1, 0, 0, 0, DateTimeKind.Utc);

    [Fact]
    public void An_idle_window_cache_sleeps_until_the_next_safety_scan_instead_of_every_200_ms()
    {
        var wait = CacheLoopTiming.NextWaitMs(now: 10_000, dwellDueMs: null, scanNeeded: false,
            lastScanMs: 10_000, fullScanIntervalMs: 15_000, retryAfterMs: 0, usageDirty: false, nextUsageSaveMs: 0);
        Assert.Equal(15_000, wait);
    }

    [Fact]
    public void A_pending_dwell_or_usage_save_wakes_the_cache_thread_on_time()
    {
        Assert.Equal(400, CacheLoopTiming.NextWaitMs(10_000, 10_400, false, 10_000, 15_000, 0, false, 0));
        Assert.Equal(2_500, CacheLoopTiming.NextWaitMs(10_000, null, false, 10_000, 15_000, 0, true, 12_500));
        Assert.Equal(1, CacheLoopTiming.NextWaitMs(10_000, 9_000, false, 10_000, 15_000, 0, false, 0));
        Assert.Equal(1, CacheLoopTiming.NextWaitMs(10_000, null, false, 10_000, 15_000, 0, true, 9_000));
    }

    [Fact]
    public void A_needed_scan_runs_now_unless_a_failed_scan_is_backing_off()
    {
        Assert.Equal(1, CacheLoopTiming.NextWaitMs(10_000, null, true, 0, 15_000, 0, false, 0));
        Assert.Equal(2_000, CacheLoopTiming.NextWaitMs(10_000, null, true, 0, 15_000, 12_000, false, 0));
        Assert.Equal(5_000, CacheLoopTiming.NextWaitMs(10_000, null, false, 0, 15_000, 15_000, false, 0));
        Assert.Equal(CacheLoopTiming.MaxWaitMs, CacheLoopTiming.NextWaitMs(10_000, null, false, 100_000, 15_000, 0, false, 0));
    }

    [Fact]
    public void The_dwell_reports_its_commit_time_and_nothing_once_committed()
    {
        var dwell = new ForegroundDwell();
        Assert.Null(dwell.CommitDueMs);
        dwell.OnForeground(5, 1_000, userCaused: true);
        Assert.Equal(1_000 + ForegroundDwell.DwellMs, dwell.CommitDueMs);
        Assert.Equal(default, dwell.Poll(1_500));
        var committed = dwell.Poll(2_000);
        Assert.Equal(5, committed.UserActivated);
        Assert.Null(dwell.CommitDueMs);
        dwell.OnForeground(6, 3_000, userCaused: false);
        Assert.Equal(4_000, dwell.CommitDueMs);
    }

    [Fact]
    public void Seeing_a_known_app_does_not_ask_for_a_save()
    {
        var table = new AppUsageTable();
        Assert.True(table.NoteSeen("code", Start));
        Assert.False(table.NoteSeen("Code.exe", Start.AddMinutes(1)));
        Assert.False(table.NoteSeen("", Start));
        table.NoteFocus("notes", TimeSpan.FromMinutes(3), Start);
        Assert.False(table.NoteSeen("notes", Start.AddMinutes(2)));
    }

    [Fact]
    public void An_unsaved_seen_touch_leaves_the_decayed_focus_the_same()
    {
        var touched = new AppUsageTable();
        var untouched = new AppUsageTable();
        touched.NoteFocus("code", TimeSpan.FromMinutes(30), Start);
        untouched.NoteFocus("code", TimeSpan.FromMinutes(30), Start);
        touched.NoteSeen("code", Start.AddDays(3));

        var later = Start.AddDays(10);
        Assert.Equal(Decayed(touched, later), Decayed(untouched, later), 6);
    }

    static double Decayed(AppUsageTable table, DateTime at)
    {
        var path = Path.Combine(Path.GetTempPath(), "altpane-usage-" + Guid.NewGuid().ToString("N") + ".json");
        try
        {
            table.Save(path);
            using var doc = JsonDocument.Parse(File.ReadAllText(path));
            var app = doc.RootElement.GetProperty("apps")[0];
            var minutes = app.GetProperty("focusMinutes").GetDouble();
            var updated = new DateTime(app.GetProperty("updatedUtcTicks").GetInt64(), DateTimeKind.Utc);
            return minutes * Math.Pow(0.5, (at - updated).TotalDays / AppUsageTable.HalfLifeDays);
        }
        finally
        {
            File.Delete(path);
        }
    }

    static FilterContext Ctx(bool otherDesktops = false) => new() { CurrentProcessId = 7, IncludeOtherVirtualDesktops = otherDesktops };

    static WindowCandidate Ok() => new()
    {
        Handle = 100,
        Title = "Notepad",
        ClassName = "Notepad",
        ProcessName = "notepad",
        ProcessId = 42,
        RootOwnerHandle = 100,
        IsVisible = true,
        VirtualDesktopSame = 1
    };

    [Fact]
    public void The_cheap_shape_check_never_drops_a_window_the_full_filter_keeps()
    {
        var shapes = new[]
        {
            Ok(),
            Ok() with { ExStyle = WinStyles.WsExToolWindow },
            Ok() with { ExStyle = WinStyles.WsExToolWindow | WinStyles.WsExAppWindow },
            Ok() with { ExStyle = WinStyles.WsExNoActivate },
            Ok() with { RootOwnerHandle = 5 },
            Ok() with { RootOwnerHandle = 0, OwnerHandle = 5 },
            Ok() with { ClassName = "Progman" },
            Ok() with { ProcessId = 7 },
            Ok() with { IsVisible = false },
            Ok() with { Handle = 0 }
        };
        foreach (var shape in shapes)
        {
            foreach (var other in new[] { false, true })
            {
                var context = Ctx(other);
                if (!WindowFilter.PassesShape(shape, context))
                    Assert.False(WindowFilter.NeedsProcess(shape, context));
                // Title, cloak and desktop are checked after the shape and only narrow it further.
                foreach (var variant in new[] { shape, shape with { Title = "" }, shape with { CloakFlags = 2 }, shape with { VirtualDesktopSame = 0 } })
                {
                    if (WindowFilter.NeedsProcess(variant, context))
                        Assert.True(WindowFilter.PassesShape(variant, context));
                }
            }
        }
        Assert.True(WindowFilter.PassesShape(Ok() with { Title = "" }, Ctx()));
        Assert.False(WindowFilter.NeedsProcess(Ok() with { Title = "" }, Ctx()));
    }

    [Fact]
    public void An_unknown_desktop_state_passes_the_first_check_so_the_explorer_call_can_come_last()
    {
        var unknown = Ok() with { VirtualDesktopSame = -1 };
        Assert.True(WindowFilter.NeedsProcess(unknown, Ctx()));
        Assert.False(WindowFilter.NeedsProcess(unknown with { VirtualDesktopSame = 0 }, Ctx()));
        Assert.True(WindowFilter.NeedsProcess(unknown with { VirtualDesktopSame = 0 }, Ctx(otherDesktops: true)));
    }

    [Fact]
    public void Only_index_settings_change_the_file_index_stamp()
    {
        var a = FileIndexWatch.SettingsStamp(true, new[] { @"D:\Work", @"E:\Notes\" }, new[] { @"D:\Work\tmp" });
        var b = FileIndexWatch.SettingsStamp(true, new[] { @"e:\notes", @"d:\work" }, new List<string> { @"D:\WORK\TMP" });
        Assert.Equal(a, b);
        Assert.NotEqual(a, FileIndexWatch.SettingsStamp(false, new[] { @"D:\Work", @"E:\Notes" }, new[] { @"D:\Work\tmp" }));
        Assert.NotEqual(a, FileIndexWatch.SettingsStamp(true, new[] { @"D:\Work" }, new[] { @"D:\Work\tmp" }));
        Assert.NotEqual(a, FileIndexWatch.SettingsStamp(true, new[] { @"D:\Work", @"E:\Notes" }, null));
        Assert.Equal(FileIndexWatch.SettingsStamp(true, null, null), FileIndexWatch.SettingsStamp(true, new List<string>(), new[] { " " }));
        Assert.NotEqual(
            FileIndexWatch.SettingsStamp(true, new[] { @"D:\A" }, null),
            FileIndexWatch.SettingsStamp(true, null, new[] { @"D:\A" }));
    }

    static AppEntry App(string id, string name = "App") => new()
    {
        Id = id,
        Name = name,
        LaunchPath = @"C:\Apps\" + id + ".lnk",
        Kind = AppKind.Shortcut,
        Source = AppSource.StartMenu,
        ResolvedPath = @"C:\Apps\" + id + ".exe",
        ProcessName = id
    };

    [Fact]
    public void A_periodic_app_scan_that_found_the_same_apps_is_recognized()
    {
        var first = new List<AppEntry> { App("a"), App("b") };
        var again = new List<AppEntry> { App("a"), App("b") };
        Assert.True(AppCatalog.SameEntries(first, again));
        Assert.True(AppCatalog.SameEntries(Array.Empty<AppEntry>(), new List<AppEntry>()));
        Assert.False(AppCatalog.SameEntries(first, new List<AppEntry> { App("b"), App("a") }));
        Assert.False(AppCatalog.SameEntries(first, new List<AppEntry> { App("a"), App("b", "Renamed") }));
        Assert.False(AppCatalog.SameEntries(first, new List<AppEntry> { App("a") }));
        var moved = App("b");
        moved.IconIndex = 3;
        Assert.False(AppCatalog.SameEntries(first, new List<AppEntry> { App("a"), moved }));
        var store = App("b");
        store.Source = AppSource.Store;
        Assert.False(AppCatalog.SameEntries(first, new List<AppEntry> { App("a"), store }));
        Assert.False(AppCatalog.SameEntries(first, null));
    }
}
