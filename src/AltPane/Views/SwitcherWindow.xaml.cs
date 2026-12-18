using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using AltPane.Core.Apps;
using AltPane.Core.Input;
using AltPane.Core.Search;
using AltPane.Core.Layout;
using AltPane.Core.Load;
using AltPane.Core.Localization;
using AltPane.Core.Models;
using AltPane.Core.Switcher;
using WpfMods = System.Windows.Input.ModifierKeys;

namespace AltPane;

internal enum SwitcherKind
{
    Window,
    App,
    File,
    Calculation,
    FileHint
}

internal sealed class SwitcherRow : INotifyPropertyChanged
{
    ImageSource _icon;

    public SwitcherRow(WindowEntry entry, ImageSource icon, string index, string section = "")
    {
        Kind = SwitcherKind.Window;
        Entry = entry;
        _icon = icon;
        ShowSecondIcon = entry.IsTilePair;
        Title = entry.Title;
        _subtitle = string.IsNullOrWhiteSpace(entry.DisplayProcessName) ? entry.ProcessName : entry.DisplayProcessName;
        IndexLabel = index;
        _section = section ?? "";
    }

    public SwitcherRow(AppHit hit, ImageSource icon, string section, string badge, string subtitle, string index)
    {
        Kind = SwitcherKind.App;
        AppHit = hit;
        _icon = icon;
        Title = hit.App.Name;
        _subtitle = subtitle;
        _section = section ?? "";
        Badge = badge;
        IndexLabel = index;
    }

    public SwitcherRow(SwitcherKind kind, string title, string subtitle, ImageSource icon, string section)
    {
        Kind = kind;
        _icon = icon;
        Title = title;
        _subtitle = subtitle;
        _section = section ?? "";
    }

    public WindowEntry? Entry { get; }
    public bool ShowSecondIcon { get; }
    public AppHit? AppHit { get; }
    public SwitcherKind Kind { get; } = SwitcherKind.Window;
    public string? FilePath { get; init; }
    public bool IsApp => Kind == SwitcherKind.App;
    public string? AppId => AppHit?.App.Id;
    public string Title { get; }
    string _subtitle = "";
    public string Subtitle => _subtitle;

    public void SetSubtitle(string? subtitle)
    {
        subtitle ??= "";
        if (_subtitle == subtitle) return;
        _subtitle = subtitle;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Subtitle)));
    }
    string _section = "";
    public string Section => _section;
    public string Badge { get; } = "";
    public string IndexLabel { get; private set; } = "";
    public string DigitLabel { get; private set; } = "";

    public void SetDigit(string label)
    {
        label ??= "";
        if (DigitLabel == label) return;
        DigitLabel = label;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(DigitLabel)));
    }

    public void SetIndex(string index)
    {
        if (IndexLabel == index) return;
        IndexLabel = index ?? "";
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IndexLabel)));
    }

    public void SetSection(string? section)
    {
        section ??= "";
        if (_section == section) return;
        _section = section;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Section)));
    }
    public string LoadText { get; private set; } = "";
    public double BarWidth { get; private set; }
    public int Heat { get; private set; }
    public bool ShowLoad { get; private set; }
    public string ToolTipText { get; private set; } = "";
    public string MonitorLabel { get; private set; } = "";
    public string KillLabel { get; private set; } = "";
    public System.Windows.Media.Brush MonitorBrush { get; private set; } = System.Windows.Media.Brushes.Transparent;
    public System.Windows.Media.Brush MonitorTint { get; private set; } = System.Windows.Media.Brushes.Transparent;
    string _baseTip = "";
    string _monitorTip = "";

    public void ApplyLoad(bool show, in TaskLoad load)
    {
        string text;
        double bar;
        int heat;
        if (!show)
        {
            text = "";
            bar = 0;
            heat = 0;
        }
        else if (load.ProcessCount <= 0)
        {
            text = "—";
            bar = 0;
            heat = 0;
        }
        else
        {
            text = LoadFormat.Row(load);
            var cpu = load.CpuPercent ?? 0;
            bar = Math.Clamp(cpu, 0, 100) / 100.0 * 40.0;
            heat = (int)LoadHeatMap.Classify(load.CpuPercent, load.WorkingSetBytes);
        }
        var tip = show && load.ProcessCount > 0
            ? $"{Title}\n{Subtitle}  ·  pid {Entry?.KillProcessId}\n{LoadFormat.Cpu(load.CpuPercent)}  ·  {LoadFormat.Bytes(load.WorkingSetBytes)}  ·  {LoadFormat.Bytes(load.PrivateBytes)}"
            : $"{Title}\n{Subtitle}";
        if (ShowLoad != show)
        {
            ShowLoad = show;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ShowLoad)));
        }
        if (LoadText != text)
        {
            LoadText = text;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(LoadText)));
        }
        if (Math.Abs(BarWidth - bar) > 0.01)
        {
            BarWidth = bar;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(BarWidth)));
        }
        if (Heat != heat)
        {
            Heat = heat;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Heat)));
        }
        if (_baseTip != tip)
        {
            _baseTip = tip;
            PublishTip();
        }
    }

    public void SetKillLabel(string label)
    {
        if (KillLabel == label) return;
        KillLabel = label;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(KillLabel)));
    }

    public void ApplyMonitor(bool show, WindowEntry entry, int hostMonitor, string thisScreen)
    {
        var label = show ? MonitorBadge.Label(entry.MonitorNumber, hostMonitor, thisScreen) : "";
        var visible = label.Length > 0;
        var tip = visible
            ? MonitorChrome.Format(entry.MonitorNumber, entry.MonitorWidth, entry.MonitorHeight, entry.MonitorPrimary, entry.MonitorFriendlyName)
            : "";
        if (MonitorLabel == label && _monitorTip == tip) return;
        var labelChanged = MonitorLabel != label;
        MonitorLabel = label;
        _monitorTip = tip;
        if (labelChanged)
        {
            if (visible)
            {
                MonitorBrush = MonitorChrome.Brush(entry.MonitorNumber, 0xFF);
                MonitorTint = MonitorChrome.Brush(entry.MonitorNumber, 0x28);
            }
            else
            {
                MonitorBrush = System.Windows.Media.Brushes.Transparent;
                MonitorTint = System.Windows.Media.Brushes.Transparent;
            }
        }
        PublishTip();
        if (!labelChanged) return;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(MonitorLabel)));
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(MonitorBrush)));
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(MonitorTint)));
    }

    void PublishTip()
    {
        ToolTipText = string.IsNullOrEmpty(_monitorTip)
            ? _baseTip
            : string.IsNullOrEmpty(_baseTip) ? _monitorTip : _baseTip + "\n" + _monitorTip;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ToolTipText)));
    }

    public ImageSource Icon
    {
        get => _icon;
        set
        {
            _icon = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Icon)));
        }
    }

    ImageSource? _secondIcon;
    public ImageSource? SecondIcon
    {
        get => _secondIcon;
        set
        {
            if (ReferenceEquals(_secondIcon, value)) return;
            _secondIcon = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(SecondIcon)));
        }
    }

    double _dragProgress;
    public double DragProgress => _dragProgress;
    public bool DragHot => _dragProgress > 0;

    public void SetDragProgress(double value)
    {
        value = Math.Clamp(value, 0, 1);
        if (Math.Abs(_dragProgress - value) < 0.01) return;
        var wasHot = DragHot;
        _dragProgress = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(DragProgress)));
        if (wasHot != DragHot)
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(DragHot)));
    }

    public event PropertyChangedEventHandler? PropertyChanged;
}

