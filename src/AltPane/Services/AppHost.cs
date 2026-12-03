using System.Globalization;
using System.Windows.Threading;
using AltPane.Core.Localization;
using AltPane.Core.Models;
using AltPane.Core.Settings;
using Microsoft.Win32;

namespace AltPane;

internal sealed class AppHost : IDisposable
{
    readonly string _settingsPath = SettingsStore.DefaultPath();
    readonly SwitcherPresenter _presenter;
    readonly HotkeyService _hotkeys;
    readonly AppIndexService _apps;
    readonly FileIndexService _files;
    readonly FileDialogJumpService _dialogs;
    Timer? _footprint;
    readonly TrayController _tray;
    SettingsWindow? _settingsWindow;
    AboutWindow? _aboutWindow;
    RequestWindow? _requestWindow;
    readonly UpdateService _updates;
    readonly BluetoothService _bluetooth;
    bool _recording;
    bool _disposed;
    bool _migrated;

    public AppHost()
    {
        var loaded = SettingsStore.Load(_settingsPath);
        if (loaded.RecoveredFromError)
            AppLog.Error("Settings were reset: " + loaded.Error);
        Settings = loaded.Settings;
        _migrated = loaded.Migrated;
        AppLog.Verbose = Settings.VerboseLog;
        if (loaded.Migrated)
            AppLog.Info($"Migrated settings to schema {Settings.Version}. Win+Tab capture is {(Settings.CaptureWinTab ? "on" : "off")}.");
        AppLog.Info($"Win+Tab capture is {(Settings.CaptureWinTab ? "on" : "off")} (schema {Settings.Version}).");
        Localizer.Current.Apply(Settings.Language, CultureInfo.CurrentUICulture.Name);
        ThemeService.SwitcherStyle = Settings.SwitcherStyle;
        ThemeService.Apply(Settings.Theme);
        _presenter = new SwitcherPresenter(() => Settings);
        _apps = new AppIndexService(() => Settings);
        _presenter.UseApps(_apps);
        _files = new FileIndexService(
            () => Settings,
            new AltPane.Core.Search.PhysicalFileTree(),
            AltPane.Core.Search.FileIndexStore.DefaultPath(),
            () => new EverythingClient().Probe().Running);
        _presenter.UseFileIndex(_files);
        _hotkeys = new HotkeyService(_presenter, () => Settings, () => _recording, System.Windows.Application.Current.Dispatcher);
        _dialogs = new FileDialogJumpService(() => Settings, _files, System.Windows.Application.Current.Dispatcher);
        _hotkeys.DialogChord = _dialogs.TakeChord;
        _presenter.Hotkeys = _hotkeys;
        _presenter.Notify += message => _tray?.Balloon(message);
        _presenter.PersistRequested += TrySave;
        _updates = new UpdateService(CurrentVersion, () => { Exit(); return true; }, message => _tray?.Balloon(message));
        _bluetooth = new BluetoothService(() => Settings, message =>
            System.Windows.Application.Current?.Dispatcher.BeginInvoke(() => _tray?.Balloon(message)));
        _tray = new TrayController(this);
        Localizer.Current.LanguageChanged += (_, _) => _tray.Rebuild();
        SystemEvents.UserPreferenceChanged += OnPreference;
        AppLog.Info("AltPane started.");
    }

    public AppSettings Settings { get; private set; }

    public BluetoothService Bluetooth => _bluetooth;

    static string CurrentVersion => AltPane.Core.Versioning.ProductVersion.Display(typeof(AppHost).Assembly.GetName().Version);

    public void Start()
    {
        _presenter.StartWindowCache();
        _presenter.CreateWindows();
        _apps.Start();
        _files.Start();
        _dialogs.Start();
        _tray.Show();
        _updates.Start();
        _bluetooth.ApplySettings();
        if (!Settings.OverridePaused && !_hotkeys.Install())
            _tray.Balloon(Localizer.Current["settings.hookFailed"]);
        if (_migrated)
            TrySave();
        if (!Settings.WelcomeShown)
        {
            _tray.Balloon(Localizer.Current["tray.welcome.body"], Localizer.Current["tray.welcome.title"]);
            Settings.WelcomeShown = true;
            TrySave();
        }

        System.Windows.Application.Current?.Dispatcher.BeginInvoke(WarmAndTrim, DispatcherPriority.ApplicationIdle);
        _footprint = new Timer(_ =>
        {
            try
            {
                AppLog.Info($"working set periodic {ProcessFootprint.Megabytes()} MB, private {ProcessFootprint.PrivateMegabytes()} MB");
            }
            catch (Exception ex)
            {
                AppLog.Error(ex);
            }
        }, null, TimeSpan.FromMinutes(30), TimeSpan.FromMinutes(30));
    }

