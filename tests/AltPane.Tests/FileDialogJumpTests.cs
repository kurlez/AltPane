using AltPane.Core.Dialogs;
using AltPane.Core.Input;
using AltPane.Core.Layout;
using AltPane.Core.Models;
using AltPane.Core.Search;
using AltPane.Core.Settings;
using AltPane.Core.Versioning;
using Xunit;

namespace AltPane.Tests;

public class FileDialogClassifierTests
{
    [Fact]
    public void Common_item_dialog_needs_dui_and_an_address_bar()
    {
        Assert.Equal(1148, FileDialogClassifier.FileNameControlId);
        var common = FileDialogClassifier.Classify(new DialogSnapshot
        {
            ClassName = "#32770",
            Title = "打开",
            Descendants = new[]
            {
                new DialogControl("DUIViewWndClassName", 0),
                new DialogControl("DirectUIHWND", 0),
                new DialogControl("Breadcrumb Parent", 0),
                new DialogControl("ComboBox", FileDialogClassifier.FileNameControlId),
                new DialogControl("Edit", 0)
            }
        });
        Assert.Equal(FileDialogKind.CommonItem, common);

        var toolbar = FileDialogClassifier.Classify(new DialogSnapshot
        {
            ClassName = "#32770",
            Title = "Open",
            Descendants = new[]
            {
                new DialogControl("DUIViewWndClassName", 0),
                new DialogControl("DirectUIHWND", 0),
                new DialogControl("ToolbarWindow32", 0),
                new DialogControl("ComboBox", 0x47C)
            }
        });
        Assert.Equal(FileDialogKind.CommonItem, toolbar);
    }

    [Fact]
    public void Legacy_get_open_file_name_is_recognized_and_message_boxes_are_not()
    {
        var legacy = FileDialogClassifier.Classify(new DialogSnapshot
        {
            ClassName = "#32770",
            Title = "Open",
            Descendants = new[]
            {
                new DialogControl("Edit", FileDialogClassifier.LegacyFileNameEditId),
                new DialogControl("ListBox", FileDialogClassifier.FileListId),
                new DialogControl("ComboBox", 0x470)
            }
        });
        Assert.Equal(FileDialogKind.Legacy, legacy);

        var explorerStyle = FileDialogClassifier.Classify(new DialogSnapshot
        {
            ClassName = "#32770",
            Title = "Open",
            Descendants = new[]
            {
                new DialogControl("ComboBox", 0x47C),
                new DialogControl("SysListView32", 0),
                new DialogControl("Static", 0x441)
            }
        });
        Assert.Equal(FileDialogKind.Legacy, explorerStyle);

        var message = FileDialogClassifier.Classify(new DialogSnapshot
        {
            ClassName = "#32770",
            Title = "AltPane",
            Descendants = new[]
            {
                new DialogControl("Static", 0xFFFF),
                new DialogControl("Button", 1),
                new DialogControl("Button", 2)
            }
        });
        Assert.Equal(FileDialogKind.None, message);

        var duiWithoutAddress = FileDialogClassifier.Classify(new DialogSnapshot
        {
            ClassName = "#32770",
            Title = "Options",
            Descendants = new[]
            {
                new DialogControl("DUIViewWndClassName", 0),
                new DialogControl("DirectUIHWND", 0),
                new DialogControl("Button", 1)
            }
        });
        Assert.Equal(FileDialogKind.None, duiWithoutAddress);
        Assert.Equal(FileDialogKind.None, FileDialogClassifier.Classify(new DialogSnapshot { ClassName = "Notepad", Title = "Open" }));
    }

    [Fact]
    public void Save_titles_are_detected_without_matching_unsaved()
    {
        Assert.True(FileDialogClassifier.IsSaveDialog("另存为"));
        Assert.True(FileDialogClassifier.IsSaveDialog("保存"));
        Assert.True(FileDialogClassifier.IsSaveDialog("Save As"));
        Assert.True(FileDialogClassifier.IsSaveDialog("SaveAs"));
        Assert.False(FileDialogClassifier.IsSaveDialog("打开"));
        Assert.False(FileDialogClassifier.IsSaveDialog("Open"));
        Assert.False(FileDialogClassifier.IsSaveDialog("Unsaved changes"));
        Assert.False(FileDialogClassifier.IsSaveDialog(null));
    }
}

