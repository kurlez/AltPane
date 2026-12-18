using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using AltPane.Core.Dialogs;
using AltPane.Core.Localization;

namespace AltPane;

public sealed class DialogFolderRow
{
    public string Path { get; init; } = "";
    public string Name { get; init; } = "";
    public string Kind { get; init; } = "";
    public ImageSource? Icon { get; set; }
}

public partial class FileDialogPanel : Window
{
    public FileDialogPanel()
    {
        InitializeComponent();
        Rows.SelectionChanged += (_, _) => UpdateJumpButton();
        SourceInitialized += (_, _) =>
        {
            var hwnd = new WindowInteropHelper(this).Handle;
            ApplyChrome(hwnd);
            ApplyExtended(hwnd, noActivate: true);
        };
        void OnThemeChanged(bool dark) => Dispatcher.BeginInvoke(() =>
        {
            var hwnd = new WindowInteropHelper(this).Handle;
            if (hwnd != 0) WindowChrome.ApplyBackdrop(hwnd, dark);
        });
        ThemeService.Changed += OnThemeChanged;
        Closed += (_, _) => ThemeService.Changed -= OnThemeChanged;
    }

    public event Action<string>? QueryChanged;
    public event Func<string, Task>? NavigateRequested;
    public event Action? DismissRequested;
    public event Action? LayoutChanged;

    bool _navigating;
    bool _selectionMoved;
    public string Query => SearchBox.Text ?? "";
    public bool IsExpanded { get; private set; }
    public int RowCount => Rows.Items.Count;

    public void SetHint(string hotkeyText)
    {
        var hint = Localizer.Current.Format("dialog.hint", hotkeyText);
        Placeholder.Text = Localizer.Current.Format("dialog.placeholder", hotkeyText);
        SearchHost.ToolTip = hint;
        EmptyText.Text = Localizer.Current["dialog.empty"];
        JumpButton.Content = Localizer.Current["dialog.jump"];
        UpdateJumpButton();
    }

    public void SetRows(IReadOnlyList<DialogFolderRow> rows)
    {
        // Late sources can improve the top match. Keep an explicit keyboard
        // selection, but let the default follow the best result.
        var selected = _selectionMoved ? SelectedPath() : null;
        Rows.ItemsSource = rows;
        EmptyText.Visibility = rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        UpdateJumpButton();
        LayoutChanged?.Invoke();
        var index = 0;
        if (!string.IsNullOrEmpty(selected))
        {
            for (var i = 0; i < rows.Count; i++)
            {
                if (string.Equals(rows[i].Path, selected, StringComparison.OrdinalIgnoreCase))
                {
                    index = i;
                    break;
                }
            }
        }
        if (rows.Count > 0)
        {
            Rows.SelectedIndex = index;
            Rows.ScrollIntoView(Rows.SelectedItem);
        }
    }

    public void RefreshRows() => Rows.Items.Refresh();

    public string? SelectedPath() => Rows.SelectedItem is DialogFolderRow row ? row.Path : null;

    public void MoveTo(int x, int y, int width, int height, double scaleX, double scaleY)
    {
        scaleX = scaleX <= 0 ? 1 : scaleX;
        scaleY = scaleY <= 0 ? 1 : scaleY;
        Width = Math.Max(120, width / scaleX);
        Height = Math.Max(28, height / scaleY);
        ShowActivated = false;
        if (!IsVisible) Show();
        var hwnd = new WindowInteropHelper(this).Handle;
        NativeMethods.SetWindowPos(hwnd, 0, x, y, Math.Max(1, width), Math.Max(1, height), NativeMethods.SwpNoActivate | NativeMethods.SwpShowWindow);
    }

    public void AttachTo(nint owner)
    {
        var hwnd = new WindowInteropHelper(this).EnsureHandle();
        ApplyExtended(hwnd, noActivate: true);
        new WindowInteropHelper(this).Owner = owner;
    }

    public void FocusSearch(bool selectAll = true)
    {
        var opened = !IsExpanded;
        IsExpanded = true;
        PopupHost.Visibility = Visibility.Visible;
        if (opened) LayoutChanged?.Invoke();
        var hwnd = new WindowInteropHelper(this).EnsureHandle();
        ApplyExtended(hwnd, noActivate: false);
        ShowActivated = true;
        if (!IsVisible) Show();
        WindowActions.TryActivate(hwnd);
        SearchBox.Focus();
        Keyboard.Focus(SearchBox);
        if (selectAll) SearchBox.SelectAll();
    }

