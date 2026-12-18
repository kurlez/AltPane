using AltPane.Core.Switcher;
using Xunit;

namespace AltPane.Tests;

public class WindowChangeQueueTests
{
    const uint Show = 0x8002;
    const uint NameChange = 0x800C;

    static WindowChangeQueue Ready()
    {
        var queue = new WindowChangeQueue();
        Assert.True(queue.CompleteScan(queue.Revision));
        return queue;
    }

    [Fact]
    public void A_burst_wakes_once_and_reads_each_handle_once_in_first_seen_order()
    {
        var queue = Ready();
        Assert.True(queue.Enqueue(9, Show, 123, false));
        Assert.False(queue.Enqueue(4, Show, 456, false));
        for (var i = 0; i < 10_000; i++)
            Assert.False(queue.Enqueue(9, NameChange, 123, true));
        Assert.False(queue.NeedsScan);
        Assert.Equal(new nint[] { 9, 4 }, queue.Drain());
        Assert.True(queue.Enqueue(9, NameChange, 123, true));
        Assert.Equal(new nint[] { 9 }, queue.Drain());
    }

    [Fact]
    public void Only_an_extra_distinct_handle_invalidates_a_full_queue()
    {
        var queue = Ready();
        var revision = queue.Revision;
        for (var i = 1; i <= WindowChangeQueue.Capacity; i++)
            queue.Enqueue(i, Show, 123, false);
        Assert.False(queue.Enqueue(1, NameChange, 123, true));
        Assert.False(queue.NeedsScan);
        Assert.True(queue.Enqueue(WindowChangeQueue.Capacity + 1, Show, 123, false));
        Assert.True(queue.NeedsScan);
        Assert.False(queue.CompleteScan(revision));
        Assert.True(queue.CompleteScan(queue.Revision));
        Assert.Empty(queue.Drain());
    }

    [Theory]
    [InlineData(WindowChangeQueue.ObjectDestroy)]
    [InlineData(WindowChangeQueue.ObjectHide)]
    public void A_gone_window_is_rechecked_if_tracked_even_after_the_pid_disappears(uint removal)
    {
        var queue = Ready();
        Assert.False(queue.Enqueue(1, removal, 0, false));
        Assert.False(queue.Enqueue(2, NameChange, 0, true));
        Assert.True(queue.Enqueue(3, removal, 0, true));
        // A replacement window with the same HWND gets one fresh read.
        Assert.False(queue.Enqueue(3, Show, 456, false));
        Assert.Equal(new nint[] { 3 }, queue.Drain());
    }

    [Fact]
    public void A_scan_preserves_later_edits_and_rejects_an_obsolete_snapshot()
    {
        var queue = Ready();
        var before = queue.Revision;
        queue.Invalidate();
        var current = queue.Revision;
        queue.Enqueue(7, Show, 123, false);
        Assert.False(queue.CompleteScan(before));
        Assert.Empty(queue.Drain());
        Assert.True(queue.CompleteScan(current));
        Assert.False(queue.CompleteScan(current));
        Assert.Equal(new nint[] { 7 }, queue.Drain());
    }
}
