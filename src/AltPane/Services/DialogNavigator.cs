using System.Windows.Automation;
using AltPane.Core.Dialogs;

namespace AltPane;

/// <summary>
/// Filename edit of a file dialog, then the address bar. Enter in a dialog is the
/// default button (<c>DM_GETDEFID</c> / <c>WM_COMMAND</c>), which navigates when
/// the text is a folder and would otherwise dismiss the dialog.
/// </summary>
internal static class DialogEdit
{
    public static string Read(nint dialog)
    {
        var edit = Find(dialog);
        return edit == 0 ? "" : FileDialogNative.GetText(edit);
    }

    public static void Write(nint dialog, string? text)
    {
        var edit = Find(dialog);
        if (edit == 0)
        {
            AppLog.Info($"file dialog filename edit missing on 0x{dialog:X}.");
            return;
        }
        var value = text ?? "";
        // CDM_SETCONTROLTEXT would pass a pointer owned by AltPane to the other process.
        FileDialogNative.SetText(edit, value);
        var parent = FileDialogNative.GetParent(edit);
        if (parent != 0 && parent != dialog && parent != edit)
            FileDialogNative.SetText(parent, value);
        if (parent != 0 && parent != edit)
        {
            var editId = FileDialogNative.GetDlgCtrlID(edit);
            FileDialogNative.SendMessage(parent, FileDialogNative.WmCommand, (FileDialogNative.EnChange << 16) | (editId & 0xFFFF), edit);
        }
        var combo = parent != 0 && parent != dialog ? parent : edit;
        var comboId = FileDialogNative.GetDlgCtrlID(combo);
        if (comboId == 0) comboId = FileDialogClassifier.FileNameControlId;
        FileDialogNative.SendMessage(dialog, FileDialogNative.WmCommand, (FileDialogNative.CbnEditChange << 16) | (comboId & 0xFFFF), combo);
    }

    public static bool TrySubmit(nint dialog, string expected)
    {
        var edit = Find(dialog);
        if (edit == 0) return false;
        FileDialogNative.SendMessage(dialog, FileDialogNative.WmNextDlgCtl, edit, 1);
        var packed = FileDialogNative.SendMessage(dialog, FileDialogNative.DmGetDefId, 0, 0).ToInt64();
        var id = (int)(packed & 0xFFFF);
        var hasDefault = ((packed >> 16) & 0xFFFF) == FileDialogNative.DcHasDefId;
        if (!hasDefault || id == 0) id = 1;
        var button = FileDialogNative.GetDlgItem(dialog, id);
        // Moving focus can replace the text. Verify the final edit immediately
        // before sending the command that could otherwise close a Save dialog.
        if (!DialogNavigation.CanSubmit(expected, FileDialogNative.GetText(edit))) return false;
        FileDialogNative.SendMessage(dialog, FileDialogNative.WmCommand, id, button);
        return true;
    }

    static nint Find(nint dialog)
    {
        nint combo = 0;
        nint legacy = 0;
        EnumWindowsProc callback = (child, _) =>
        {
            var id = FileDialogNative.GetDlgCtrlID(child);
            if (id == FileDialogClassifier.FileNameControlId) combo = child;
            else if (id == FileDialogClassifier.LegacyFileNameEditId && legacy == 0) legacy = child;
            return true;
        };
        NativeMethods.EnumChildWindows(dialog, callback, 0);
        GC.KeepAlive(callback);
        if (combo != 0)
        {
            var edit = FileDialogNative.FindWindowEx(combo, 0, "Edit", null);
            return edit != 0 ? edit : combo;
        }
        return legacy;
    }
}

internal static class DialogAddress
{
    public static string Read(nint dialog)
    {
        try
        {
            var root = AutomationElement.FromHandle(dialog);
            var match = root is null ? null : Find(root, 400);
            return match?.Current.Name ?? "";
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            return "";
        }
    }