public sealed class SwitcherViewState
{
    public required IReadOnlyList<WindowEntry> Filtered { get; init; }
    public int SelectedIndex { get; init; }
    public required string Query { get; init; }
    public required string Hint { get; init; }
    public required string CountText { get; init; }
    public string? Status { get; init; }
    public bool SearchMode { get; init; }
    public required string EmptyText { get; init; }
    public required IReadOnlyDictionary<long, ImageSource> Icons { get; init; }
    public IReadOnlyDictionary<long, TaskLoad> Loads { get; init; } = new Dictionary<long, TaskLoad>();
    public bool ShowLoad { get; init; }
    public string SystemText { get; init; } = "";
    public string SortText { get; init; } = "";
    public IReadOnlyList<string> GroupSections { get; init; } = Array.Empty<string>();
    public IReadOnlyList<AppHit> Apps { get; init; } = Array.Empty<AppHit>();
    public IReadOnlyDictionary<long, string> Indexes { get; init; } = new Dictionary<long, string>();
    public IReadOnlyList<string> AppIndexes { get; init; } = Array.Empty<string>();
    public IReadOnlyDictionary<string, ImageSource> AppIcons { get; init; } = new Dictionary<string, ImageSource>();
    public string LaunchSection { get; init; } = "";
    public bool AppsMode { get; init; }
    public string OpenBadge { get; init; } = "";
    public string SwitchSubtitle { get; init; } = "";
    public string? CalculationShown { get; init; }
    public string? CalculationPlain { get; init; }
    public IReadOnlyList<FileHit> Files { get; init; } = Array.Empty<FileHit>();
    public bool FileSearchUnavailable { get; init; }
    public FileSearchHint FileHint { get; init; }
    public string ActionHint { get; init; } = "";
    public IReadOnlyList<FrequentApp> Sidebar { get; init; } = Array.Empty<FrequentApp>();
    public IReadOnlyDictionary<string, ImageSource> SidebarIcons { get; init; } = new Dictionary<string, ImageSource>();
    public bool ShowMonitorBadges { get; init; }
    public bool MonitorFilterOn { get; init; }
    public string MonitorFilterText { get; init; } = "";
}

internal sealed class SidebarRow : INotifyPropertyChanged
{
    ImageSource? _icon;
    bool _running;

    public int Index { get; init; }
    public string Key { get; init; } = "";
    public string Name { get; init; } = "";
    public string Shortcut { get; init; } = "";
    public string ToolTip { get; init; } = "";
    public bool Pinned { get; init; }
    public ImageSource? Icon
    {
        get => _icon;
        set
        {
            if (ReferenceEquals(_icon, value)) return;
            _icon = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Icon)));
        }
    }
    public bool Running
    {
        get => _running;
        set
        {
            if (_running == value) return;
            _running = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Running)));
        }
    }
    double _dragProgress;
    public double DragProgress => _dragProgress;
    public bool DragHot => _dragProgress > 0;

    public void SetDragProgress(double value)
    {
        value = Math.Clamp(value, 0, 1);
        if (Math.Abs(_dragProgress - value) < 0.01) return;
        var wasHot = DragHot;
        _dragProgress = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(DragProgress)));
        if (wasHot != DragHot)
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(DragHot)));
    }

    public event PropertyChangedEventHandler? PropertyChanged;
}

public partial class SwitcherWindow : Window
{
    readonly ObservableCollection<SwitcherRow> _rows = new();
    readonly ContextMenu _menu;
    readonly MenuItem _menuClose;
    readonly MenuItem _menuKill;
    readonly MenuItem _menuMin;
    readonly MenuItem _menuMax;
    readonly MenuItem _menuRestore;
    readonly MenuItem _menuKillTree;
    readonly MenuItem _menuLaunch;
    readonly MenuItem _menuAdmin;
    readonly MenuItem _menuLocation;
    readonly MenuItem _menuMove;
    readonly MenuItem _menuStay;
    readonly MenuItem _menuPin;
    readonly MenuItem _menuDemote;
    readonly MenuItem _menuRestorePriority;
    bool _menuForApp;
    bool _menuTile;
    SwitcherKind _menuKind;
    readonly MenuItem _menuCopyPath;
    readonly MenuItem _menuCopyDir;
    readonly MenuItem _menuCopyName;
    readonly ObservableCollection<SidebarRow> _sidebarRows = new();
    readonly ContextMenu _sidebarMenu;
    readonly MenuItem _sidebarPin;
    readonly MenuItem _sidebarUnpin;
    readonly MenuItem _sidebarHide;
    SidebarRow? _sidebarTarget;
    int _extraWidth;
    DispatcherTimer? _toastTimer;
    int _renderedSelection = -2;
    bool _internalEdit;
    int _compositionChars;
    int _queryChars;
    bool _searchMode;
    bool _guard;
    int _holdingActivation;
    nint _previousForeground;
    DateTime _shownAt;
    DateTime _suppressCancelUntil;
    DisplayBounds _host;
    string _thisScreen = "";
    bool _mouseGesture;
    DispatcherTimer? _dragTimer;
    IDataObject? _fileDragData;

    public SwitcherWindow()
    {
        InitializeComponent();
        _menuClose = new MenuItem();
        _menuKill = new MenuItem();
        _menuMin = new MenuItem();
        _menuMax = new MenuItem();
        _menuRestore = new MenuItem();
        _menuKillTree = new MenuItem();
        _menuLaunch = new MenuItem();
        _menuAdmin = new MenuItem();
        _menuLocation = new MenuItem();
        _menuMove = new MenuItem();
        _menuStay = new MenuItem();
        _menuPin = new MenuItem();
        _menuDemote = new MenuItem();
        _menuRestorePriority = new MenuItem();
        _menuCopyPath = new MenuItem();
        _menuCopyDir = new MenuItem();
        _menuCopyName = new MenuItem();
        _menuClose.Click += (_, _) => CloseRequested?.Invoke();
        _menuPin.Click += (_, _) => PinRequested?.Invoke();
        _menuDemote.Click += (_, _) => DemoteRequested?.Invoke();
        _menuRestorePriority.Click += (_, _) => RestorePriorityRequested?.Invoke();
        _menuCopyPath.Click += (_, _) => CopyPathRequested?.Invoke();
        _menuCopyDir.Click += (_, _) => CopyDirectoryRequested?.Invoke();
        _menuCopyName.Click += (_, _) => CopyNameRequested?.Invoke();
        _menuLaunch.Click += (_, _) => { _mouseGesture = true; CommitRequested?.Invoke(); };
        _menuAdmin.Click += (_, _) => { _mouseGesture = true; AdminLaunchRequested?.Invoke(); };
        _menuLocation.Click += (_, _) => RevealRequested?.Invoke();
        _menuKill.Click += (_, _) => KillRequested?.Invoke();
        _menuKillTree.Click += (_, _) => KillTreeRequested?.Invoke();
        _menuMin.Click += (_, _) => MinimizeRequested?.Invoke();
        _menuMax.Click += (_, _) => MaximizeRequested?.Invoke();
        _menuRestore.Click += (_, _) => RestoreRequested?.Invoke();
        _menu = new ContextMenu
        {
            Items =
            {
                _menuPin, _menuDemote, _menuRestorePriority, new Separator(),
                _menuLaunch, _menuAdmin, _menuLocation, _menuCopyPath, _menuCopyDir, _menuCopyName, _menuMove, _menuStay,
                _menuClose, _menuKill, _menuKillTree, new Separator(),
                _menuMin, _menuMax, _menuRestore
            }
        };
        _menuMove.Click += (_, _) => { _mouseGesture = true; ForceMoveRequested?.Invoke(); };
        _menuStay.Click += (_, _) => { _mouseGesture = true; CommitInPlaceRequested?.Invoke(); };
        _menu.Opened += (_, _) => LocalizeMenu();
        WindowList.ItemsSource = _rows;
        WindowList.ContextMenu = _menu;
        _sidebarPin = new MenuItem();
        _sidebarUnpin = new MenuItem();
        _sidebarHide = new MenuItem();
        _sidebarPin.Click += (_, _) => { if (_sidebarTarget is { } row) SidebarPinRequested?.Invoke(row.Key); };
        _sidebarUnpin.Click += (_, _) => { if (_sidebarTarget is { } row) SidebarUnpinRequested?.Invoke(row.Key); };
        _sidebarHide.Click += (_, _) => { if (_sidebarTarget is { } row) SidebarHideRequested?.Invoke(row.Key); };
        _sidebarMenu = new ContextMenu { Items = { _sidebarPin, _sidebarUnpin, _sidebarHide } };
        _sidebarMenu.Opened += (_, _) => LocalizeSidebarMenu();
        SidebarList.ItemsSource = _sidebarRows;
        TextCompositionManager.AddPreviewTextInputStartHandler(SearchBox, (_, e) => NoteComposition(e));
        TextCompositionManager.AddPreviewTextInputUpdateHandler(SearchBox, (_, e) => NoteComposition(e));
        TextCompositionManager.AddPreviewTextInputHandler(SearchBox, (_, _) => ClearComposition());
        TextCompositionManager.AddTextInputStartHandler(SearchBox, (_, e) => NoteComposition(e));
        TextCompositionManager.AddTextInputUpdateHandler(SearchBox, (_, e) => NoteComposition(e));
        TextCompositionManager.AddTextInputHandler(SearchBox, (_, _) => ClearComposition());
        SearchBox.LostFocus += (_, _) => ClearComposition();
        SourceInitialized += (_, _) =>
        {
            var hwnd = new WindowInteropHelper(this).Handle;
            WindowChrome.ApplyToolWindow(hwnd);
            WindowChrome.ApplyBackdrop(hwnd, ThemeService.SwitcherIsDark);
            if (PresentationSource.FromVisual(this) is HwndSource source)
                source.AddHook(PreventBlackFrame);
        };
        ApplyPalette();
        ThemeService.Changed += _ => Dispatcher.BeginInvoke(() =>
        {
            ApplyPalette();
            var hwnd = new WindowInteropHelper(this).Handle;
            if (hwnd != 0) WindowChrome.ApplyBackdrop(hwnd, ThemeService.SwitcherIsDark);
        });
        ApplyStaticText();
        Localizer.Current.LanguageChanged += (_, _) =>
        {
            ApplyStaticText();
            if (!IsVisible) return;
            LabelsRequested?.Invoke();
        };
    }

