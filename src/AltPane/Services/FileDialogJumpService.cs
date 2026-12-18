using System.Windows.Interop;
using System.Windows.Threading;
using AltPane.Core.Dialogs;
using AltPane.Core.Input;
using AltPane.Core.Interop;
using AltPane.Core.Layout;
using AltPane.Core.Localization;
using AltPane.Core.Models;
using AltPane.Core.Search;

namespace AltPane;

/// <summary>
/// Shows a folder panel while a file dialog is in front. The WinEvent hooks are the
/// only always-on cost. Explorer windows and Everything run when the panel is shown
/// or the user types.
/// </summary>
internal sealed class FileDialogJumpService : IDisposable
{
    const uint EventForeground = 0x0003;
    const uint EventObjectShow = 0x8002;
    const uint OutOfContext = 0x0000;
    const uint SkipOwnProcess = 0x0002;

    readonly Func<AppSettings> _settings;
    readonly FileIndexService _files;
    readonly Dispatcher _dispatcher;
    readonly FolderMru _mru;
    readonly string _mruPath;
    readonly nint[] _hooks = new nint[2];
    WinEventProc? _callback;
    FileDialogPanel? _panel;
    nint _dialog;
    bool _save;
    NativeRect _lastRect;
    bool _haveRect;
    DispatcherTimer? _follow;
    readonly FolderSuggestions _suggestions;
    readonly SemaphoreSlim _iconSlot = new(1, 1);
    CancellationTokenSource? _icons;
    bool _foregroundPending;
    int _armedVk;
    bool _started;
    // Leave room for a local jump after cancelling a slow network lookup.
    readonly SemaphoreSlim _checks = new(2, 2);
    CancellationTokenSource? _checking;
    bool _navigating;
    bool _readingLocation;
    int _mruRevision;
    bool _disposed;

    public FileDialogJumpService(Func<AppSettings> settings, FileIndexService files, Dispatcher dispatcher)
    {
        _settings = settings;
        _files = files;
        _dispatcher = dispatcher;
        _mruPath = FolderMruStore.DefaultPath();
        _mru = FolderMruStore.Load(_mruPath);
        _suggestions = new FolderSuggestions(
            ExplorerFolders.OpenAsync,
            token => Task.Run(() => RecentFolders.Read(token), token),
            SearchAsync, Publish, AppLog.Error);
    }

    public void Start()
    {
        if (_disposed || _started) return;
        if (!_settings().FileDialogJump) return;
        _callback = OnEvent;
        var flags = OutOfContext | SkipOwnProcess;
        _hooks[0] = NativeMethods.SetWinEventHook(EventForeground, EventForeground, 0, _callback, 0, 0, flags);
        _hooks[1] = NativeMethods.SetWinEventHook(EventObjectShow, EventObjectShow, 0, _callback, 0, 0, flags);
        _started = _hooks[0] != 0 || _hooks[1] != 0;
        if (!_started)
            AppLog.Info("File dialog hook was not installed.");
        else
            AppLog.Info("File dialog quick jump is on.");
    }

    public void ApplySettings()
    {
        if (_settings().FileDialogJump)
        {
            Start();
            if (_panel is { IsVisible: true })
            {
                _panel.SetHint(HotkeyLogic.Format(_settings().FileDialogHotkey ?? HotkeyChord.CtrlG()));
                if (_dialog != 0) Place();
            }
        }
        else
        {
            Detach();
            Stop();
        }
    }

    public void Stop()
    {
        for (var i = 0; i < _hooks.Length; i++)
        {
            if (_hooks[i] == 0) continue;
            NativeMethods.UnhookWinEvent(_hooks[i]);
            _hooks[i] = 0;
        }
        _started = false;
        _callback = null;
    }

    public bool TakeChord(int virtualKey, bool down, ModifierState mods)
    {
        if (!down)
        {
            if (virtualKey != _armedVk) return false;
            _armedVk = 0;
            return true;
        }
        if (_disposed || !_settings().FileDialogJump || _dialog == 0) return false;
        if (!FileDialogHotkey.Matches(_settings().FileDialogHotkey ?? HotkeyChord.CtrlG(), virtualKey, mods))
            return false;
        if (!DialogInFront()) return false;
        _armedVk = virtualKey;
        var dialog = _dialog;
        _dispatcher.BeginInvoke(() =>
        {
            if (dialog == _dialog && DialogInFront()) FocusSearch();
        });
        return true;
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        Detach();
        Stop();
        try { _panel?.Close(); } catch { }
        _panel = null;
    }

