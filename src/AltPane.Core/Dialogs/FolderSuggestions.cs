namespace AltPane.Core.Dialogs;

/// <summary>
/// One quick-jump bar, called on the UI context. Explorer, Recent and search
/// complete independently. A native call can outlive the panel, so each source
/// has one slot across all opens and cancelled waiters never start another read.
/// </summary>
public sealed class FolderSuggestions
{
    readonly Func<CancellationToken, Task<IReadOnlyList<string>>> _openFolders;
    readonly Func<CancellationToken, Task<IReadOnlyList<string>>> _recentFolders;
    readonly Func<string, CancellationToken, Task<IReadOnlyList<string>>> _search;
    readonly Action<IReadOnlyList<FolderSuggestion>> _publish;
    readonly Action<Exception> _onError;
    readonly SemaphoreSlim _explorerSlot = new(1, 1);
    readonly SemaphoreSlim _recentSlot = new(1, 1);
    readonly SemaphoreSlim _searchSlot = new(1, 1);
    CancellationTokenSource? _panel;
    CancellationTokenSource? _typing;
    IReadOnlyList<string> _explorer = [];
    IReadOnlyList<string> _recent = [];
    IReadOnlyList<string> _matches = [];
    string _query = "";

    public FolderSuggestions(
        Func<CancellationToken, Task<IReadOnlyList<string>>> openFolders,
        Func<CancellationToken, Task<IReadOnlyList<string>>> recentFolders,
        Func<string, CancellationToken, Task<IReadOnlyList<string>>> search,
        Action<IReadOnlyList<FolderSuggestion>> publish,
        Action<Exception> onError)
    {
        _openFolders = openFolders;
        _recentFolders = recentFolders;
        _search = search;
        _publish = publish;
        _onError = onError;
    }

    public bool IsOpen => _panel is not null;

    public Task OpenAsync(IReadOnlyList<string> remembered, string query)
    {
        Close();
        _panel = new();
        var token = _panel.Token;
        // Snapshot the mutable MRU before any asynchronous completion.
        _recent = FolderMatch.Merge(remembered, null, 12);
        return Task.WhenAll(
            QueryAsync(query),
            ReadAsync(_explorerSlot, _openFolders, paths => _explorer = paths, token),
            ReadAsync(_recentSlot, _recentFolders, paths => _recent = FolderMatch.Merge(_recent, paths, 12), token));
    }

    public async Task QueryAsync(string text)
    {
        if (!IsOpen) return;
        Cancel(ref _typing);
        _query = text;
        _matches = [];
        // Publish may synchronously close the panel or trigger another edit.
        // Invalidate old rows before waiting for the search debounce.
        if (!string.IsNullOrWhiteSpace(text)) _typing = new();
        var token = _typing?.Token ?? default;
        Publish();
        if (!token.CanBeCanceled || token.IsCancellationRequested) return;
        try { await Task.Delay(140, token); }
        catch (OperationCanceledException) { return; }
        await ReadAsync(_searchSlot, ct => _search(text, ct), paths => _matches = paths, token);
    }

    public void Close()
    {
        Cancel(ref _panel);
        Cancel(ref _typing);
        _explorer = _recent = _matches = [];
    }

    static void Cancel(ref CancellationTokenSource? source)
    {
        var old = source;
        source = null;
        old?.Cancel();
        old?.Dispose();
    }

    async Task ReadAsync(SemaphoreSlim slot, Func<CancellationToken, Task<IReadOnlyList<string>>> read,
        Action<IReadOnlyList<string>> apply, CancellationToken token)
    {
        IReadOnlyList<string> paths;
        try
        {
            await slot.WaitAsync(token);
            try
            {
                token.ThrowIfCancellationRequested();
                paths = await read(token);
            }
            finally { slot.Release(); }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            _onError(ex);
            return;
        }

        if (token.IsCancellationRequested || paths.Count == 0) return;
        apply(paths);
        Publish();
    }

    void Publish() => _publish(FolderMatch.Compose(_query, _explorer, _recent, _matches));
}
