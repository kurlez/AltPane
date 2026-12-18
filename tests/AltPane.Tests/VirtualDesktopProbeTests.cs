using System.Runtime.InteropServices;
using AltPane.Core.Windows;
using Xunit;

namespace AltPane.Tests;

public class VirtualDesktopProbeTests
{
    [Fact]
    public void Failed_activation_retries_on_demand_and_reuses_a_working_manager()
    {
        long now = 0;
        var attempts = 0;
        var probe = new VirtualDesktopProbe(() =>
        {
            attempts++;
            if (attempts == 1) return null;
            if (attempts == 2) throw new COMException();
            return hwnd => (0, hwnd == 1);
        }, () => now);

        for (var attempt = 1; attempt <= 2; attempt++)
        {
            Assert.Equal(-1, probe.Read(1));
            now += VirtualDesktopProbe.RetryDelayMs - 1;
            for (var i = 1; i <= 500; i++) Assert.Equal(-1, probe.Read(i));
            Assert.Equal(attempt, attempts);
            now++;
        }
        Assert.Equal(1, probe.Read(1));
        Assert.Equal(0, probe.Read(2));
        Assert.Equal(3, attempts);
    }

    [Theory]
    [InlineData(unchecked((int)0x80010108), false)] // RPC_E_DISCONNECTED
    [InlineData(unchecked((int)0x800706BA), true)]  // RPC_S_SERVER_UNAVAILABLE
    [InlineData(unchecked((int)0x80010007), false)] // RPC_E_SERVER_DIED
    public void Explorer_restart_drops_the_disconnected_manager_and_backs_off_from_call_end(int error, bool throws)
    {
        long now = 0;
        var attempts = 0;
        var calls = 0;
        var probe = new VirtualDesktopProbe(() =>
        {
            if (++attempts > 1) return _ => (0, false);
            return _ =>
            {
                if (++calls == 1) return (0, true);
                now += 5000;
                if (throws) throw new COMException("Disconnected", error);
                return (error, false);
            };
        }, () => now);

        Assert.Equal(1, probe.Read(1));
        Assert.Equal(-1, probe.Read(2));
        Assert.Equal(-1, probe.Read(3));
        Assert.Equal(2, calls);
        Assert.Equal(1, attempts);
        now += VirtualDesktopProbe.RetryDelayMs;
        Assert.Equal(0, probe.Read(4));
        Assert.Equal(2, attempts);
    }

    [Fact]
    public void A_per_window_failure_does_not_disable_checks_for_the_rest_of_the_scan()
    {
        var attempts = 0;
        var probe = new VirtualDesktopProbe(() =>
        {
            attempts++;
            return hwnd => hwnd switch
            {
                1 => (unchecked((int)0x80070578), false), // ERROR_INVALID_WINDOW_HANDLE
                2 => (unchecked((int)0x80070057), false), // E_INVALIDARG
                3 => throw new UnauthorizedAccessException(),
                _ => (0, false)
            };
        }, () => 0);

        Assert.Equal(-1, probe.Read(1));
        Assert.Equal(-1, probe.Read(2));
        Assert.Equal(-1, probe.Read(3));
        Assert.Equal(0, probe.Read(4));
        Assert.Equal(1, attempts);
    }

    [Fact]
    public void A_reentrant_enumeration_does_not_enter_the_same_com_call_twice()
    {
        VirtualDesktopProbe? probe = null;
        var nested = 0;
        probe = new VirtualDesktopProbe(() => hwnd =>
        {
            if (hwnd == 1) nested = probe!.Read(2);
            return (0, true);
        });

        Assert.Equal(1, probe.Read(1));
        Assert.Equal(-1, nested);
        Assert.Equal(1, probe.Read(2));
    }
}