    void WarmAndTrim()
    {
        try
        {
            _presenter.Warm();
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }

        try
        {
            ProcessFootprint.Trim();
            AppLog.Info($"working set startup {ProcessFootprint.Megabytes()} MB, private {ProcessFootprint.PrivateMegabytes()} MB");
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
    }

    public void OpenSwitcher() => _hotkeys.RequestOpenFromTray();

    public void ShowSettings()
    {
        if (_settingsWindow is { IsVisible: true })
        {
            _settingsWindow.Activate();
            return;
        }

        _hotkeys.RequestCancel();
        _settingsWindow = new SettingsWindow(Settings, UpdateSettings, recording => _recording = recording, ShowAbout);
        _settingsWindow.Show();
        _settingsWindow.Activate();
    }

    public void ShowAbout()
    {
        if (_aboutWindow is { IsVisible: true })
        {
            _aboutWindow.Activate();
            return;
        }

        _hotkeys.RequestCancel();
        _aboutWindow = new AboutWindow();
        _aboutWindow.Closed += (_, _) => _aboutWindow = null;
        _aboutWindow.Show();
        _aboutWindow.Activate();
    }

    public void ShowRequest()
    {
        if (_requestWindow is { IsVisible: true })
        {
            _requestWindow.Activate();
            return;
        }

        _hotkeys.RequestCancel();
        _requestWindow = new RequestWindow(() => new AltPane.Core.Requests.RequestContext(
            CurrentVersion,
            System.Runtime.InteropServices.RuntimeInformation.OSDescription + " (" + System.Runtime.InteropServices.RuntimeInformation.OSArchitecture + ")"));
        _requestWindow.Closed += (_, _) => _requestWindow = null;
        _requestWindow.Show();
        _requestWindow.Activate();
    }

    public void CheckForUpdates() => _updates.CheckNow();

    public void TogglePause()
    {
        Settings.OverridePaused = !Settings.OverridePaused;
        if (Settings.OverridePaused) _hotkeys.Uninstall();
        else if (!_hotkeys.Install()) _tray.Balloon(Localizer.Current["settings.hookFailed"]);
        _tray.Rebuild();
        TrySave();
    }

    public void ToggleStartup()
    {
        Settings.StartWithWindows = !Settings.StartWithWindows;
        try
        {
            StartupRegistration.Apply(Settings.StartWithWindows);
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            Settings.StartWithWindows = !Settings.StartWithWindows;
            _tray.Balloon(Localizer.Current["startup.failed"]);
        }
        _tray.Rebuild();
        TrySave();
    }

    public void OpenLogFolder()
    {
        try
        {
            Directory.CreateDirectory(AppLog.DirectoryPath);
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("explorer.exe", AppLog.DirectoryPath) { UseShellExecute = true });
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
    }

    public void Exit()
    {
        Dispose();
        System.Windows.Application.Current.Shutdown();
    }

    public void EmergencyUnhook()
    {
        _hotkeys.Uninstall();
        try { _dialogs.Stop(); } catch { }
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        try { SystemEvents.UserPreferenceChanged -= OnPreference; } catch { }
        try { _dialogs.Dispose(); } catch (Exception ex) { AppLog.Error(ex); }
        try { _hotkeys.Uninstall(); } catch (Exception ex) { AppLog.Error(ex); }
        try { _footprint?.Dispose(); } catch (Exception ex) { AppLog.Error(ex); }
        try { _presenter.DisposeWindowCache(); } catch (Exception ex) { AppLog.Error(ex); }
        try { _presenter.ForceClose(); } catch { }
        try { _apps.Dispose(); } catch { }
        try { _files.Dispose(); } catch { }
        try { _settingsWindow?.Close(); } catch { }
        try { _aboutWindow?.Close(); } catch { }
        try { _requestWindow?.Close(); } catch { }
        try { _updates.Dispose(); } catch { }
        try { _bluetooth.Dispose(); } catch { }
        try { _tray.Dispose(); } catch { }
        AppLog.Info("AltPane stopped.");
    }

    void UpdateSettings(AppSettings draft)
    {
        draft.WelcomeShown = Settings.WelcomeShown;
        Settings = draft;
        AppLog.Verbose = Settings.VerboseLog;
        Localizer.Current.Apply(Settings.Language, CultureInfo.CurrentUICulture.Name);
        ThemeService.SwitcherStyle = Settings.SwitcherStyle;
        ThemeService.Apply(Settings.Theme);
        try
        {
            StartupRegistration.Apply(Settings.StartWithWindows);
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            _tray.Balloon(Localizer.Current["startup.failed"]);
        }

        if (Settings.OverridePaused) _hotkeys.Uninstall();
        else if (!_hotkeys.Install()) _tray.Balloon(Localizer.Current["settings.hookFailed"]);
        SettingsStore.Save(_settingsPath, Settings);
        _presenter.InvalidateWindowCache();
        _apps.ApplySettings();
        _files.ApplySettings();
        _dialogs.ApplySettings();
        _bluetooth.ApplySettings();
        _tray.Rebuild();
    }

    void TrySave()
    {
        try { SettingsStore.Save(_settingsPath, Settings); }
        catch (Exception ex) { AppLog.Error(ex); }
    }

    void OnPreference(object? sender, UserPreferenceChangedEventArgs e)
    {
        if (Settings.Theme != AppTheme.System) return;
        if (e.Category is not (UserPreferenceCategory.General or UserPreferenceCategory.Color)) return;
        System.Windows.Application.Current?.Dispatcher.BeginInvoke(() => ThemeService.Apply(AppTheme.System));
    }
}