    void OnEvent(nint hook, uint eventType, nint hwnd, int idObject, int idChild, uint threadId, uint time)
    {
        // Out-of-context events arrive on the installing dispatcher. Dialog setup
        // can show dozens of child windows in a single burst.
        if (_disposed || _foregroundPending || hwnd == 0 || idObject != 0 || idChild != 0) return;
        try
        {
            if (eventType == EventObjectShow)
            {
                var foreground = NativeMethods.GetForegroundWindow();
                if (foreground == 0 || foreground == _dialog) return;
                if (hwnd != foreground && NativeMethods.GetAncestor(hwnd, 2u) != foreground) return;
            }
            _foregroundPending = true;
            _dispatcher.BeginInvoke(DispatcherPriority.Background, () =>
            {
                _foregroundPending = false;
                if (!_started || _disposed) return;
                var current = NativeMethods.GetForegroundWindow();
                if (current != 0) OnForeground(current);
            });
        }
        catch (Exception ex)
        {
            _foregroundPending = false;
            AppLog.Error(ex);
        }
    }

    void OnForeground(nint hwnd)
    {
        if (_disposed || !_settings().FileDialogJump)
        {
            Detach();
            return;
        }
        if (IsPanel(hwnd)) return;
        NativeMethods.GetWindowThreadProcessId(hwnd, out var pid);
        if (pid == Environment.ProcessId)
        {
            if (_dialog != 0) Detach();
            return;
        }
        if (hwnd == _dialog && NativeMethods.IsWindow(_dialog))
        {
            if (_checking is not null && !_navigating)
                _panel?.Collapse(clearQuery: false);
            EnsureShown();
            return;
        }
        if (FileDialogProbe.TryClassify(hwnd, out var kind, out var save))
        {
            var changed = hwnd != _dialog;
            Attach(hwnd, save);
            if (changed)
                AppLog.Info($"file dialog {kind} {(save ? "save" : "open")}");
            return;
        }
        if (_dialog != 0) Detach();
    }

    void Attach(nint hwnd, bool save)
    {
        var changed = hwnd != _dialog;
        _dialog = hwnd;
        _save = save;
        var panel = EnsurePanel();
        panel.AttachTo(hwnd);
        panel.SetHint(HotkeyLogic.Format(_settings().FileDialogHotkey ?? HotkeyChord.CtrlG()));
        if (changed)
            panel.Collapse(clearQuery: true);
        Place();
        StartFollow();
    }

    void EnsureShown()
    {
        if (_dialog == 0) return;
        Place();
        StartFollow();
    }

    void Detach()
    {
        RememberLocation(_dialog);
        _dialog = 0;
        _haveRect = false;
        _armedVk = 0;
        CloseSuggestions();
        _follow?.Stop();
        if (_panel is null) return;
        try
        {
            new WindowInteropHelper(_panel).Owner = 0;
            if (_panel.IsVisible) _panel.Hide();
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
    }

    bool DialogInFront()
    {
        var foreground = NativeMethods.GetForegroundWindow();
        return _dialog != 0 && (foreground == _dialog || IsPanel(foreground));
    }

    void FocusSearch()
    {
        if (_dialog == 0 || !NativeMethods.IsWindow(_dialog)) return;
        var panel = EnsurePanel();
        if (!panel.IsVisible) EnsureShown();
        panel.FocusSearch();
    }

    void Place()
    {
        if (_panel is null || _dialog == 0 || !NativeMethods.GetWindowRect(_dialog, out var rect)) return;
        var work = MonitorUtil.GetWorkArea(SwitcherPlacement.ActiveWindow, _dialog);
        var scaleX = work.DpiX <= 0 ? 1d : work.DpiX / 96d;
        var scaleY = work.DpiY <= 0 ? 1d : work.DpiY / 96d;
        var edge = _settings().FileDialogPanelEdge;
        var dialog = new RectangleMath.RectI(rect.Left, rect.Top, Math.Max(1, rect.Right - rect.Left), Math.Max(1, rect.Bottom - rect.Top));
        var area = new RectangleMath.RectI(work.X, work.Y, work.Width, work.Height);
        var bar = DialogPanelLayout.Dock(
            dialog,
            area,
            edge,
            Dip(DialogPanelLayout.BarWidthDip, scaleX),
            Dip(DialogPanelLayout.BarHeightDip, scaleY),
            gap: 0,
            inset: Dip(DialogPanelLayout.CornerInsetDip, scaleX),
            buttonReserve: Dip(DialogPanelLayout.ButtonReserveDip, scaleX));
        var listDip = 0;
        if (_panel.IsExpanded)
        {
            var rows = _panel.RowCount;
            listDip = rows <= 0
                ? DialogPanelLayout.EmptyListDip
                : Math.Min(rows, DialogPanelLayout.MaxVisibleRows) * DialogPanelLayout.RowHeightDip;
        }
        var slot = listDip > 0 ? DialogPanelLayout.ExpandUp(bar, area, Dip(listDip, scaleY)) : bar;
        _panel.MoveTo(slot.X, slot.Y, slot.Width, slot.Height, scaleX, scaleY);
        _lastRect = rect;
        _haveRect = true;
    }

    void StartFollow()
    {
        _follow ??= new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(50) };
        _follow.Tick -= OnFollow;
        _follow.Tick += OnFollow;
        _follow.Start();
    }