    System.Windows.ResourceDictionary? _palette;
    bool? _paletteDark;

    /// <summary>
    /// Merges the switcher palette into this window's resources, so the switcher can
    /// stay dark (the default) while settings and other windows follow the app theme.
    /// </summary>
    void ApplyPalette()
    {
        var dark = ThemeService.SwitcherIsDark;
        if (_paletteDark == dark) return;
        var merged = Resources.MergedDictionaries;
        if (_palette is not null) merged.Remove(_palette);
        _palette = ThemeService.Palette(dark);
        merged.Add(_palette);
        _paletteDark = dark;
    }

    public nint Handle => new WindowInteropHelper(this).Handle;
    public static readonly DependencyProperty HoverHighlightProperty = DependencyProperty.Register(
        nameof(HoverHighlight),
        typeof(bool),
        typeof(SwitcherWindow),
        new PropertyMetadata(false));

    /// <summary>
    /// When false, a row under the cursor keeps its normal background.
    /// Selection highlight is separate and stays visible.
    /// </summary>
    public bool HoverHighlight
    {
        get => (bool)GetValue(HoverHighlightProperty);
        set => SetValue(HoverHighlightProperty, value);
    }

    /// <summary>
    /// Screen coordinates of a move. False means the move must not select.
    /// Clicks do not ask this.
    /// </summary>
    public Func<double, double, bool>? AllowHover { get; set; }

    public event Action<int>? WheelRequested;
    public event Action<long>? Hovered;
    public event Action<long>? Invoked;
    public event Action<string>? AppHovered;
    public event Action<string>? AppInvoked;
    public event Action? AdminLaunchRequested;
    public event Action? CommitRequested;
    public event Action? CommitInPlaceRequested;
    public event Action? ForceMoveRequested;
    public event Action? ClearQueryRequested;
    public event Action? CancelRequested;
    /// <summary>Runs on the UI thread before this copy hides.</summary>
    public event Action? Releasing;
    public bool IsSearchMode => _searchMode;
    public int QueryCharCount => Volatile.Read(ref _queryChars);
    /// <summary>WPF composition text is non-empty. An idle IME, or TextInputStart with no string, is not composing.</summary>
    public bool IsImeComposing => Volatile.Read(ref _compositionChars) > 0;
    /// <summary>
    /// Esc goes to the IME only when a composition string exists.
    /// IMM with no context, and ImeProcessedKey on its own, do not count.
    /// </summary>
    public bool EscapeBelongsToIme() => IsImeComposing || ImeComposition.HasComposition(Handle);
    public event Action? SearchRequested;
    public event Action<string>? QueryEdited;
    public event Action<int>? NavigateRequested;
    public event Action? SpaceRequested;
    public event Action? CloseRequested;
    public event Action? KillRequested;
    public event Action? KillTreeRequested;
    public event Action? SortCycleRequested;
    public event Action? MonitorFilterRequested;
    public event Action? LabelsRequested;
    public event Action? MinimizeRequested;
    public event Action? MaximizeRequested;
    public event Action? RestoreRequested;
    public event Action? PinRequested;
    public event Action? DemoteRequested;
    public event Action? RestorePriorityRequested;
    public event Action? CopyPathRequested;
    public event Action? CopyDirectoryRequested;
    public event Action? CopyNameRequested;
    public event Action? RevealRequested;
    public event Action<int>? RowActivated;
    public event Action<int>? RowHovered;
    public event Action<DragHoverTarget>? FileDragHover;
    public Func<bool>? AllowDragHover { get; set; }
    public event Action<int>? SidebarInvoked;
    public event Action<string>? SidebarPinRequested;
    public event Action<string>? SidebarUnpinRequested;
    public event Action<string>? SidebarHideRequested;

    public DisplayBounds Host => _host;
    public Func<nint, bool>? IsCompanion { get; set; }

    public void BindMonitor(DisplayBounds monitor, string thisScreen)
    {
        _host = monitor;
        if (!string.IsNullOrEmpty(thisScreen)) _thisScreen = thisScreen;
    }

    public void RememberForeground(nint hwnd) => _previousForeground = hwnd;

    public bool TakeMouse()
    {
        var mouse = _mouseGesture;
        _mouseGesture = false;
        return mouse;
    }

    public void PushGuard() => _guard = true;

    public void PopGuard() => _guard = false;

    public void Render(SwitcherViewState state)
    {
        _searchMode = state.SearchMode;
        SearchBox.IsReadOnly = !state.SearchMode;
        SearchBox.Focusable = state.SearchMode;
        if (SearchBox.Text != state.Query)
        {
            _internalEdit = true;
            SearchBox.Text = state.Query;
            SearchBox.CaretIndex = SearchBox.Text.Length;
            _internalEdit = false;
        }
        Volatile.Write(ref _queryChars, SearchBox.Text?.Length ?? 0);
        SearchPlaceholder.Text = state.AppsMode ? Localizer.Current["search.apps"] : Localizer.Current["search.placeholder"];
        SearchPlaceholder.Visibility = string.IsNullOrEmpty(SearchBox.Text) ? Visibility.Visible : Visibility.Collapsed;
        HintText.Text = state.Hint;
        ActionHint.Text = state.ActionHint ?? "";
        ActionHintBar.Visibility = string.IsNullOrEmpty(state.ActionHint) ? Visibility.Collapsed : Visibility.Visible;
        CountText.Text = state.CountText;
        SystemText.Text = state.SystemText;
        SystemText.Visibility = state.ShowLoad ? Visibility.Visible : Visibility.Collapsed;
        SortButton.Visibility = state.ShowLoad ? Visibility.Visible : Visibility.Collapsed;
        SortButton.Content = state.SortText;
        DisplayFilterButton.Visibility = state.ShowMonitorBadges ? Visibility.Visible : Visibility.Collapsed;
        DisplayFilterButton.Content = state.MonitorFilterText;
        DisplayFilterButton.Background = state.MonitorFilterOn
            ? BrushOf("SelectedBrush")
            : BrushOf("ButtonBgBrush");
        DisplayFilterButton.BorderBrush = state.MonitorFilterOn
            ? BrushOf("AccentBrush")
            : BrushOf("ButtonBorderBrush");
        StatusText.Text = state.Status ?? "";
        EmptyText.Text = state.EmptyText;
        SyncSidebar(state);
        EmptyText.Visibility = string.IsNullOrEmpty(state.EmptyText) ? Visibility.Collapsed : Visibility.Visible;

        SyncRows(state);
        var kill = Localizer.Current["action.kill"];
        var origin = RowOrigin();

        for (var i = 0; i < state.Filtered.Count && origin + i < _rows.Count; i++)
        {
            var row = _rows[origin + i];
            if (row.Entry is not { } entry) continue;
            row.SetKillLabel(entry.IsTilePair ? "" : kill);
            if (state.Indexes.TryGetValue(entry.Handle, out var index))
                row.SetIndex(index);
            row.SetSection(i < state.GroupSections.Count ? state.GroupSections[i] : "");
            row.SetSubtitle(string.IsNullOrWhiteSpace(entry.DisplayProcessName) ? entry.ProcessName : entry.DisplayProcessName);
            ApplyRowIcons(row, entry, state);
            var load = state.Loads.TryGetValue(entry.Handle, out var found) ? found : default;
            row.ApplyLoad(state.ShowLoad && !entry.IsTilePair, load);
            row.ApplyMonitor(state.ShowMonitorBadges, entry, _host.Number, _thisScreen);
        }
        for (var i = 0; i < _rows.Count; i++)
        {
            _rows[i].SetDigit(DigitSelect.Label(i));
            if (_rows[i].Kind == SwitcherKind.File)
                _rows[i].SetIndex(FileRowBadge.Index(_rows[i].Title));
        }

        for (var i = 0; i < state.Apps.Count; i++)
        {
            var rowIndex = origin + state.Filtered.Count + i;
            if (rowIndex < 0 || rowIndex >= _rows.Count) break;
            var hit = state.Apps[i];
            if (state.AppIcons.TryGetValue(hit.App.Id, out var icon) && !ReferenceEquals(icon, _rows[rowIndex].Icon))
                _rows[rowIndex].Icon = icon;
        }

        var selectionChanged = _renderedSelection != state.SelectedIndex;
        if (WindowList.SelectedIndex != state.SelectedIndex)
            WindowList.SelectedIndex = state.SelectedIndex;
        if (selectionChanged && state.SelectedIndex >= 0 && state.SelectedIndex < _rows.Count)
            WindowList.ScrollIntoView(_rows[state.SelectedIndex]);
        _renderedSelection = state.SelectedIndex;

        var selectedApp = state.SelectedIndex >= origin + state.Filtered.Count
            && state.SelectedIndex < origin + state.Filtered.Count + state.Apps.Count
            ? state.Apps[state.SelectedIndex - origin - state.Filtered.Count]
            : (AppHit?)null;
        _menuAdmin.IsEnabled = selectedApp is { } launch && launch.SwitchHandle == 0 && launch.App.Kind != AppKind.Store;
    }

