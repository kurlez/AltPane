using AltPane.Core.Dialogs;
using Xunit;

namespace AltPane.Tests;

public class DialogMessageTests
{
    [Theory]
    [InlineData(@"D:\Work\", @"D:\Work\", true)]
    [InlineData(@"C:\", @"C:\", true)]
    [InlineData(@"\\server\share\", @"\\server\share\", true)]
    [InlineData(@"D:\Work\", @"D:\Other\", false)]
    [InlineData(@"D:\Work\", @"D:\", false)]
    [InlineData(@"D:\Work\", @"D:\Work", false)]
    [InlineData(@"D:\Work\", null, false)]
    [InlineData(@"D:\report.docx", @"D:\report.docx", false)]
    [InlineData(@"relative\", @"relative\", false)]
    [InlineData("D:\\Work\0\\", "D:\\Work\0\\", false)]
    public void The_default_button_requires_the_complete_folder_text(string expected, string? actual, bool allowed)
    {
        Assert.Equal(allowed, DialogNavigation.CanSubmit(expected, actual));
    }

    [Fact]
    public void An_uncertain_submit_restores_the_original_name_without_repeating_navigation()
    {
        var surface = new UnresponsiveDialog();
        Assert.Throws<TimeoutException>(() => DialogNavigation.Go(surface, @"D:\Work", saveDialog: true));
        Assert.Equal("report.docx", surface.FileName);
        Assert.Equal(1, surface.Submits);
        Assert.Equal(0, surface.AddressCalls);
    }

    sealed class UnresponsiveDialog : IDialogSurface
    {
        public string FileName { get; set; } = "report.docx";
        public string CurrentLocation => @"C:\";
        public int Submits { get; private set; }
        public int AddressCalls { get; private set; }

        public void SubmitFileName()
        {
            Submits++;
            throw new TimeoutException();
        }

        public bool TryNavigateAddress(string folder)
        {
            AddressCalls++;
            return true;
        }
    }
}