    public static bool TrySet(nint dialog, string folder)
    {
        try
        {
            var root = AutomationElement.FromHandle(dialog);
            var match = root is null ? null : Find(root, 400);
            if (match is null) return false;
            var target = match;
            if (!target.TryGetCurrentPattern(ValuePattern.Pattern, out _))
            {
                var edit = target.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit));
                if (edit is not null) target = edit;
            }
            if (!target.TryGetCurrentPattern(ValuePattern.Pattern, out var pattern) || pattern is not ValuePattern)
            {
                if (target.TryGetCurrentPattern(InvokePattern.Pattern, out var invoke) && invoke is InvokePattern invoker)
                {
                    invoker.Invoke();
                    var opened = target.FindFirst(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Edit));
                    if (opened is not null) target = opened;
                }
            }
            if (target.TryGetCurrentPattern(ValuePattern.Pattern, out var ready) && ready is ValuePattern typed)
                typed.SetValue(folder);
            else
            {
                var hwndOnly = target.Current.NativeWindowHandle;
                if (hwndOnly == 0 || !FileDialogNative.SetText(hwndOnly, folder)) return false;
            }
            var hwnd = target.Current.NativeWindowHandle;
            if (hwnd != 0)
            {
                FileDialogNative.SendMessage(hwnd, FileDialogNative.WmKeyDown, FileDialogNative.VkReturn, 0x001C0001);
                FileDialogNative.SendMessage(hwnd, FileDialogNative.WmKeyUp, FileDialogNative.VkReturn, unchecked((nint)0xC01C0001));
            }
            return true;
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
            return false;
        }
    }

    static AutomationElement? Find(AutomationElement root, int budget)
    {
        var queue = new Queue<AutomationElement>();
        queue.Enqueue(root);
        var seen = 0;
        while (queue.Count > 0 && seen < budget)
        {
            var node = queue.Dequeue();
            seen++;
            if (IsAddress(node)) return node;
            if (seen + queue.Count >= budget) continue;
            AutomationElement? child = null;
            try { child = TreeWalker.ControlViewWalker.GetFirstChild(node); }
            catch { child = null; }
            while (child is not null)
            {
                queue.Enqueue(child);
                if (seen + queue.Count >= budget) break;
                try { child = TreeWalker.ControlViewWalker.GetNextSibling(child); }
                catch { break; }
            }
        }
        return null;
    }

    static bool IsAddress(AutomationElement node)
    {
        string cls;
        string name;
        try
        {
            cls = node.Current.ClassName ?? "";
            name = node.Current.Name ?? "";
        }
        catch
        {
            return false;
        }
        if (cls is "Breadcrumb Parent" or "Address Band Root" or "TravelBand" or "UniversalSearchBand" or "ComboBoxEx32")
            return true;
        if (name.Contains("Address", StringComparison.OrdinalIgnoreCase)) return true;
        if (name.Contains('地') && name.Contains('址')) return true;
        return false;
    }
}

internal sealed class LiveDialogSurface : IDialogSurface
{
    readonly nint _dialog;
    string _location;
    string _writtenName = "";

    public LiveDialogSurface(nint dialog)
    {
        _dialog = dialog;
        _location = DialogAddress.Read(dialog);
        Kind = FileDialogProbe.TryClassify(dialog, out var kind, out _) ? kind : FileDialogKind.None;
    }

    public FileDialogKind Kind { get; }
    public string LastDetail { get; private set; } = "";

    public string FileName
    {
        get => DialogEdit.Read(_dialog);
        set
        {
            DialogEdit.Write(_dialog, value);
            _writtenName = value;
        }
    }

    public string CurrentLocation => _location;

    public void PrepareForJump()
    {
        if (_dialog != 0) WindowActions.TryActivate(_dialog);
    }

    public void SubmitFileName()
    {
        var submitted = _writtenName;
        if (!DialogEdit.TrySubmit(_dialog, submitted))
        {
            LastDetail = "edit-rejected";
            AppLog.Info($"file dialog filename edit rejected on 0x{_dialog:X}.");
            return;
        }
        var edit = DialogEdit.Read(_dialog);
        if (Cleared(edit))
        {
            _location = FolderPath.Normalize(submitted);
            LastDetail = "ok";
            return;
        }
        var address = DialogAddress.Read(_dialog);
        if (FolderPath.Landed(_location, address, submitted))
        {
            _location = address;
            LastDetail = "ok";
            return;
        }
        LastDetail = "not-consumed";
        AppLog.Info($"file dialog filename not consumed on 0x{_dialog:X} edit=\"{TrimLog(edit)}\" address=\"{TrimLog(address)}\"");
        if (!string.IsNullOrWhiteSpace(address))
            _location = address;
    }

    public bool TryNavigateAddress(string folder)
    {
        if (!DialogAddress.TrySet(_dialog, folder))
        {
            LastDetail = "address-missing";
            return false;
        }
        var address = DialogAddress.Read(_dialog);
        if (string.IsNullOrWhiteSpace(address)
            || FolderPath.Landed(_location, address, folder)
            || FolderPath.Same(address, folder))
        {
            _location = string.IsNullOrWhiteSpace(address) ? folder : address;
            LastDetail = "ok";
            return true;
        }
        _location = address;
        LastDetail = "address-unchanged";
        return false;
    }

    /// <summary>
    /// The dialog cleared the filename box, which is what an Open dialog does after
    /// it accepts a folder. A box that still holds the previous file name is not
    /// success: that used to skip the address bar.
    /// </summary>
    static bool Cleared(string? edit)
    {
        var left = (edit ?? "").Trim().Trim('"');
        return left.Length == 0;
    }

    static string TrimLog(string? text)
    {
        if (string.IsNullOrEmpty(text)) return "";
        var flat = text.Replace('\r', ' ').Replace('\n', ' ').Trim();
        return flat.Length <= 80 ? flat : flat[..80];
    }
}