    public void SuppressCancel(int milliseconds) =>
        _suppressCancelUntil = DateTime.UtcNow.AddMilliseconds(Math.Max(0, milliseconds));

    /// <summary>
    /// Ignore the deactivate that our own Activate / SetForegroundWindow raises.
    /// A later click on another window still closes the switcher.
    /// </summary>
    public void HoldActivation() => _holdingActivation++;

    public void ReleaseActivation()
    {
        if (_holdingActivation > 0) _holdingActivation--;
    }

    /// <summary>
    /// Place this instance on <see cref="Host"/> using that monitor's DPI.
    /// Only the anchor activates. The others use SWP_NOACTIVATE so they do not steal the keyboard.
    /// </summary>
    public void EnsureHwnd() => _ = new WindowInteropHelper(this).EnsureHandle();

    public void PlaceOffscreen(SwitcherSize size) => Place(size, activate: false, offscreen: true);

    public void Place(SwitcherSize size, bool activate) => Place(size, activate, offscreen: false);

    void Place(SwitcherSize size, bool activate, bool offscreen)
    {
        _shownAt = DateTime.UtcNow;
        var (width, height) = SwitcherMetrics.GetSize(size);
        width += _extraWidth;
        Width = width;
        Height = height;
        var reveal = !IsVisible;
        if (reveal) Opacity = 0;
        // Show() maps the window before WPF has laid out or rendered it, so the frame and
        // background reached the screen first and the rows a moment later. Opacity does not
        // help (it is ignored without AllowsTransparency), so the window stays DWM-cloaked
        // until the first frame with content has been handed to the compositor.
        var cloaking = reveal && !offscreen && TryCloak(new WindowInteropHelper(this).EnsureHandle());
        ShowActivated = false;
        if (!IsVisible) Show();
        UpdateLayout();
        var monitor = _host;
        var scaleX = monitor.DpiX <= 0 ? 1d : monitor.DpiX / 96d;
        var scaleY = monitor.DpiY <= 0 ? 1d : monitor.DpiY / 96d;
        var physicalW = Math.Max(1, (int)Math.Round(width * scaleX));
        var physicalH = Math.Max(1, (int)Math.Round(height * scaleY));
        var hwnd = new WindowInteropHelper(this).Handle;
        if (offscreen)
        {
            NativeMethods.SetWindowPos(hwnd, NativeMethods.HwndBottom, -32000, -32000, physicalW, physicalH, NativeMethods.SwpNoActivate | NativeMethods.SwpShowWindow);
            Uncloak();
            return;
        }

        ShowActivated = activate;
        var centered = RectangleMath.Center(
            new RectangleMath.RectI(monitor.X, monitor.Y, Math.Max(1, monitor.Width), Math.Max(1, monitor.Height)),
            physicalW,
            physicalH);
        var flags = activate ? NativeMethods.SwpShowWindow : NativeMethods.SwpShowWindow | NativeMethods.SwpNoActivate;
        NativeMethods.SetWindowPos(hwnd, new nint(-1), centered.X, centered.Y, centered.Width, centered.Height, flags);
        if (PresentationSource.FromVisual(this)?.CompositionTarget is { } target)
        {
            var origin = target.TransformFromDevice.Transform(new Point(centered.X, centered.Y));
            Left = origin.X;
            Top = origin.Y;
        }
        if (reveal) Opacity = 1;
        if (reveal) ScheduleReveal(cloaking);
        if (!activate) return;
        Activate();
        if (NativeMethods.GetForegroundWindow() != hwnd)
            WindowActions.TryActivate(hwnd);
    }

    bool _cloaked;
    int _cloakGeneration;

    /// <summary>Raised once the first frame with content has been committed and the window is uncloaked.</summary>
    public event Action? ContentRevealed;

    bool TryCloak(nint hwnd)
    {
        if (hwnd == 0) return false;
        try
        {
            var on = 1;
            _cloaked = NativeMethods.DwmSetWindowAttribute(hwnd, NativeMethods.DwmwaCloak, ref on, sizeof(int)) == 0;
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            _cloaked = false;
        }
        return _cloaked;
    }

    void Uncloak()
    {
        if (!_cloaked) return;
        _cloaked = false;
        try
        {
            var hwnd = new WindowInteropHelper(this).Handle;
            if (hwnd == 0) return;
            var off = 0;
            NativeMethods.DwmSetWindowAttribute(hwnd, NativeMethods.DwmwaCloak, ref off, sizeof(int));
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
    }

    /// <summary>
    /// Layout is already done. The render pass WPF queued at Render priority runs before the
    /// first hop, and the second hop (Loaded) runs once the Render queue is empty, so the frame
    /// with rows is committed before DWM shows the window. A hide or a newer open cancels it.
    /// </summary>
    void ScheduleReveal(bool cloaked)
    {
        var generation = ++_cloakGeneration;
        Dispatcher.BeginInvoke(DispatcherPriority.Render, new Action(() =>
        {
            if (generation != _cloakGeneration) return;
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, new Action(() =>
            {
                if (generation != _cloakGeneration) return;
                if (cloaked) Uncloak();
                ContentRevealed?.Invoke();
            }));
        }));
    }

    public void HideSwitcher()
    {
        StopFileDrag(notify: false);
        _cloakGeneration++;
        if (IsVisible) Hide();
        Uncloak();
    }

    /// <summary>Drop the realized row tree while the window is hidden. The next open fills it again.</summary>
    public void ReleaseIdleVisuals()
    {
        if (IsVisible) return;
        if (_rows.Count > 0) _rows.Clear();
        if (_sidebarRows.Count > 0) _sidebarRows.Clear();
    }

    public void ForceClose()
    {
        _guard = true;
        Close();
    }

    public void RunGuarded(Action action)
    {
        _guard = true;
        try { action(); }
        finally { _guard = false; }
    }

    public void FocusSearch()
    {
        _searchMode = true;
        SearchBox.IsReadOnly = false;
        SearchBox.Focusable = true;
        SearchBox.Focus();
        Keyboard.Focus(SearchBox);
        SearchBox.CaretIndex = SearchBox.Text.Length;
    }

    /// <summary>
    /// Take the foreground after the trigger key is released. SendInput has already run,
    /// which is what lets SetForegroundWindow succeed under the foreground lock.
    /// The deck posts a second attempt so the search box still receives IME keys if the
    /// first activation lands before the window is ready.
    /// </summary>
    public void ClaimKeyboard()
    {
        var hwnd = Handle;
        HoldActivation();
        try
        {
            if (hwnd != 0)
                WindowActions.TryActivate(hwnd);
            FocusSearch();
        }
        finally
        {
            ReleaseActivation();
        }
    }

