using System.Runtime.InteropServices;
using AltPane.Core.Dialogs;

namespace AltPane;

/// <summary>Folders open in File Explorer. Called only while a file dialog panel is showing.</summary>
internal static class ExplorerFolders
{
    static readonly Guid ShellWindowsClsid = new("9BA05972-F6A8-11CF-A442-00A0C90A8F39");

    // Create, use and release every COM object in the same background apartment.
    // FolderSuggestions serializes requests even if a call stalls across opens.
    public static Task<IReadOnlyList<string>> OpenAsync(CancellationToken token)
    {
        var done = new TaskCompletionSource<IReadOnlyList<string>>(TaskCreationOptions.RunContinuationsAsynchronously);
        var thread = new Thread(() =>
        {
            try { done.SetResult(token.IsCancellationRequested ? [] : Open(token)); }
            catch (Exception ex) { done.SetException(ex); }
        }) { Name = "AltPane.ExplorerFolders", IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return done.Task;
    }

    static IReadOnlyList<string> Open(CancellationToken token)
    {
        var result = new List<string>();
        object? shell = null;
        try
        {
            var type = Type.GetTypeFromCLSID(ShellWindowsClsid);
            if (type is null) return result;
            shell = Activator.CreateInstance(type);
            if (shell is null) return result;
            dynamic windows = shell;
            int count = windows.Count;
            for (var i = 0; i < count && !token.IsCancellationRequested; i++)
            {
                object? item = null;
                try
                {
                    item = windows.Item(i);
                    if (item is null) continue;
                    dynamic window = item;
                    var url = (string?)window.LocationURL ?? "";
                    if (url.StartsWith("file:", StringComparison.OrdinalIgnoreCase)
                        && Uri.TryCreate(url, UriKind.Absolute, out var uri)
                        && uri.IsFile)
                    {
                        var path = FolderPath.Normalize(uri.LocalPath);
                        if (FolderPath.IsAbsolute(path)) result.Add(path);
                    }
                }
                catch (COMException)
                {
                    // A tab may close between Count, Item and LocationURL.
                }
                catch (Exception ex)
                {
                    AppLog.Error(ex);
                }
                finally
                {
                    if (item is not null && Marshal.IsComObject(item))
                        Marshal.ReleaseComObject(item);
                }
            }
        }
        catch (Exception ex)
        {
            AppLog.Error(ex);
        }
        finally
        {
            if (shell is not null && Marshal.IsComObject(shell))
                Marshal.ReleaseComObject(shell);
        }
        return result;
    }
}
