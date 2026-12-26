using System.Net;
using System.Net.Sockets;

namespace Mimir.Api.Tests;

/// <summary> Sunucu ile veritabanı ya da Redis arasına girer; yanıtları geciktirir ya da hiç geçirmez. </summary>
public sealed class SlowLink : IDisposable
{
    private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
    private readonly CancellationTokenSource _stop = new();
    private readonly int _target;

    public int Port { get; }
    public TimeSpan Delay { get; set; }
    /// <summary> Gecikmeye eklenen rastgele pay; istekler birbirini geçebilsin. </summary>
    public TimeSpan Jitter { get; set; }
    public bool Blocked { get; set; }

    public SlowLink(int target)
    {
        _target = target;
        _listener.Start();
        Port = ((IPEndPoint)_listener.LocalEndpoint).Port;
        _ = AcceptAsync();
    }

    public void Reset() => (Delay, Jitter, Blocked) = (TimeSpan.Zero, TimeSpan.Zero, false);

    private async Task AcceptAsync()
    {
        while (!_stop.IsCancellationRequested)
        {
            TcpClient near;
            try { near = await _listener.AcceptTcpClientAsync(_stop.Token); }
            catch (Exception e) when (e is OperationCanceledException or SocketException or ObjectDisposedException) { return; }
            _ = ServeAsync(near);
        }
    }

    private async Task ServeAsync(TcpClient near)
    {
        using var _ = near;
        using var far = new TcpClient();
        try
        {
            await far.ConnectAsync(IPAddress.Loopback, _target, _stop.Token);
            near.NoDelay = far.NoDelay = true;
            await Task.WhenAny(CopyAsync(near, far, slow: false), CopyAsync(far, near, slow: true));
        }
        catch (Exception e) when (e is IOException or SocketException or OperationCanceledException) { }
    }

    private async Task CopyAsync(TcpClient from, TcpClient to, bool slow)
    {
        var buffer = new byte[64 * 1024];
        try
        {
            while (await from.GetStream().ReadAsync(buffer, _stop.Token) is var n and > 0)
            {
                if (slow)
                {
                    var wait = Delay + Jitter * Random.Shared.NextDouble();
                    if (wait > TimeSpan.Zero) await Task.Delay(wait, _stop.Token);
                    while (Blocked) await Task.Delay(20, _stop.Token);
                }
                await to.GetStream().WriteAsync(buffer.AsMemory(0, n), _stop.Token);
            }
        }
        catch (Exception e) when (e is IOException or SocketException or OperationCanceledException or ObjectDisposedException or InvalidOperationException) { }
    }

    public void Dispose()
    {
        _stop.Cancel();
        _listener.Dispose();
    }
}