    protected override void OnPreviewKeyDown(KeyEventArgs e)
    {
        base.OnPreviewKeyDown(e);
        // Esc is handled here unless a composition string is actually present.
        // ImeProcessedKey with an empty composition is not composition: Chinese IMEs
        // raise it while the search box is merely focused.
        var key = e.Key == Key.System ? e.SystemKey : e.Key;
        if (key == Key.Escape || e.ImeProcessedKey == Key.Escape)
        {
            if (EscapeBelongsToIme()) return;
            if (EscAction.Decide(imeComposing: false, hasQuery: !string.IsNullOrEmpty(SearchBox.Text)) == EscDecision.ClearQuery)
                ClearQueryRequested?.Invoke();
            else
                CancelRequested?.Invoke();
            e.Handled = true;
            return;
        }
        if (IsImeComposing) return;
        if (!_searchMode || e.ImeProcessedKey != Key.None) return;
        var mods = Keyboard.Modifiers;
        if (key is Key.LeftAlt or Key.RightAlt
            && !mods.HasFlag(WpfMods.Control)
            && !mods.HasFlag(WpfMods.Shift)
            && !mods.HasFlag(WpfMods.Windows))
        {
            // A bare Alt would open the window menu and steal the next character from the IME.
            // Alt combined with Shift or Ctrl (IME switching, AltGr) is left for the text box.
            e.Handled = true;
            return;
        }
        if (mods.HasFlag(WpfMods.Control))
        {
            switch (key)
            {
                case Key.W:
                    CloseRequested?.Invoke();
                    e.Handled = true;
                    return;
                case Key.M when mods.HasFlag(WpfMods.Shift):
                    MaximizeRequested?.Invoke();
                    e.Handled = true;
                    return;
                case Key.M:
                    MinimizeRequested?.Invoke();
                    e.Handled = true;
                    return;
                case Key.R:
                    RestoreRequested?.Invoke();
                    e.Handled = true;
                    return;
            }
        }

        switch (key)
        {
            case Key.Enter when mods.HasFlag(WpfMods.Control) && mods.HasFlag(WpfMods.Shift):
                AdminLaunchRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.Enter when mods.HasFlag(WpfMods.Control):
                RevealRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.Enter when mods.HasFlag(WpfMods.Shift):
                CommitInPlaceRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.Enter:
                CommitRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.Up:
            case Key.Left:
                NavigateRequested?.Invoke(-1);
                e.Handled = true;
                break;
            case Key.Down:
                NavigateRequested?.Invoke(1);
                e.Handled = true;
                break;
            case Key.Right when mods == WpfMods.None:
                if (_searchMode && SearchBox.SelectionLength == 0 && SearchBox.CaretIndex < (SearchBox.Text?.Length ?? 0))
                    break;
                OpenActions();
                e.Handled = true;
                break;
            case Key.C when mods.HasFlag(WpfMods.Control) && !mods.HasFlag(WpfMods.Alt) && !mods.HasFlag(WpfMods.Windows):
                if (mods.HasFlag(WpfMods.Shift))
                {
                    CopyDirectoryRequested?.Invoke();
                    e.Handled = true;
                    break;
                }
                if (SearchBox.SelectionLength > 0) break;
                CopyPathRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.O when mods.HasFlag(WpfMods.Control) && !mods.HasFlag(WpfMods.Shift) && !mods.HasFlag(WpfMods.Alt) && !mods.HasFlag(WpfMods.Windows):
                OpenActions();
                e.Handled = true;
                break;
            case Key.Home:
                NavigateRequested?.Invoke(int.MinValue);
                e.Handled = true;
                break;
            case Key.End:
                NavigateRequested?.Invoke(int.MaxValue);
                e.Handled = true;
                break;
            case Key.Prior:
                NavigateRequested?.Invoke(-SwitcherSession.PageSize);
                e.Handled = true;
                break;
            case Key.Next:
                NavigateRequested?.Invoke(SwitcherSession.PageSize);
                e.Handled = true;
                break;
            case Key.Tab:
                NavigateRequested?.Invoke(mods.HasFlag(WpfMods.Shift) ? -1 : 1);
                e.Handled = true;
                break;
            case Key.Space when mods == WpfMods.None && string.IsNullOrEmpty(SearchBox.Text):
                SpaceRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.Delete when mods.HasFlag(WpfMods.Shift) && !mods.HasFlag(WpfMods.Control):
                KillRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.Delete when !mods.HasFlag(WpfMods.Control) && !mods.HasFlag(WpfMods.Alt):
                CloseRequested?.Invoke();
                e.Handled = true;
                break;
            case Key.D when mods.HasFlag(WpfMods.Control) && mods.HasFlag(WpfMods.Shift) && !mods.HasFlag(WpfMods.Alt):
                MonitorFilterRequested?.Invoke();
                e.Handled = true;
                break;
        }
    }

    protected override void OnDeactivated(EventArgs e)
    {
        base.OnDeactivated(e);
        if (_guard || !IsVisible) return;
        var foreground = NativeMethods.GetForegroundWindow();
        var age = (int)(DateTime.UtcNow - _shownAt).TotalMilliseconds;
        if (!SwitcherCleanup.ShouldDismiss(
                (long)foreground,
                (long)Handle,
                IsCompanion?.Invoke(foreground) == true,
                _holdingActivation > 0,
                (long)_previousForeground,
                age,
                SwitcherCleanup.IsImeUiClass(ClassNameOf(foreground))))
            return;
        Releasing?.Invoke();
        CancelRequested?.Invoke();
    }

    /// <summary>
    /// A borderless window's default non-client paint fills the client black when it deactivates.
    /// </summary>
    static nint PreventBlackFrame(nint hwnd, int msg, nint wParam, nint lParam, ref bool handled)
    {
        if (msg != 0x0086) return 0;
        handled = true;
        return 1;
    }

    protected override void OnClosed(EventArgs e) => base.OnClosed(e);

    protected override void OnClosing(CancelEventArgs e)
    {
        if (!_guard)
        {
            e.Cancel = true;
            Releasing?.Invoke();
            CancelRequested?.Invoke();
            return;
        }
        base.OnClosing(e);
    }

    void ApplyStaticText()
    {
        var loc = Localizer.Current;
        SearchPlaceholder.Text = loc["search.placeholder"];
        if (SidebarTitle is not null) SidebarTitle.Text = loc["sidebar.title"];
        _thisScreen = loc["monitor.thisScreen"];
        var kill = loc["action.kill"];
        foreach (var row in _rows)
            row.SetKillLabel(row.IsApp || row.Entry?.IsTilePair == true ? "" : kill);
        DisplayFilterButton.Content = loc["monitor.only"];
        DisplayFilterButton.ToolTip = loc["monitor.onlyTip"];
        LocalizeMenu();
    }

    void Sort_Click(object sender, RoutedEventArgs e) => SortCycleRequested?.Invoke();

    void DisplayFilter_Click(object sender, RoutedEventArgs e) => MonitorFilterRequested?.Invoke();

    System.Windows.Media.Brush BrushOf(string key) =>
        TryFindResource(key) as System.Windows.Media.Brush ?? System.Windows.Media.Brushes.Transparent;

    public void OpenActions()
    {
        if (WindowList.SelectedItem is SwitcherRow row)
        {
            _menuKind = row.Kind;
            _menuForApp = row.IsApp;
            _menuTile = row.Entry?.IsTilePair == true;
        }
        LocalizeMenu();
        _menu.PlacementTarget = WindowList;
        _menu.IsOpen = true;
    }

