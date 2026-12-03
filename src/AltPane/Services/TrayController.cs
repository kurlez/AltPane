using System.Reflection;
using WinForms = System.Windows.Forms;

namespace AltPane;

internal sealed class TrayController : IDisposable
{
    readonly AppHost _host;
    readonly WinForms.NotifyIcon _icon;
    readonly WinForms.ContextMenuStrip _menu = new();

    public TrayController(AppHost host)
    {
        _host = host;
        _icon = new WinForms.NotifyIcon
        {
            Icon = LoadIcon(),
            Visible = false,
            Text = "AltPane"
        };
        _icon.ContextMenuStrip = _menu;
        _icon.MouseClick += (_, e) =>
        {
            if (e.Button == WinForms.MouseButtons.Left)
                _host.OpenSwitcher();
        };
        Rebuild();
    }

    public void Show() => _icon.Visible = true;

    public void Rebuild()
    {
        var loc = Core.Localization.Localizer.Current;
        var settings = _host.Settings;
        _icon.Text = settings.OverridePaused ? loc["tray.tipPaused"] : loc["tray.tip"];
        _menu.Items.Clear();
        Add(loc["tray.open"], () => _host.OpenSwitcher());
        if (_host.Bluetooth.Enabled)
            _menu.Items.Add(BuildBluetoothMenu(loc["tray.bluetooth"]));
        Add(loc["tray.settings"], () => _host.ShowSettings());
        Add(loc["tray.request"], () => _host.ShowRequest());
        Add(loc["tray.checkUpdates"], () => _host.CheckForUpdates());
        Add("关于", () => _host.ShowAbout());
        _menu.Items.Add(new WinForms.ToolStripSeparator());
        Add(settings.OverridePaused ? loc["tray.resume"] : loc["tray.pause"], () => _host.TogglePause());
        var startup = new WinForms.ToolStripMenuItem(loc["tray.startup"])
        {
            Checked = settings.StartWithWindows,
            CheckOnClick = false
        };
        startup.Click += (_, _) => _host.ToggleStartup();
        _menu.Items.Add(startup);
        _menu.Items.Add(new WinForms.ToolStripSeparator());
        Add(loc["tray.log"], () => _host.OpenLogFolder());
        Add(loc["tray.exit"], () => _host.Exit());
    }

    WinForms.ToolStripMenuItem BuildBluetoothMenu(string title)
    {
        var root = new WinForms.ToolStripMenuItem(title);
        // A placeholder so the arrow shows; the real items are read each time the submenu opens.
        root.DropDownItems.Add(new WinForms.ToolStripMenuItem("…") { Enabled = false });
        root.DropDownOpening += (_, _) => FillBluetooth(root);
        return root;
    }

    void FillBluetooth(WinForms.ToolStripMenuItem root)
    {
        var loc = Core.Localization.Localizer.Current;
        var bluetooth = _host.Bluetooth;
        root.DropDownItems.Clear();
        var all = bluetooth.List(includeHidden: true);
        var rows = all.Where(r => !r.Hidden).ToList();
        if (rows.Count == 0)
        {
            var empty = bluetooth.RadioMissing ? loc["tray.bluetooth.unavailable"] : loc["tray.bluetooth.none"];
            root.DropDownItems.Add(new WinForms.ToolStripMenuItem(empty) { Enabled = false });
        }

        const int TopCount = 8;
        WinForms.ToolStripMenuItem? more = null;
        for (var i = 0; i < rows.Count; i++)
        {
            var row = rows[i];
            var device = row.Device;
            var item = new WinForms.ToolStripMenuItem(Core.Bluetooth.BluetoothLabels.Row(row, loc["tray.bluetooth.connected"], loc["tray.bluetooth.battery"]))
            {
                Checked = device.Connected,
                Enabled = !bluetooth.IsBusy(device.Address),
                ToolTipText = device.Key
            };
            item.Click += (_, _) => bluetooth.Toggle(device);
            if (i < TopCount)
            {
                root.DropDownItems.Add(item);
            }
            else
            {
                more ??= new WinForms.ToolStripMenuItem(loc["tray.bluetooth.more"]);
                more.DropDownItems.Add(item);
            }
        }
        if (more is not null) root.DropDownItems.Add(more);

        root.DropDownItems.Add(new WinForms.ToolStripSeparator());
        if (all.Count > 0)
        {
            var manage = new WinForms.ToolStripMenuItem(loc["tray.bluetooth.manage"]);
            foreach (var row in all)
            {
                var device = row.Device;
                var entry = new WinForms.ToolStripMenuItem(Core.Bluetooth.BluetoothLabels.Glyph(device.Kind) + "  " + Core.Bluetooth.BluetoothLabels.Escape(device.DisplayName));
                var pin = new WinForms.ToolStripMenuItem(loc["tray.bluetooth.pin"]) { Checked = row.Pinned };
                pin.Click += (_, _) => bluetooth.SetPinned(device, !row.Pinned);
                var hide = new WinForms.ToolStripMenuItem(loc["tray.bluetooth.hide"]) { Checked = row.Hidden };
                hide.Click += (_, _) => bluetooth.SetHidden(device, !row.Hidden);
                entry.DropDownItems.Add(pin);
                entry.DropDownItems.Add(hide);
                manage.DropDownItems.Add(entry);
            }
            root.DropDownItems.Add(manage);
        }
        var settings = new WinForms.ToolStripMenuItem(loc["tray.bluetooth.settings"]);
        settings.Click += (_, _) => BluetoothService.OpenWindowsSettings();
        root.DropDownItems.Add(settings);
    }

    public void Balloon(string body, string? title = null)
    {
        _icon.BalloonTipTitle = title ?? "AltPane";
        _icon.BalloonTipText = body;
        _icon.ShowBalloonTip(3000);
    }

    public void Dispose()
    {
        _icon.Visible = false;
        _icon.Dispose();
        _menu.Dispose();
    }

    void Add(string text, Action action)
    {
        var item = new WinForms.ToolStripMenuItem(text);
        item.Click += (_, _) => action();
        _menu.Items.Add(item);
    }

    static System.Drawing.Icon LoadIcon()
    {
        var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("AltPane.app.ico");
        if (stream is null) return System.Drawing.SystemIcons.Application;
        return new System.Drawing.Icon(stream);
    }
}
