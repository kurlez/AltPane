using AltPane.Core.Dialogs;
using Xunit;

namespace AltPane.Tests;

public class FolderSuggestionTests
{
    static Task<IReadOnlyList<string>> Paths(params string[] paths) =>
        Task.FromResult<IReadOnlyList<string>>(paths);

    [Fact]
    public async Task Slow_explorer_does_not_hold_up_recent_or_search_and_uses_the_current_filter()
    {
        var explorer = new TaskCompletionSource<IReadOnlyList<string>>(TaskCreationOptions.RunContinuationsAsynchronously);
        var remembered = new List<string> { @"C:\Work" };
        var updates = new List<IReadOnlyList<FolderSuggestion>>();
        var reads = 0;
        var panel = new FolderSuggestions(
            _ => { reads++; return explorer.Task; },
            _ => Paths(@"D:\Notes"),
            (_, _) => Paths(@"E:\Workbench"),
            updates.Add, ex => throw ex);

        var opened = panel.OpenAsync(remembered, "");
        Assert.False(opened.IsCompleted);
        Assert.Equal(@"C:\Work", Assert.Single(updates[0]).Path);
        Assert.Equal(2, updates[^1].Count);
        remembered.Clear();
        await panel.QueryAsync("work");
        Assert.Equal(new[] { "Work", "Workbench" }, updates[^1].Select(row => row.Name));

        explorer.SetResult([@"Z:\Work", @"C:\Work", @"X:\Other"]);
        await opened;
        Assert.Equal(new[] { @"C:\Work", @"Z:\Work", @"E:\Workbench" }, updates[^1].Select(row => row.Path));
        Assert.Equal(FolderOrigin.Explorer, updates[^1][0].Origin);

        await panel.QueryAsync("");
        Assert.Equal(4, updates[^1].Count);
        Assert.DoesNotContain(updates[^1], row => row.Origin == FolderOrigin.Search);
        Assert.Equal(1, reads);
        panel.Close();
    }

    [Fact]
    public async Task Reopening_queues_only_the_latest_read_and_discards_the_old_apartment_result()
    {
        var first = new TaskCompletionSource<IReadOnlyList<string>>(TaskCreationOptions.RunContinuationsAsynchronously);
        var reads = 0;
        var updates = new List<IReadOnlyList<FolderSuggestion>>();
        var panel = new FolderSuggestions(
            _ => ++reads == 1 ? first.Task : Paths(@"D:\New"),
            _ => Paths(), (_, _) => Paths(),
            updates.Add, ex => throw ex);

        var opens = new List<Task>();
        for (var i = 0; i < 100; i++)
            opens.Add(panel.OpenAsync([], ""));
        Assert.Equal(1, reads);
        first.SetResult([@"C:\Stale"]);
        await Task.WhenAll(opens).WaitAsync(TimeSpan.FromSeconds(5));
        Assert.Equal(2, reads);
        Assert.Equal("New", Assert.Single(updates.SelectMany(rows => rows)).Name);
        panel.Close();
    }

    [Fact]
    public async Task Typing_cancels_an_old_search_immediately_and_closing_drops_late_results()
    {
        var started = new TaskCompletionSource<CancellationToken>(TaskCreationOptions.RunContinuationsAsynchronously);
        var results = new TaskCompletionSource<IReadOnlyList<string>>(TaskCreationOptions.RunContinuationsAsynchronously);
        var recent = new TaskCompletionSource<IReadOnlyList<string>>(TaskCreationOptions.RunContinuationsAsynchronously);
        var updates = new List<IReadOnlyList<FolderSuggestion>>();
        var panel = new FolderSuggestions(
            _ => Paths(@"D:\Old"),
            _ => recent.Task,
            (_, token) => { started.SetResult(token); return results.Task; },
            updates.Add, ex => throw ex);

        var opening = panel.OpenAsync([], "old");
        var token = await started.Task.WaitAsync(TimeSpan.FromSeconds(5));
        Assert.Equal("Old", Assert.Single(updates[^1]).Name);
        var typing = panel.QueryAsync("new");
        Assert.True(token.IsCancellationRequested);
        Assert.Empty(updates[^1]);
        panel.Close();
        var count = updates.Count;
        results.SetResult([@"D:\Old result"]);
        recent.SetResult([@"D:\New"]);
        await Task.WhenAll(opening, typing);
        Assert.Equal(count, updates.Count);
        Assert.False(panel.IsOpen);
    }

    [Fact]
    public async Task Closing_during_initial_layout_does_not_start_any_background_work()
    {
        var reads = 0;
        Task<IReadOnlyList<string>> Read(CancellationToken token)
        {
            reads++;
            return Paths();
        }

        FolderSuggestions? panel = null;
        panel = new FolderSuggestions(Read, Read, (_, token) => Read(token), _ => panel!.Close(), ex => throw ex);
        await panel.OpenAsync([], "work");
        Assert.False(panel.IsOpen);
        Assert.Equal(0, reads);
    }

    [Fact]
    public async Task An_explorer_failure_keeps_other_sources_and_the_next_open_retries()
    {
        var attempts = 0;
        var errors = new List<Exception>();
        IReadOnlyList<FolderSuggestion> rows = [];
        var panel = new FolderSuggestions(
            _ => ++attempts == 1 ? throw new IOException() : Paths(@"C:\Restored"),
            _ => Paths(@"D:\Docs"), (_, _) => Paths(),
            result => rows = result, errors.Add);

        await panel.OpenAsync([], "");
        Assert.Single(errors);
        Assert.Equal("Docs", Assert.Single(rows).Name);
        await panel.OpenAsync([], "");
        Assert.Equal(new[] { "Restored", "Docs" }, rows.Select(row => row.Name));
        panel.Close();
    }
}