public class FolderMruTests
{
    [Fact]
    public void Remember_moves_a_folder_to_the_front_and_drops_the_oldest()
    {
        var mru = new FolderMru(2);
        mru.Remember(@"C:\Work");
        mru.Remember(@"D:\Notes\");
        mru.Remember(@"c:\work");
        Assert.Equal(new[] { @"c:\work", @"D:\Notes" }, mru.Entries);
        mru.Remember(@"E:\Third");
        Assert.Equal(new[] { @"E:\Third", @"c:\work" }, mru.Entries);
        mru.Remember("Documents");
        mru.Remember("  ");
        Assert.Equal(2, mru.Entries.Count);
    }

    [Fact]
    public void The_list_round_trips_newest_first()
    {
        var path = Path.Combine(Path.GetTempPath(), "altpane-tests", Guid.NewGuid().ToString("N"), "folder-mru.json");
        var mru = new FolderMru();
        mru.Remember(@"C:\Older");
        mru.Remember(@"C:\Newer");
        FolderMruStore.Save(path, mru);
        var loaded = FolderMruStore.Load(path);
        Assert.Equal(new[] { @"C:\Newer", @"C:\Older" }, loaded.Entries);
    }
}

public class FolderMatchTests
{
    [Fact]
    public void Terms_are_and_and_pinyin_initials_match_the_folder_name()
    {
        Assert.True(FolderMatch.Matches("doc", @"C:\Users\me\Documents"));
        Assert.True(FolderMatch.Matches("my doc", @"C:\Users\me\My Documents"));
        Assert.False(FolderMatch.Matches("my zz", @"C:\Users\me\My Documents"));
        Assert.True(FolderMatch.Matches("yy", @"D:\音乐"));
        Assert.True(FolderMatch.Matches("yinyue", @"D:\音乐"));
        Assert.True(FolderMatch.Matches("wd", @"C:\Users\me\文档"));
        Assert.Equal("folder:yy", FolderMatch.EverythingQuery(" yy "));
        Assert.Equal("", FolderMatch.EverythingQuery("  "));
    }

    [Fact]
    public void The_built_in_index_returns_matching_directories()
    {
        var index = new FileIndex(
            new[] { @"C:\Users\me\文档", @"C:\Users\me\Documents", @"C:\Windows" },
            new[] { new FileSlot(0, "a.txt"), new FileSlot(1, "b.txt"), new FileSlot(2, "c.txt") },
            0);
        var hits = FolderMatch.SearchIndex(index, "doc", null, 10);
        Assert.Equal(new[] { @"C:\Users\me\Documents" }, hits);
        var pinyin = FolderMatch.SearchIndex(index, "wd", null, 10);
        Assert.Equal(new[] { @"C:\Users\me\文档" }, pinyin);
    }

    [Fact]
    public void An_empty_query_lists_explorer_then_recent_and_a_query_adds_search()
    {
        var idle = FolderMatch.Compose(
            "",
            new[] { @"C:\Explorer", @"D:\Shared" },
            new[] { @"D:\Shared", @"E:\Recent" },
            new[] { @"F:\Search" });
        Assert.Equal(new[] { @"C:\Explorer", @"D:\Shared", @"E:\Recent" }, idle.Select(row => row.Path));
        Assert.Equal(FolderOrigin.Explorer, idle[0].Origin);
        Assert.Equal(FolderOrigin.Recent, idle[2].Origin);

        var filtered = FolderMatch.Compose(
            "recent",
            new[] { @"C:\Explorer" },
            new[] { @"E:\Recent" },
            new[] { @"E:\Recent Notes", @"C:\Other" });
        Assert.Equal(new[] { @"E:\Recent", @"E:\Recent Notes" }, filtered.Select(row => row.Path));
        Assert.Equal(FolderOrigin.Recent, filtered[0].Origin);
        Assert.Equal(FolderOrigin.Search, filtered[1].Origin);
    }
}

public class DialogNavigationTests
{
    [Fact]
    public void A_save_dialog_restores_the_typed_filename_after_the_folder_is_accepted()
    {
        var surface = new FakeDialog("notes.txt", @"C:\start");
        var result = DialogNavigation.Go(surface, @"D:\Work", saveDialog: true);
        Assert.True(result.Succeeded);
        Assert.False(result.UsedAddressBar);
        Assert.Equal("notes.txt", result.RestoredName);
        Assert.Equal("notes.txt", surface.FileName);
        Assert.Equal(@"D:\Work", surface.CurrentLocation);
        Assert.Equal(1, surface.Submits);
        Assert.Equal(0, surface.AddressCalls);
    }