    public void ShowToast(string text)
    {
        ToastText.Text = text;
        Toast.Visibility = Visibility.Visible;
        _toastTimer ??= new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(1100) };
        _toastTimer.Stop();
        _toastTimer.Tick -= HideToast;
        _toastTimer.Tick += HideToast;
        _toastTimer.Start();
    }

    void HideToast(object? sender, EventArgs e)
    {
        _toastTimer?.Stop();
        Toast.Visibility = Visibility.Collapsed;
    }

    static object MenuHeader(string label, string shortcut)
    {
        var panel = new DockPanel { LastChildFill = true };
        if (!string.IsNullOrEmpty(shortcut))
        {
            var key = new TextBlock
            {
                Text = shortcut,
                Margin = new Thickness(28, 0, 0, 0),
                Opacity = 0.65,
                HorizontalAlignment = HorizontalAlignment.Right
            };
            DockPanel.SetDock(key, Dock.Right);
            panel.Children.Add(key);
        }
        panel.Children.Add(new TextBlock { Text = label });
        return panel;
    }

    void LocalizeMenu()
    {
        var loc = Localizer.Current;
        _menuClose.Header = loc["menu.close"];
        _menuKill.Header = loc["menu.kill"];
        _menuKillTree.Header = loc["menu.killTree"];
        _menuMin.Header = loc["menu.minimize"];
        _menuMax.Header = loc["menu.maximize"];
        _menuRestore.Header = loc["menu.restore"];
        var switching = WindowList.SelectedItem is SwitcherRow { IsApp: true, Badge.Length: > 0 };
        _menuLaunch.Header = MenuHeader(loc[switching ? "launch.switch" : "launch.open"], "Enter");
        _menuAdmin.Header = MenuHeader(loc["launch.admin"], "Ctrl+Shift+Enter");
        _menuLocation.Header = MenuHeader(loc["launch.location"], "Ctrl+Enter");
        _menuCopyPath.Header = MenuHeader("复制路径", "Ctrl+C");
        _menuCopyDir.Header = MenuHeader("复制目录路径", "Ctrl+Shift+C");
        _menuCopyName.Header = MenuHeader("复制目录名", "");
        _menuMove.Header = MenuHeader(loc["menu.moveHere"], "");
        _menuStay.Header = MenuHeader(loc["menu.stay"], "Shift+Enter");
        _menuPin.Header = MenuHeader(loc["menu.pin"], "Ctrl+Shift+P");
        _menuDemote.Header = MenuHeader(loc["menu.demote"], "Ctrl+Shift+B");
        _menuRestorePriority.Header = MenuHeader(loc["menu.restorePriority"], "Ctrl+Shift+U");
        _menuClose.Header = MenuHeader(loc["menu.close"], "Delete");
        _menuKill.Header = MenuHeader(loc["menu.kill"], "Shift+Delete");
        _menuKillTree.Header = MenuHeader(loc["menu.killTree"], "");
        _menuMin.Header = MenuHeader(loc["menu.minimize"], "Ctrl+M");
        _menuMax.Header = MenuHeader(loc["menu.maximize"], "Ctrl+Shift+M");
        _menuRestore.Header = MenuHeader(loc["menu.restore"], "Ctrl+R");
        var pathRow = _menuKind is SwitcherKind.File or SwitcherKind.Window or SwitcherKind.App;
        var app = _menuKind == SwitcherKind.App ? Visibility.Visible : Visibility.Collapsed;
        var window = _menuKind == SwitcherKind.Window && !_menuTile ? Visibility.Visible : Visibility.Collapsed;
        var path = pathRow ? Visibility.Visible : Visibility.Collapsed;
        _menuCopyPath.Visibility = path;
        _menuCopyDir.Visibility = path;
        _menuCopyName.Visibility = path;
        _menuLocation.Visibility = path;
        _menuLaunch.Visibility = app;
        _menuAdmin.Visibility = app;
        _menuClose.Visibility = window;
        _menuKill.Visibility = window;
        _menuKillTree.Visibility = window;
        _menuMin.Visibility = window;
        _menuMax.Visibility = window;
        _menuRestore.Visibility = window;
        _menuPin.Visibility = window;
        _menuDemote.Visibility = window;
        _menuRestorePriority.Visibility = window;
    }

    int RowOrigin() => _rows.Count > 0 && _rows[0].Kind == SwitcherKind.Calculation ? 1 : 0;

    void SyncRows(SwitcherViewState state)
    {
        EnsurePrefix(state);
        var windowCount = WindowRowCount();
        if (!SameWindowOrder(state, windowCount))
        {
            if (SharesRelativeOrder(state, windowCount))
                EditWindowRows(state, windowCount);
            else
                ReplaceWindowRows(state);
        }

        SyncAppRows(state, RowOrigin() + WindowRowCount());
        SyncTail(state, RowOrigin() + WindowRowCount() + state.Apps.Count);
    }

    void EnsurePrefix(SwitcherViewState state)
    {
        var want = !string.IsNullOrEmpty(state.CalculationShown);
        var has = _rows.Count > 0 && _rows[0].Kind == SwitcherKind.Calculation;
        if (want && has)
        {
            if (_rows[0].Title != state.CalculationShown)
                _rows[0] = new SwitcherRow(SwitcherKind.Calculation, state.CalculationShown!, "", IconLoader.Letter("="), "")
                {
                    FilePath = state.CalculationPlain
                };
            return;
        }
        if (want)
            _rows.Insert(0, new SwitcherRow(SwitcherKind.Calculation, state.CalculationShown!, "", IconLoader.Letter("="), "")
            {
                FilePath = state.CalculationPlain
            });
        else if (has)
            _rows.RemoveAt(0);
    }

    void SyncTail(SwitcherViewState state, int start)
    {
        var files = state.Files ?? Array.Empty<FileHit>();
        var loc = Localizer.Current;
        var section = loc[FileSearchRouter.SectionKey(state.FileHint)];
        if (!state.FileSearchUnavailable && SameFiles(start, files))
        {
            for (var i = 0; i < files.Count; i++)
            {
                if (i == 0) _rows[start].SetSection(section);
                var icon = IconLoader.Cached(files[i].FullPath, 0);
                if (icon is not null && !ReferenceEquals(icon, _rows[start + i].Icon))
                    _rows[start + i].Icon = icon;
            }
            return;
        }
        while (_rows.Count > start)
            _rows.RemoveAt(_rows.Count - 1);
        for (var i = 0; i < files.Count; i++)
        {
            var file = files[i];
            var row = new SwitcherRow(SwitcherKind.File, file.Name, file.Directory, IconLoader.Cached(file.FullPath, 0) ?? IconLoader.Letter(ExtensionOf(file.Name)), i == 0 ? section : "")
            {
                FilePath = file.FullPath
            };
            row.SetIndex(FileRowBadge.Index(file.Name));
            _rows.Add(row);
        }
        if (state.FileSearchUnavailable)
        {
            var (title, subtitle) = state.FileHint switch
            {
                FileSearchHint.IpcFailed => (loc["file.ipcFailed"], loc["file.ipcFailedHint"]),
                FileSearchHint.Http => (loc["file.http"], loc["file.httpHint"]),
                _ => (loc["file.notRunning"], loc["file.notRunningHint"])
            };
            _rows.Add(new SwitcherRow(
                SwitcherKind.FileHint,
                title,
                subtitle,
                IconLoader.Letter("E"),
                files.Count == 0 ? loc["file.section"] : ""));
        }
    }

    bool SameFiles(int start, IReadOnlyList<FileHit> files)
    {
        if (_rows.Count - start != files.Count) return false;
        for (var i = 0; i < files.Count; i++)
        {
            var row = _rows[start + i];
            if (row.Kind != SwitcherKind.File) return false;
            if (!string.Equals(row.FilePath, files[i].FullPath, StringComparison.OrdinalIgnoreCase)) return false;
        }
        return true;
    }

    static string ExtensionOf(string name)
    {
        var dot = name.LastIndexOf('.');
        if (dot < 0 || dot == name.Length - 1) return name;
        return name[(dot + 1)..];
    }

    int WindowRowCount()
    {
        var count = 0;
        var index = RowOrigin();
        while (index < _rows.Count && _rows[index].Kind == SwitcherKind.Window)
        {
            count++;
            index++;
        }
        return count;
    }

    bool SameWindowOrder(SwitcherViewState state, int windowCount)
    {
        if (windowCount != state.Filtered.Count) return false;
        var origin = RowOrigin();
        for (var i = 0; i < windowCount; i++)
        {
            if (origin + i >= _rows.Count) return false;
            if (_rows[origin + i].Entry?.Handle != state.Filtered[i].Handle) return false;
        }
        return true;
    }

    bool SharesRelativeOrder(SwitcherViewState state, int windowCount)
    {
        var want = new HashSet<long>();
        foreach (var entry in state.Filtered)
            want.Add(entry.Handle);
        var current = new HashSet<long>();
        var kept = new List<long>();
        var origin = RowOrigin();
        for (var i = 0; i < windowCount; i++)
        {
            var handle = origin + i < _rows.Count ? _rows[origin + i].Entry?.Handle ?? 0 : 0;
            current.Add(handle);
            if (want.Contains(handle)) kept.Add(handle);
        }
        var fromDesired = new List<long>();
        foreach (var entry in state.Filtered)
        {
            if (current.Contains(entry.Handle)) fromDesired.Add(entry.Handle);
        }
        if (kept.Count != fromDesired.Count) return false;
        for (var i = 0; i < kept.Count; i++)
        {
            if (kept[i] != fromDesired[i]) return false;
        }
        return true;
    }

    void EditWindowRows(SwitcherViewState state, int windowCount)
    {
        var wanted = new HashSet<long>(state.Filtered.Select(entry => entry.Handle));
        var desired = 0;
        var row = RowOrigin();
        var end = row + windowCount;
        while (desired < state.Filtered.Count || row < end)
        {
            var current = row < end && row < _rows.Count ? _rows[row].Entry?.Handle ?? 0 : 0;
            var matches = row < end
                && desired < state.Filtered.Count
                && current == state.Filtered[desired].Handle;
            if (matches)
            {
                desired++;
                row++;
                continue;
            }
            if (row < end && (desired >= state.Filtered.Count || !wanted.Contains(current)))
            {
                _rows.RemoveAt(row);
                end--;
                continue;
            }
            InsertWindowRow(state, desired, row);
            desired++;
            row++;
            end++;
        }
    }

    void ReplaceWindowRows(SwitcherViewState state)
    {
        var origin = RowOrigin();
        var windowCount = WindowRowCount();
        for (var i = windowCount - 1; i >= 0; i--)
            _rows.RemoveAt(origin + i);
        for (var i = 0; i < state.Filtered.Count; i++)
            InsertWindowRow(state, i, origin + i);
    }

    static void ApplyRowIcons(SwitcherRow row, WindowEntry entry, SwitcherViewState state)
    {
        ImageSource? primary = null;
        ImageSource? second = null;
        if (entry.IsTilePair)
        {
            state.Icons.TryGetValue(entry.TileLeft, out primary);
            state.Icons.TryGetValue(entry.TileRight, out second);
            second ??= IconLoader.Letter(string.IsNullOrWhiteSpace(entry.SecondTitle) ? entry.Title : entry.SecondTitle);
        }
        if (primary is null && !state.Icons.TryGetValue(entry.Handle, out primary))
            primary = IconLoader.Letter(entry.Title);
        if (!ReferenceEquals(primary, row.Icon))
            row.Icon = primary ?? IconLoader.Letter(entry.Title);
        if (entry.IsTilePair && !ReferenceEquals(second, row.SecondIcon))
            row.SecondIcon = second;
    }

    void InsertWindowRow(SwitcherViewState state, int filteredIndex, int rowIndex)
    {
        var entry = state.Filtered[filteredIndex];
        state.Icons.TryGetValue(entry.Handle, out var icon);
        state.Indexes.TryGetValue(entry.Handle, out var index);
        var section = filteredIndex < state.GroupSections.Count ? state.GroupSections[filteredIndex] : "";
        var row = new SwitcherRow(entry, icon ?? IconLoader.Letter(entry.Title), index ?? "", section);
        ApplyRowIcons(row, entry, state);
        row.SetKillLabel(entry.IsTilePair ? "" : Localizer.Current["action.kill"]);
        row.ApplyLoad(state.ShowLoad && !entry.IsTilePair, default);
        row.ApplyMonitor(state.ShowMonitorBadges, entry, _host.Number, _thisScreen);
        _rows.Insert(rowIndex, row);
    }

    void SyncAppRows(SwitcherViewState state, int windowCount)
    {
        var same = _rows.Count - windowCount == state.Apps.Count;
        if (same)
        {
            for (var i = 0; i < state.Apps.Count; i++)
            {
                var row = _rows[windowCount + i];
                if (!string.Equals(row.AppId, state.Apps[i].App.Id, StringComparison.OrdinalIgnoreCase))
                {
                    same = false;
                    break;
                }
                if ((row.Badge.Length > 0) != (state.Apps[i].SwitchHandle != 0))
                {
                    same = false;
                    break;
                }
                var wantIndex = i < state.AppIndexes.Count ? state.AppIndexes[i] : "";
                if (!string.Equals(row.IndexLabel, wantIndex, StringComparison.Ordinal))
                {
                    same = false;
                    break;
                }
            }
        }
        if (same) return;
        while (_rows.Count > windowCount)
            _rows.RemoveAt(_rows.Count - 1);
        for (var i = 0; i < state.Apps.Count; i++)
        {
            var hit = state.Apps[i];
            state.AppIcons.TryGetValue(hit.App.Id, out var icon);
            var subtitle = hit.SwitchHandle != 0
                ? state.SwitchSubtitle
                : string.IsNullOrWhiteSpace(hit.App.ProcessName) ? hit.App.Name : hit.App.ProcessName;
            _rows.Add(new SwitcherRow(
                hit,
                icon ?? IconLoader.Letter(hit.App.Name),
                i == 0 ? state.LaunchSection : "",
                hit.SwitchHandle != 0 ? state.OpenBadge : "",
                subtitle,
                i < state.AppIndexes.Count ? state.AppIndexes[i] : ""));
        }
    }

    SwitcherRow? RowFrom(object sender)
    {
        if (sender is ListBoxItem item && item.DataContext is SwitcherRow row) return row;
        return null;
    }

    SwitcherRow? RowAt(MouseEventArgs e)
    {
        var element = e.OriginalSource as DependencyObject;
        while (element is not null && element is not ListBoxItem)
            element = VisualTreeHelper.GetParent(element);
        return element is ListBoxItem item ? item.DataContext as SwitcherRow : null;
    }

    void SyncSidebar(SwitcherViewState state)
    {
        var apps = state.Sidebar ?? Array.Empty<FrequentApp>();
        var show = apps.Count > 0;
        SidebarHost.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        _extraWidth = show ? 84 : 0;
        SidebarTitle.Text = Localizer.Current["sidebar.title"];
        var same = _sidebarRows.Count == apps.Count;
        if (same)
        {
            for (var i = 0; i < apps.Count; i++)
            {
                if (!string.Equals(_sidebarRows[i].Key, apps[i].Key, StringComparison.OrdinalIgnoreCase)
                    || _sidebarRows[i].Pinned != apps[i].Pinned)
                {
                    same = false;
                    break;
                }
            }
        }
        if (!same)
        {
            _sidebarRows.Clear();
            for (var i = 0; i < apps.Count; i++)
                _sidebarRows.Add(MakeSidebarRow(i, apps[i], state.SidebarIcons));
            return;
        }
        for (var i = 0; i < apps.Count; i++)
        {
            var row = _sidebarRows[i];
            row.Running = apps[i].Running;
            if (state.SidebarIcons.TryGetValue(apps[i].Key, out var icon) && !ReferenceEquals(icon, row.Icon))
                row.Icon = icon;
        }
    }

    static SidebarRow MakeSidebarRow(int index, FrequentApp app, IReadOnlyDictionary<string, ImageSource> icons)
    {
        icons.TryGetValue(app.Key, out var icon);
        var tip = string.IsNullOrWhiteSpace(app.LaunchPath) ? app.Name : app.Name + "\n" + app.LaunchPath;
        return new SidebarRow
        {
            Index = index,
            Key = app.Key,
            Name = app.Name,
            Shortcut = string.IsNullOrEmpty(app.Shortcut) ? SidebarShortcuts.Label(index) : app.Shortcut,
            ToolTip = tip,
            Pinned = app.Pinned,
            Running = app.Running,
            Icon = icon ?? IconLoader.Letter(app.Name)
        };
    }

    void LocalizeSidebarMenu()
    {
        var loc = Localizer.Current;
        _sidebarPin.Header = loc["menu.sidebarPin"];
        _sidebarUnpin.Header = loc["menu.sidebarUnpin"];
        _sidebarHide.Header = loc["menu.sidebarHide"];
        var pinned = _sidebarTarget?.Pinned == true;
        _sidebarPin.Visibility = pinned ? Visibility.Collapsed : Visibility.Visible;
        _sidebarUnpin.Visibility = pinned ? Visibility.Visible : Visibility.Collapsed;
    }

    void SidebarItem_MouseMove(object sender, MouseEventArgs e)
    {
        var screen = PointToScreen(e.GetPosition(this));
        AllowHover?.Invoke(screen.X, screen.Y);
    }

    void SidebarItem_Click(object sender, MouseButtonEventArgs e)
    {
        if (sender is not FrameworkElement { DataContext: SidebarRow row }) return;
        _mouseGesture = true;
        SidebarInvoked?.Invoke(row.Index);
        e.Handled = true;
    }

    void SidebarItem_RightClick(object sender, MouseButtonEventArgs e)
    {
        if (sender is not FrameworkElement { DataContext: SidebarRow row }) return;
        _sidebarTarget = row;
        LocalizeSidebarMenu();
        _sidebarMenu.PlacementTarget = (UIElement)sender;
        _sidebarMenu.IsOpen = true;
        e.Handled = true;
    }

    void Item_MouseMove(object sender, MouseEventArgs e)
    {
        var screen = PointToScreen(e.GetPosition(this));
        if (AllowHover?.Invoke(screen.X, screen.Y) != true) return;
        if (RowFrom(sender) is not { } row) return;
        if (row.Kind is SwitcherKind.File or SwitcherKind.Calculation or SwitcherKind.FileHint)
            RowHovered?.Invoke(_rows.IndexOf(row));
        else if (row.Entry is { } entry) Hovered?.Invoke(entry.Handle);
        else if (row.AppId is { } id) AppHovered?.Invoke(id);
    }

    void Item_Click(object sender, MouseButtonEventArgs e)
    {
        if (RowFrom(sender) is not { } row) return;
        if (IsKillClick(e.OriginalSource))
        {
            if (row.Entry is { } kill)
            {
                Hovered?.Invoke(kill.Handle);
                KillRequested?.Invoke();
            }
            e.Handled = true;
            return;
        }
        if (row.Kind is SwitcherKind.File or SwitcherKind.Calculation or SwitcherKind.FileHint)
        {
            RowActivated?.Invoke(_rows.IndexOf(row));
            e.Handled = true;
            return;
        }
        if (row.Entry is { } entry) Invoked?.Invoke(entry.Handle);
        else if (row.AppId is { } id) AppInvoked?.Invoke(id);
        e.Handled = true;
    }

    static bool IsKillClick(object? source)
    {
        var element = source as DependencyObject;
        while (element is not null)
        {
            if (element is FrameworkElement { Tag: "kill" }) return true;
            element = VisualTreeHelper.GetParent(element);
        }
        return false;
    }

    public void SetDragFill(DragHoverTarget target, double progress)
    {
        // Compare the value types directly instead of formatting an ID per row per tick.
        foreach (var row in _rows)
            row.SetDragProgress(progress > 0 && TargetFrom(row) == target ? progress : 0);
        foreach (var row in _sidebarRows)
            row.SetDragProgress(target.Kind == DragHoverKind.Sidebar && row.Key == target.SidebarKey ? progress : 0);
    }

    void Window_PreviewFileDrag(object sender, DragEventArgs e)
    {
        e.Effects = DragDropEffects.None;
        e.Handled = true;
        if (_fileDragData is not null && !ReferenceEquals(_fileDragData, e.Data))
            StopFileDrag();
        // GetFormats crosses into the drag source. Probe once for this data object.
        if (AllowDragHover?.Invoke() != true || (_fileDragData is null && !IsFileDrag(e)))
        {
            if (_fileDragData is not null) StopFileDrag();
            return;
        }
        _fileDragData = e.Data;
        StartDragTimer();
        ReportDrag(HitTestTarget(e.GetPosition(this)));
    }

    void Window_PreviewDragLeave(object sender, DragEventArgs e)
    {
        e.Effects = DragDropEffects.None;
        e.Handled = true;
        var pos = e.GetPosition(this);
        // WPF synthesizes a point at the origin and no key states on a
        // cancelled OLE drag. Only ignore transitions between child controls.
        if (e.KeyStates != DragDropKeyStates.None &&
            pos.X >= 0 && pos.Y >= 0 && pos.X <= ActualWidth && pos.Y <= ActualHeight)
            return;
        StopFileDrag();
    }

    void Window_PreviewDrop(object sender, DragEventArgs e)
    {
        e.Effects = DragDropEffects.None;
        e.Handled = true;
        StopFileDrag();
    }

    void StartDragTimer()
    {
        if (_dragTimer is not null) return;
        _dragTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(50) };
        _dragTimer.Tick += DragTimer_Tick;
        _dragTimer.Start();
    }

    void DragTimer_Tick(object? sender, EventArgs e)
    {
        if (_fileDragData is null || !NativeMethods.AnyMouseButtonDown() || AllowDragHover?.Invoke() != true)
        {
            StopFileDrag();
            return;
        }
        if (!NativeMethods.GetCursorPos(out var point)) return;
        var local = PointFromScreen(new Point(point.X, point.Y));
        if (local.X < -2 || local.Y < -2 || local.X > ActualWidth + 2 || local.Y > ActualHeight + 2)
        {
            StopFileDrag();
            return;
        }
        ReportDrag(HitTestTarget(local));
    }

    void StopFileDrag(bool notify = true)
    {
        _fileDragData = null;
        if (_dragTimer is not null)
        {
            _dragTimer.Stop();
            _dragTimer.Tick -= DragTimer_Tick;
            _dragTimer = null;
        }
        if (notify) FileDragHover?.Invoke(DragHoverTarget.None);
        SetDragFill(DragHoverTarget.None, 0);
    }

    void ReportDrag(DragHoverTarget target) => FileDragHover?.Invoke(target);

    DragHoverTarget HitTestTarget(Point local)
    {
        IInputElement? raw = null;
        try { raw = InputHitTest(local); }
        catch { }
        var hit = raw as DependencyObject;
        while (hit is not null)
        {
            if (hit is FrameworkElement { DataContext: SidebarRow side })
                return DragHoverTarget.CanActivateSidebar(side.Running)
                    ? DragHoverTarget.Sidebar(side.Index, side.Key)
                    : DragHoverTarget.None;
            if (hit is FrameworkElement { DataContext: SwitcherRow row })
                return TargetFrom(row);
            hit = VisualTreeHelper.GetParent(hit);
        }
        return DragHoverTarget.None;
    }

    static DragHoverTarget TargetFrom(SwitcherRow row)
    {
        if (row.Entry is { } entry)
        {
            if (entry.IsTilePair)
                return DragHoverTarget.Pair(entry.TileLeft, entry.TileRight, entry.FocusHandle);
            return DragHoverTarget.Window(entry.Handle);
        }
        return DragHoverTarget.None;
    }

    static bool IsFileDrag(DragEventArgs e)
    {
        try
        {
            return FileDragFormats.IsFileDrag(e.Data?.GetFormats());
        }
        catch
        {
            return false;
        }
    }

    void List_PreviewMouseRightButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (RowAt(e) is not { } row) return;
        _menuForApp = row.IsApp;
        _menuKind = row.Kind;
        _menuTile = row.Entry?.IsTilePair == true;
        if (row.Kind is SwitcherKind.File or SwitcherKind.Calculation or SwitcherKind.FileHint)
            RowHovered?.Invoke(_rows.IndexOf(row));
        else if (row.Entry is { } entry) Hovered?.Invoke(entry.Handle);
        else if (row.AppId is { } id) AppHovered?.Invoke(id);
    }

    void List_PreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Middle) return;
        if (RowAt(e) is not { } row || row.Entry is null) return;
        Hovered?.Invoke(row.Entry.Handle);
        CloseRequested?.Invoke();
        e.Handled = true;
    }

    void Window_PreviewMouseWheel(object sender, MouseWheelEventArgs e)
    {
        // The keyboard hook does not see wheel messages. Every monitor's window
        // raises the raw delta; the presenter turns notches into selection steps.
        WheelRequested?.Invoke(e.Delta);
        e.Handled = true;
    }

    void SearchBox_PreviewMouseDown(object sender, MouseButtonEventArgs e) => SearchRequested?.Invoke();

    void SearchBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        var text = SearchBox.Text ?? "";
        Volatile.Write(ref _queryChars, text.Length);
        SearchPlaceholder.Visibility = text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        if (_internalEdit) return;
        QueryEdited?.Invoke(text);
    }

    void NoteComposition(TextCompositionEventArgs e)
    {
        var text = e.TextComposition?.CompositionText;
        Volatile.Write(ref _compositionChars, string.IsNullOrEmpty(text) ? 0 : text.Length);
    }

    void ClearComposition() => Volatile.Write(ref _compositionChars, 0);

    static string ClassNameOf(nint hwnd)
    {
        if (hwnd == 0) return "";
        var buffer = new System.Text.StringBuilder(256);
        return NativeMethods.GetClassName(hwnd, buffer, buffer.Capacity) > 0 ? buffer.ToString() : "";
    }

    void MenuClose_Click(object sender, RoutedEventArgs e) => CloseRequested?.Invoke();
    void MenuKill_Click(object sender, RoutedEventArgs e) => KillRequested?.Invoke();
    void MenuMin_Click(object sender, RoutedEventArgs e) => MinimizeRequested?.Invoke();
    void MenuMax_Click(object sender, RoutedEventArgs e) => MaximizeRequested?.Invoke();
    void MenuRestore_Click(object sender, RoutedEventArgs e) => RestoreRequested?.Invoke();
}