    void OnFollow(object? sender, EventArgs e)
    {
        if (_dialog == 0 || !NativeMethods.IsWindow(_dialog))
        {
            Detach();
            return;
        }
        var foreground = NativeMethods.GetForegroundWindow();
        if (_navigating) return;
        if (foreground != 0 && foreground != _dialog && !IsPanel(foreground))
        {
            Detach();
            return;
        }
        if (!NativeMethods.GetWindowRect(_dialog, out var rect)) return;
        if (_haveRect && rect.Left == _lastRect.Left && rect.Top == _lastRect.Top && rect.Right == _lastRect.Right && rect.Bottom == _lastRect.Bottom)
            return;
        Place();
    }

    async void OnQuery(string text)
    {
        if (_panel is not { IsExpanded: true }) return;
        _checking?.Cancel();
        try { await _suggestions.QueryAsync(text); }
        catch (Exception ex) { AppLog.Error(ex); }
    }

    Task<IReadOnlyList<string>> SearchAsync(string text, CancellationToken token)
    {
        var settings = _settings();
        var index = _files.Current;
        return Task.Run(() => Search(settings, index, text, token), token);
    }

    static IReadOnlyList<string> Search(AppSettings settings, FileIndex index, string text, CancellationToken token)
    {
        IReadOnlyList<string> everything = [];
        if (settings.UseEverything)
        {
            var query = FolderMatch.EverythingQuery(text);
            everything = new EverythingClient().Query(query, 30, 350, settings.EverythingHttpPort, settings.EverythingHttpFallback).Paths;
        }
        token.ThrowIfCancellationRequested();
        if (everything.Count >= 30)
        {
            var full = FolderMatch.Merge(everything, null, 30);
            if (full.Count == 30) return full;
        }
        var builtin = settings.UseBuiltinFileIndex
            ? FolderMatch.SearchIndex(index, text, settings.EverythingExcludedPaths, 30, token)
            : Array.Empty<string>();
        return FolderMatch.Merge(everything, builtin, 30);
    }

    void Publish(IReadOnlyList<FolderSuggestion> suggestions)
    {
        if (_dialog == 0 || _panel is not { IsExpanded: true }) return;
        CancelIcons();
        var rows = new List<DialogFolderRow>(suggestions.Count);
        var missing = new List<string>();
        foreach (var item in suggestions)
        {
            var icon = IconLoader.Materialize(item.Path, 0);
            if (icon is null) missing.Add(item.Path);
            rows.Add(new DialogFolderRow
            {
                Path = item.Path,
                Name = item.Name,
                Kind = Kind(item.Origin),
                Icon = icon ?? IconLoader.Letter(item.Name)
            });
        }
        _panel.SetRows(rows);
        if (missing.Count == 0) return;
        _icons = new();
        LoadIcons(rows, missing, _icons.Token);
    }

    void CancelIcons()
    {
        _icons?.Cancel();
        _icons?.Dispose();
        _icons = null;
    }

    async void LoadIcons(List<DialogFolderRow> rows, List<string> missing, CancellationToken token)
    {
        try
        {
            await _iconSlot.WaitAsync(token);
            try
            {
                await Task.Run(() =>
                {
                    var edge = IconLoader.RequestEdge();
                    foreach (var path in missing)
                    {
                        if (token.IsCancellationRequested) return;
                        if (ShellIcons.TryFile(path, 0, edge, out var pixels))
                            IconLoader.Keep(path, 0, pixels);
                    }
                }, token);
            }
            finally { _iconSlot.Release(); }
            if (token.IsCancellationRequested || _panel is null) return;
            foreach (var row in rows)
                row.Icon = IconLoader.Materialize(row.Path, 0) ?? row.Icon;
            _panel.RefreshRows();
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex) { AppLog.Error(ex); }
    }

