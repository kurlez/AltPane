using AltPane.Core.Dialogs;
using AltPane.Core.Search;
using Xunit;

namespace AltPane.Tests;

public class FolderIndexSearchTests
{
    [Theory]
    [InlineData("doc", 1)]
    [InlineData("doc", 5)]
    [InlineData("  proj\tDOC ", 4)]
    [InlineData("doc", 100)]
    [InlineData("σa", 1)]
    public void Bounded_results_match_full_ranking_with_exclusions_and_duplicates(string query, int limit)
    {
        var directories = new[]
        {
            @"Z:\Docs\InPath", @"Z:\MyDocs", @"Z:\DocFiles", @"Y:\Doc", @"X:\Docs",
            @"D:\Proj\Docs\", @"d:/proj/docs", @"A:\node_modules\Doc", @"B:\Hidden\Doc",
            @"C:\Proj\Doc", @"c:\PROJ\DOC", @"C:\Proj\Docs", @"z:\DOCS\INPATH",
            @"C:\ς-A", @"C:\σ-A"
        };
        var excluded = new[] { @"B:\Hidden" };
        var expected = directories.Select(FolderPath.Normalize)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .Where(path => !FileIndexPaths.IsExcluded(path, excluded))
            .Select(path => (Path: path, Score: FolderMatch.Score(query, path)))
            .Where(hit => hit.Score >= 0)
            .OrderBy(hit => hit.Score)
            .ThenBy(hit => hit.Path, StringComparer.OrdinalIgnoreCase)
            .Take(limit)
            .Select(hit => hit.Path);

        var index = new FileIndex(directories, Array.Empty<FileSlot>(), 0);
        Assert.Equal(expected, FolderMatch.SearchIndex(index, query, excluded, limit));
    }

    [Theory]
    [InlineData("My Documents", "md")]
    [InlineData("New-Folder", "wfol")]
    [InlineData("Vue", "uue")]
    [InlineData("音乐", "yinyue")]
    [InlineData("文档", "wd")]
    public void Alternate_spellings_still_match(string name, string query)
    {
        var path = @"C:\" + name;
        var index = new FileIndex(new[] { path }, Array.Empty<FileSlot>(), 0);
        Assert.Equal(4, FolderMatch.Score(query, path));
        Assert.Equal(path, Assert.Single(FolderMatch.SearchIndex(index, query, null, 1)));
    }

    [Fact]
    public void A_superseded_search_stops_before_scanning_the_index()
    {
        var index = new FileIndex(new[] { @"C:\Docs" }, Array.Empty<FileSlot>(), 0);
        var token = new CancellationToken(canceled: true);
        Assert.Throws<OperationCanceledException>(() => FolderMatch.SearchIndex(index, "doc", null, 1, token));
    }
}