    public void Collapse(bool clearQuery)
    {
        var wasOpen = IsExpanded || PopupHost.Visibility == Visibility.Visible;
        IsExpanded = false;
        _selectionMoved = false;
        Rows.ItemsSource = null;
        PopupHost.Visibility = Visibility.Collapsed;
        if (clearQuery && SearchBox.Text.Length > 0)
            SearchBox.Text = "";
        if (wasOpen) LayoutChanged?.Invoke();
    }

    public void ReturnFocus(nint dialog)
    {
        Collapse(clearQuery: true);
        var hwnd = new WindowInteropHelper(this).Handle;
        if (hwnd != 0) ApplyExtended(hwnd, noActivate: true);
        ShowActivated = false;
        if (dialog != 0) WindowActions.TryActivate(dialog);
    }

    protected override void OnDeactivated(EventArgs e)
    {
        base.OnDeactivated(e);
        if (_navigating || SearchBox.IsKeyboardFocusWithin) return;
        var hwnd = new WindowInteropHelper(this).Handle;
        if (hwnd != 0) ApplyExtended(hwnd, noActivate: true);
        if (!IsExpanded) return;
        Collapse(clearQuery: false);
    }

    void Window_PreviewKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Escape)
        {
            e.Handled = true;
            DismissRequested?.Invoke();
            return;
        }
        if (e.Key == Key.Down)
        {
            Move(1);
            e.Handled = true;
            return;
        }
        if (e.Key == Key.Up)
        {
            Move(-1);
            e.Handled = true;
            return;
        }
        if (e.Key == Key.Enter)
        {
            e.Handled = true;
            var path = JumpTarget.Choose(SelectedPath(), FirstPath(), Query);
            if (!string.IsNullOrEmpty(path))
                BeginNavigate(path);
        }
    }

    void Move(int delta)
    {
        if (Rows.Items.Count == 0) return;
        var next = Rows.SelectedIndex < 0 ? 0 : Rows.SelectedIndex + delta;
        if (next < 0) next = 0;
        if (next >= Rows.Items.Count) next = Rows.Items.Count - 1;
        _selectionMoved = true;
        Rows.SelectedIndex = next;
        Rows.ScrollIntoView(Rows.SelectedItem);
    }

    void Rows_MouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.OriginalSource is not DependencyObject source) return;
        if (ItemsControl.ContainerFromElement(Rows, source) is not ListBoxItem item) return;
        if (item.Content is not DialogFolderRow row || row.Path.Length == 0) return;
        e.Handled = true;
        BeginNavigate(row.Path);
    }

    void Jump_MouseDown(object sender, MouseButtonEventArgs e)
    {
        e.Handled = true;
        var path = JumpTarget.Choose(SelectedPath(), FirstPath(), Query);
        if (string.IsNullOrEmpty(path)) return;
        BeginNavigate(path);
    }

    async void BeginNavigate(string path)
    {
        if (_navigating || NavigateRequested is not { } navigate) return;
        _navigating = true;
        try
        {
            await navigate(path);
        }
        finally
        {
            _navigating = false;
        }
    }

    string? FirstPath() => Rows.Items.Count > 0 && Rows.Items[0] is DialogFolderRow row ? row.Path : null;

    void UpdateJumpButton()
    {
        if (JumpButton is null) return;
        var target = JumpTarget.Choose(SelectedPath(), FirstPath(), Query);
        var enabled = !string.IsNullOrEmpty(target);
        JumpButton.IsEnabled = enabled;
        JumpButton.ToolTip = Localizer.Current[enabled ? "dialog.jumpTip" : "dialog.jumpEmpty"];
    }

    void Search_MouseDown(object sender, MouseButtonEventArgs e)
    {
        if (IsExpanded && SearchBox.IsKeyboardFocusWithin) return;
        FocusSearch(selectAll: false);
    }

    void Search_TextChanged(object sender, TextChangedEventArgs e)
    {
        _selectionMoved = false;
        Placeholder.Visibility = string.IsNullOrEmpty(SearchBox.Text) ? Visibility.Visible : Visibility.Collapsed;
        UpdateJumpButton();
        QueryChanged?.Invoke(SearchBox.Text ?? "");
    }

    void ApplyChrome(nint hwnd)
    {
        if (hwnd != 0) WindowChrome.ApplyBackdrop(hwnd, ThemeService.IsDark);
    }

    static void ApplyExtended(nint hwnd, bool noActivate)
    {
        if (hwnd == 0) return;
        var ex = NativeMethods.GetWindowLongPtr(hwnd, NativeMethods.GwlExStyle);
        var tool = (nint)FileDialogNative.WsExToolWindow;
        var quiet = (nint)FileDialogNative.WsExNoActivate;
        ex |= tool;
        if (noActivate) ex |= quiet;
        else ex &= ~quiet;
        NativeMethods.SetWindowLongPtr(hwnd, NativeMethods.GwlExStyle, ex);
    }
}