    [Fact]
    public void An_open_dialog_does_not_put_the_filename_back()
    {
        var surface = new FakeDialog("notes.txt", @"C:\start");
        var result = DialogNavigation.Go(surface, @"D:\Work", saveDialog: false);
        Assert.True(result.Succeeded);
        Assert.Equal("", result.RestoredName);
        Assert.Equal("", surface.FileName);
    }

    [Fact]
    public void A_full_file_path_restores_only_the_file_name()
    {
        var surface = new FakeDialog(@"C:\old\report.docx", @"C:\old");
        var result = DialogNavigation.Go(surface, @"D:\Work\", saveDialog: true);
        Assert.True(result.Succeeded);
        Assert.Equal("report.docx", surface.FileName);
        Assert.Equal("", DialogNavigation.FileNameToRestore(@"D:\Work\", true));
    }

    [Fact]
    public void The_address_bar_is_used_when_the_filename_edit_does_not_navigate()
    {
        var surface = new FakeDialog("notes.txt", @"C:\start") { FileNameWorks = false };
        var result = DialogNavigation.Go(surface, @"D:\Work", saveDialog: true);
        Assert.True(result.Succeeded);
        Assert.True(result.UsedAddressBar);
        Assert.Equal(@"D:\Work", surface.CurrentLocation);
        Assert.Equal("notes.txt", surface.FileName);
        Assert.Equal(1, surface.Submits);
        Assert.Equal(1, surface.AddressCalls);
    }

    [Fact]
    public void A_failed_jump_puts_the_original_filename_back()
    {
        var surface = new FakeDialog("notes.txt", @"C:\start")
        {
            FileNameWorks = false,
            AddressWorks = false
        };
        var result = DialogNavigation.Go(surface, @"D:\Missing", saveDialog: true);
        Assert.False(result.Succeeded);
        Assert.False(result.UsedAddressBar);
        Assert.Equal(1, surface.AddressCalls);
        Assert.Equal("notes.txt", surface.FileName);
        Assert.Equal(@"C:\start", surface.CurrentLocation);
    }

    [Fact]
    public void A_missing_folder_is_not_submitted()
    {
        var surface = new FakeDialog("notes.txt", @"C:\start");
        var result = DialogNavigation.Go(surface, @"D:\Missing", saveDialog: true, exists: _ => false);
        Assert.False(result.Succeeded);
        Assert.Equal("not-found", result.Detail);
        Assert.Equal(0, surface.Submits);
        Assert.Equal(0, surface.AddressCalls);
        Assert.Equal("notes.txt", surface.FileName);
    }

    [Fact]
    public void Both_dialog_kinds_use_the_filename_edit_then_the_address_bar()
    {
        Assert.Equal(
            new[] { JumpMethod.FileNameEdit, JumpMethod.AddressBar },
            DialogNavigation.Plan(FileDialogKind.Legacy));
        Assert.Equal(
            new[] { JumpMethod.FileNameEdit, JumpMethod.AddressBar },
            DialogNavigation.Plan(FileDialogKind.CommonItem));

        var seen = new List<string>();
        var surface = new OrderedDialog();
        var result = DialogNavigation.Go(surface, @"D:\Work", saveDialog: true, exists: _ => true, onStep: step => seen.Add(step.Method + ":" + step.Detail));
        Assert.True(result.Succeeded);
        Assert.Equal("FileNameEdit", result.Method);
        Assert.Equal(new[] { "FileNameEdit:ok" }, seen);
        Assert.Equal(1, surface.Submits);
        Assert.Equal("notes.txt", surface.FileName);
    }

    [Fact]
    public void A_missing_folder_is_reported_before_any_dialog_method()
    {
        var seen = new List<string>();
        var surface = new FakeDialog("notes.txt", @"C:\start");
        DialogNavigation.Go(surface, @"D:\Missing", saveDialog: false, exists: _ => false, onStep: step => seen.Add(step.Detail));
        Assert.Equal(new[] { "not-found" }, seen);
        Assert.Equal(0, surface.Submits);
    }

    [Fact]
    public void The_jump_button_uses_the_selection_then_the_first_row_then_a_typed_path()
    {
        Assert.Equal(@"D:\Selected", JumpTarget.Choose(@"D:\Selected", @"D:\First", @"D:\Typed"));
        Assert.Equal(@"D:\First", JumpTarget.Choose("  ", @"D:\First", "docs"));
        Assert.Equal(@"D:\Typed", JumpTarget.Choose(null, null, @"D:\Typed"));
        Assert.Null(JumpTarget.Choose(null, null, "docs"));
        Assert.Null(JumpTarget.Choose("", "", "  "));
    }

    sealed class OrderedDialog : IDialogSurface
    {
        public string FileName { get; set; } = "notes.txt";
        public string CurrentLocation { get; set; } = @"C:\start";
        public int Submits { get; private set; }
        public FileDialogKind Kind => FileDialogKind.CommonItem;

        public void SubmitFileName()
        {
            Submits++;
            CurrentLocation = FolderPath.Normalize(FileName);
            FileName = "";
        }

        public bool TryNavigateAddress(string folder) => false;
    }

    sealed class FakeDialog : IDialogSurface
    {
        public FakeDialog(string fileName, string location)
        {
            FileName = fileName;
            CurrentLocation = location;
        }

        public string FileName { get; set; }
        public string CurrentLocation { get; set; }
        public bool FileNameWorks { get; set; } = true;
        public bool AddressWorks { get; set; } = true;
        public int Submits { get; private set; }
        public int AddressCalls { get; private set; }

        public void SubmitFileName()
        {
            Submits++;
            if (!FileNameWorks) return;
            CurrentLocation = FolderPath.Normalize(FileName);
            FileName = "";
        }

        public bool TryNavigateAddress(string folder)
        {
            AddressCalls++;
            if (!AddressWorks) return false;
            CurrentLocation = folder;
            return true;
        }
    }
}

public class DialogPanelAndVersionTests
{
    [Fact]
    public void The_search_bar_sits_on_the_bottom_edge_and_the_list_opens_upward()
    {
        var work = new RectangleMath.RectI(0, 0, 1000, 800);
        var dialog = new RectangleMath.RectI(100, 100, 400, 300);
        var left = DialogPanelLayout.Dock(dialog, work, FileDialogPanelEdge.Bottom, 280, 32, gap: 0, inset: 8, buttonReserve: 148);
        Assert.False(left.Flipped);
        Assert.Equal(new DialogPanelLayout.Slot(108, 400, 280, 32, false), left);

        var right = DialogPanelLayout.Dock(dialog, work, FileDialogPanelEdge.Right, 280, 32, gap: 0, inset: 8, buttonReserve: 148);
        Assert.False(right.Flipped);
        Assert.Equal(new DialogPanelLayout.Slot(212, 400, 280, 32, false), right);

        var narrow = DialogPanelLayout.Dock(new RectangleMath.RectI(100, 100, 200, 300), work, FileDialogPanelEdge.Bottom, 280, 32, 0, 8, 148);
        Assert.Equal(184, narrow.Width);
        Assert.Equal(108, narrow.X);

        var crowded = new RectangleMath.RectI(100, 700, 400, 80);
        var inside = DialogPanelLayout.Dock(crowded, work, FileDialogPanelEdge.Bottom, 280, 32, 0, 8, 148);
        Assert.True(inside.Flipped);
        Assert.Equal(740, inside.Y);
        Assert.Equal(32, inside.Height);

        var insideRight = DialogPanelLayout.Dock(new RectangleMath.RectI(100, 700, 800, 80), work, FileDialogPanelEdge.Right, 280, 32, 0, 8, 148);
        Assert.True(insideRight.Flipped);
        Assert.Equal(900 - 8 - 148 - 280, insideRight.X);
        Assert.Equal(280, insideRight.Width);

        var popup = DialogPanelLayout.ExpandUp(left, work, 120);
        Assert.Equal(new DialogPanelLayout.Slot(108, 280, 280, 152, false), popup);
        Assert.Equal(left.Y + left.Height, popup.Y + popup.Height);

        var tight = DialogPanelLayout.ExpandUp(new DialogPanelLayout.Slot(10, 4, 200, 32, true), work, 200);
        Assert.Equal(0, tight.Y);
        Assert.Equal(36, tight.Height);
    }

    [Fact]
    public void A_two_digit_patch_sorts_after_0_4_9_and_formats_as_four_parts()
    {
        Assert.True(ProductVersion.Compare("0.4.9", "0.4.10") < 0);
        Assert.True(ProductVersion.Compare("v0.4.10", "0.4.11") < 0);
        Assert.Equal(0, ProductVersion.Compare("0.4.10", "0.4.10.0"));
        Assert.True(string.Compare("0.4.10", "0.4.9", StringComparison.Ordinal) < 0);
        Assert.Equal("0.4.10", ProductVersion.Display(new Version(0, 4, 10, 0)));
        Assert.Equal("0.4.11", ProductVersion.Display(new Version(0, 4, 11, 0)));
        Assert.Equal("0.4.12", ProductVersion.Display(new Version(0, 4, 12, 0)));
        Assert.Equal("0.4.13", ProductVersion.Display(new Version(0, 4, 13, 0)));
        Assert.Equal("0.4.14", ProductVersion.Display(new Version(0, 4, 14, 0)));
        Assert.Equal("0.4.15", ProductVersion.Display(new Version(0, 4, 15, 0)));
        Assert.Equal("0.4.16", ProductVersion.Display(new Version(0, 4, 16, 0)));
        Assert.Equal("0.4.17", ProductVersion.Display(new Version(0, 4, 17, 0)));
        Assert.Equal("0.4.18", ProductVersion.Display(new Version(0, 4, 18, 0)));
        Assert.Equal("0.4.19", ProductVersion.Display(new Version(0, 4, 19, 0)));
        Assert.Equal("0.4.20", ProductVersion.Display(new Version(0, 4, 20, 0)));
        Assert.Equal("0.4.21", ProductVersion.Display(new Version(0, 4, 21, 0)));
        Assert.Equal("0.4.22", ProductVersion.Display(new Version(0, 4, 22, 0)));
        Assert.Equal("0.4.23", ProductVersion.Display(new Version(0, 4, 23, 0)));
        Assert.Equal("0.4.24", ProductVersion.Display(new Version(0, 4, 24, 0)));
        Assert.Equal("0.4.24", ProductVersion.Display(null));
        Assert.True(ProductVersion.Compare("0.4.11", "0.4.12") < 0);
        Assert.True(ProductVersion.Compare("0.4.12", "0.4.13") < 0);
        Assert.True(ProductVersion.Compare("0.4.13", "0.4.14") < 0);
        Assert.True(ProductVersion.Compare("0.4.14", "0.4.15") < 0);
        Assert.True(ProductVersion.Compare("0.4.15", "0.4.16") < 0);
        Assert.True(ProductVersion.Compare("0.4.16", "0.4.17") < 0);
        Assert.True(ProductVersion.Compare("0.4.17", "0.4.18") < 0);
        Assert.True(ProductVersion.Compare("0.4.18", "0.4.19") < 0);
        Assert.True(ProductVersion.Compare("0.4.19", "0.4.20") < 0);
        Assert.True(ProductVersion.Compare("0.4.20", "0.4.21") < 0);
        Assert.True(ProductVersion.Compare("0.4.21", "0.4.22") < 0);
        Assert.True(ProductVersion.Compare("0.4.22", "0.4.23") < 0);
        Assert.True(ProductVersion.Compare("0.4.23", "0.4.24") < 0);
        Assert.Equal("0.4.10.0", ProductVersion.AssemblyVersion("v0.4.10"));
        Assert.Equal("0.4.11.0", ProductVersion.AssemblyVersion("v0.4.11"));
        Assert.Equal("0.4.12.0", ProductVersion.AssemblyVersion("v0.4.12"));
        Assert.Equal("0.4.13.0", ProductVersion.AssemblyVersion("v0.4.13"));
        Assert.Equal("0.4.14.0", ProductVersion.AssemblyVersion("v0.4.14"));
        Assert.Equal("0.4.15.0", ProductVersion.AssemblyVersion("v0.4.15"));
        Assert.Equal("0.4.16.0", ProductVersion.AssemblyVersion("v0.4.16"));
        Assert.Equal("0.4.17.0", ProductVersion.AssemblyVersion("v0.4.17"));
        Assert.Equal("0.4.18.0", ProductVersion.AssemblyVersion("v0.4.18"));
        Assert.Equal("0.4.19.0", ProductVersion.AssemblyVersion("v0.4.19"));
        Assert.Equal("0.4.20.0", ProductVersion.AssemblyVersion("v0.4.20"));
        Assert.Equal("0.4.21.0", ProductVersion.AssemblyVersion("v0.4.21"));
        Assert.Equal("0.4.22.0", ProductVersion.AssemblyVersion("v0.4.22"));
        Assert.Equal("0.4.23.0", ProductVersion.AssemblyVersion("v0.4.23"));
        Assert.Equal("0.4.24.0", ProductVersion.AssemblyVersion("v0.4.24"));
        Assert.Equal("0.4.10.0", ProductVersion.AssemblyVersion("0.4.10"));
        Assert.False(ProductVersion.TryParse("0.4", out _));
    }

    [Fact]
    public void Schema_9_turns_quick_jump_on_and_keeps_an_explicit_choice()
    {
        var directory = Path.Combine(Path.GetTempPath(), "altpane-tests", Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(directory);
        var oldPath = Path.Combine(directory, "old.json");
        File.WriteAllText(oldPath, """{ "version": 8, "showFrequentSidebar": false }""");
        var migrated = SettingsStore.Load(oldPath);
        Assert.True(migrated.Migrated);
        Assert.Equal(AppSettings.CurrentSchema, migrated.Settings.Version);
        Assert.True(migrated.Settings.FileDialogJump);
        Assert.Equal(FileDialogPanelEdge.Bottom, migrated.Settings.FileDialogPanelEdge);
        Assert.Equal(VirtualKeys.G, migrated.Settings.FileDialogHotkey!.VirtualKey);
        Assert.Equal(ModifierKeys.Control, migrated.Settings.FileDialogHotkey.Modifiers);
        Assert.False(migrated.Settings.ShowFrequentSidebar);

        var chosen = Path.Combine(directory, "chosen.json");
        File.WriteAllText(chosen, """
        { "version": 9, "fileDialogJump": false, "fileDialogPanelEdge": "Right", "fileDialogHotkey": { "modifiers": 6, "virtualKey": 71 } }
        """);
        var kept = SettingsStore.Load(chosen);
        Assert.True(kept.Migrated);
        Assert.Equal(AppSettings.CurrentSchema, kept.Settings.Version);
        Assert.True(kept.Settings.CombineTiledWindows);
        Assert.False(kept.Settings.FileDialogJump);
        Assert.Equal(FileDialogPanelEdge.Right, kept.Settings.FileDialogPanelEdge);
        Assert.Equal(ModifierKeys.Control | ModifierKeys.Shift, kept.Settings.FileDialogHotkey!.Modifiers);

        var fresh = AppSettings.CreateDefault();
        SettingsStore.Save(oldPath, fresh);
        var round = SettingsStore.Load(oldPath);
        Assert.False(round.Migrated);
        Assert.True(round.Settings.FileDialogJump);
        Assert.True(FileDialogHotkey.Matches(round.Settings.FileDialogHotkey, VirtualKeys.G, new ModifierState(false, true, false, false)));
        Assert.False(FileDialogHotkey.Matches(round.Settings.FileDialogHotkey, VirtualKeys.G, new ModifierState(false, true, true, false)));
    }
}
