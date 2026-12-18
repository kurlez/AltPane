using AltPane.Core.Search;

namespace AltPane.Core.Dialogs;

public enum FolderOrigin
{
    Explorer,
    Recent,
    Search
}

public readonly record struct FolderSuggestion(string Path, string Name, FolderOrigin Origin);

/// <summary>
/// Folder matching for the dialog panel. Terms are AND. A term hits a case-insensitive
/// substring of the folder name or the full path, or pinyin initials of the name.
/// </summary>
public static class FolderMatch
{
    public static string EverythingQuery(string? text)
    {
        if (string.IsNullOrWhiteSpace(text)) return "";
        return "folder:" + text.Trim();
    }

    public static int Score(string? query, string? path) => ScoreTerms(SplitTerms(query), path);

    static string[] SplitTerms(string? query) =>
        query?.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries) ?? Array.Empty<string>();

    static int ScoreTerms(string[] terms, string? path)
    {
        var normal = FolderPath.Normalize(path);
        if (normal.Length == 0) return -1;
        if (terms.Length == 0) return 0;
        var name = FolderPath.Leaf(normal);
        var worst = 0;
        foreach (var term in terms)
        {
            var score = ScoreTerm(name, normal, term);
            if (score < 0) return -1;
            if (score > worst) worst = score;
        }
        return worst;
    }

    public static bool Matches(string? query, string? path) => Score(query, path) >= 0;

    public static IReadOnlyList<string> SearchIndex(FileIndex index, string? query, IReadOnlyList<string>? excluded, int limit,
        CancellationToken cancellationToken = default)
    {
        if (index.DirectoryCount == 0 || limit <= 0 || string.IsNullOrWhiteSpace(query))
            return Array.Empty<string>();
        cancellationToken.ThrowIfCancellationRequested();
        var terms = SplitTerms(query);
        // Keep the first spelling even when Unicode case variants produce different initials.
        var seen = new HashSet<string>(index.DirectoryCount, StringComparer.OrdinalIgnoreCase);
        var ranked = new SortedSet<(int Score, string Path)>(ByScoreThenPath);
        for (var i = 0; i < index.DirectoryCount; i++)
        {
            cancellationToken.ThrowIfCancellationRequested();
            var path = FolderPath.Normalize(index.Directory(i));
            if (path.Length == 0 || !seen.Add(path)) continue;
            var score = ScoreTerms(terms, path);
            if (score < 0) continue;
            // The cutoff only improves. Avoid splitting paths for exclusions when
            // a candidate can no longer make the list.
            var candidate = (score, path);
            if (ranked.Count == limit && ByScoreThenPath.Compare(candidate, ranked.Max) >= 0) continue;
            if (FileIndexPaths.IsExcluded(path, excluded)) continue;
            ranked.Add(candidate);
            if (ranked.Count > limit) ranked.Remove(ranked.Max);
        }

        var result = new List<string>(ranked.Count);
        foreach (var item in ranked) result.Add(item.Path);
        return result;
    }

    static readonly IComparer<(int Score, string Path)> ByScoreThenPath =
        Comparer<(int Score, string Path)>.Create(static (a, b) =>
        {
            var byScore = a.Score.CompareTo(b.Score);
            return byScore != 0 ? byScore : string.Compare(a.Path, b.Path, StringComparison.OrdinalIgnoreCase);
        });

    public static IReadOnlyList<string> Merge(IReadOnlyList<string>? primary, IReadOnlyList<string>? secondary, int limit)
    {
        var result = new List<string>();
        if (limit <= 0) return result;
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void Add(IReadOnlyList<string>? paths)
        {
            if (paths is null) return;
            foreach (var path in paths)
            {
                if (result.Count >= limit) return;
                var normal = FolderPath.Normalize(path);
                if (normal.Length == 0 || !seen.Add(normal)) continue;
                result.Add(normal);
            }
        }
        Add(primary);
        Add(secondary);
        return result;
    }

    public static IReadOnlyList<FolderSuggestion> Compose(
        string? query,
        IReadOnlyList<string>? explorer,
        IReadOnlyList<string>? recent,
        IReadOnlyList<string>? matches,
        int limit = 16)
    {
        if (limit <= 0) return Array.Empty<FolderSuggestion>();
        var terms = SplitTerms(query);
        var ranked = new List<(int Score, int Origin, string Path)>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void Consider(IReadOnlyList<string>? paths, FolderOrigin origin)
        {
            if (paths is null) return;
            foreach (var path in paths)
            {
                var normal = FolderPath.Normalize(path);
                if (normal.Length == 0 || !seen.Add(normal)) continue;
                var score = ScoreTerms(terms, normal);
                if (score < 0) continue;
                ranked.Add((score, (int)origin, normal));
            }
        }

        Consider(explorer, FolderOrigin.Explorer);
        Consider(recent, FolderOrigin.Recent);
        if (terms.Length > 0)
            Consider(matches, FolderOrigin.Search);

        ranked.Sort(static (a, b) =>
        {
            var byScore = a.Score.CompareTo(b.Score);
            if (byScore != 0) return byScore;
            var byOrigin = a.Origin.CompareTo(b.Origin);
            if (byOrigin != 0) return byOrigin;
            return string.Compare(a.Path, b.Path, StringComparison.OrdinalIgnoreCase);
        });
        if (ranked.Count > limit) ranked.RemoveRange(limit, ranked.Count - limit);
        var result = new List<FolderSuggestion>(ranked.Count);
        foreach (var item in ranked)
            result.Add(new FolderSuggestion(item.Path, FolderPath.Leaf(item.Path), (FolderOrigin)item.Origin));
        return result;
    }

    static int ScoreTerm(string name, string path, string term)
    {
        if (name.Equals(term, StringComparison.OrdinalIgnoreCase)) return 0;
        if (name.StartsWith(term, StringComparison.OrdinalIgnoreCase)) return 1;
        if (name.Contains(term, StringComparison.OrdinalIgnoreCase)) return 2;
        if (path.Contains(term, StringComparison.OrdinalIgnoreCase)) return 3;
        if (term.Length >= 2 && HasAlternateSpelling(name, term)
            && (Pinyin.InitialsHit(name, term) || Pinyin.SpellHit(name, term))) return 4;
        return -1;
    }

    // A single ASCII word has just one initial, and its spelling was already
    // checked above. Pinyin also allows "v" to be typed as "u".
    static bool HasAlternateSpelling(string name, string term)
    {
        if (!System.Text.Ascii.IsValid(term)) return true;
        foreach (var ch in name)
            if (!char.IsAsciiLetterOrDigit(ch) || ch is 'v' or 'V') return true;
        return false;
    }
}