    async Task Navigate(string path)
    {
        var dialog = _dialog;
        if (dialog == 0 || _checking is not null || _navigating) return;
        var thread = NativeMethods.GetWindowThreadProcessId(dialog, out var pid);
        if (thread == 0) { Detach(); return; }

        using var pending = new CancellationTokenSource();
        _checking = pending;
        var token = pending.Token;
        try
        {
            // A disconnected share or a slow automation provider must not block
            // Esc, typing, or switching to a different application's dialog.
            var folder = FolderPath.Normalize(path);
            var surface = await CheckFolderAsync(dialog, folder, token).WaitAsync(token);
            if (token.IsCancellationRequested || dialog != _dialog || !_suggestions.IsOpen
                || !IsPanel(NativeMethods.GetForegroundWindow())
                || thread != NativeMethods.GetWindowThreadProcessId(dialog, out var currentPid) || currentPid != pid)
                return;
            if (surface is null || surface.Kind == FileDialogKind.None)
            {
                var detail = surface is null ? "not-found" : "dialog-gone";
                AppLog.Info($"file dialog jump class= method=none ok=false path={path} detail={detail}");
                return;
            }

            _navigating = true;
            var result = DialogNavigation.Go(surface, folder, _save, onStep: step =>
                AppLog.Info($"file dialog jump class={FileDialogClassifier.DialogClass} kind={surface.Kind} method={step.Method} ok={step.Succeeded} path={path} detail={step.Detail}"));
            if (result.Succeeded) Remember(folder);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            AppLog.Info($"file dialog jump class= method=none ok=false path={path} detail=exception");
        }
        finally
        {
            _checking = null;
            var attempted = _navigating;
            _navigating = false;
            if (attempted && dialog == _dialog && !token.IsCancellationRequested && DialogInFront())
                _panel?.ReturnFocus(dialog);
        }
    }

    async Task<LiveDialogSurface?> CheckFolderAsync(nint dialog, string folder, CancellationToken token)
    {
        // WaitAsync can free the UI immediately, but Directory.Exists and UIA
        // cannot be interrupted. Hold the slot until the actual worker finishes.
        await _checks.WaitAsync(token);
        try
        {
            return await Task.Run(() =>
            {
                if (!FolderPath.IsAbsolute(folder) || !Directory.Exists(folder)) return null;
                token.ThrowIfCancellationRequested();
                return new LiveDialogSurface(dialog);
            }, token);
        }
        finally { _checks.Release(); }
    }

    void Dismiss()
    {
        _panel?.ReturnFocus(_dialog);
    }

    async void RememberLocation(nint dialog)
    {
        // This best-effort UI Automation read used to run during foreground
        // changes, including when the user was trying to leave a hung dialog.
        if (_disposed || _readingLocation || dialog == 0 || !NativeMethods.IsWindow(dialog)) return;
        var revision = _mruRevision;
        _readingLocation = true;
        try
        {
            var address = await Task.Run(() => DialogAddress.Read(dialog));
            if (!_disposed && revision == _mruRevision && FolderPath.IsAbsolute(address)) Remember(address);
        }
        catch (Exception ex) { AppLog.Error(ex); }
        finally { _readingLocation = false; }
    }

    void Remember(string path)
    {
        _mruRevision++;
        var before = _mru.Entries.Count == 0 ? "" : _mru.Entries[0];
        _mru.Remember(path);
        if (_mru.Entries.Count == 0 || string.Equals(before, _mru.Entries[0], StringComparison.OrdinalIgnoreCase))
            return;
        try { FolderMruStore.Save(_mruPath, _mru); }
        catch (Exception ex) { AppLog.Error(ex); }
    }

    FileDialogPanel EnsurePanel()
    {
        if (_panel is { IsLoaded: true }) return _panel;
        _panel = new FileDialogPanel();
        _panel.QueryChanged += OnQuery;
        _panel.NavigateRequested += Navigate;
        _panel.DismissRequested += Dismiss;
        _panel.LayoutChanged += OnPanelLayout;
        _panel.Closed += (_, _) =>
        {
            CloseSuggestions();
            _panel = null;
        };
        _panel.SetHint(HotkeyLogic.Format(_settings().FileDialogHotkey ?? HotkeyChord.CtrlG()));
        return _panel;
    }

    async void OnPanelLayout()
    {
        if (_dialog == 0 || _panel is null) return;
        Place();
        if (!_panel.IsExpanded)
        {
            CloseSuggestions();
            return;
        }
        if (_suggestions.IsOpen) return;
        try { await _suggestions.OpenAsync(_mru.Entries, _panel.Query); }
        catch (Exception ex) { AppLog.Error(ex); }
    }

    void CloseSuggestions()
    {
        _checking?.Cancel();
        _suggestions.Close();
        CancelIcons();
    }

    static int Dip(int dip, double scale) => Math.Max(1, (int)Math.Round(dip * (scale <= 0 ? 1 : scale)));

    bool IsPanel(nint hwnd)
    {
        if (_panel is null || hwnd == 0) return false;
        return new WindowInteropHelper(_panel).Handle == hwnd;
    }

    static string Kind(FolderOrigin origin) => origin switch
    {
        FolderOrigin.Explorer => Localizer.Current["dialog.explorer"],
        FolderOrigin.Recent => Localizer.Current["dialog.recent"],
        _ => Localizer.Current["dialog.search"]
    };
}
