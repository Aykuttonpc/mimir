using System.Diagnostics;
using System.Net;
using System.Net.Http.Json;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Mimir.Api.Tests;

public sealed record Event(string Name, JsonNode Body, long At);

/// <summary> Yayındaki istemcinin sunucuyla konuşan yarısı: HTTP istekleri ve JSON SignalR bağlantısı. </summary>
public sealed class Caller : IDisposable
{
    private const char End = '\u001e';
    private readonly HttpClient _http;
    private readonly Uri _hub;
    private readonly string _token;
    private readonly List<Event> _events = [];
    private readonly Dictionary<string, TaskCompletionSource<string?>> _invocations = [];
    private readonly SemaphoreSlim _writing = new(1, 1);
    private ClientWebSocket? _socket;
    private CancellationTokenSource _life = new();
    private int _invocation;

    public Guid Group { get; }
    public Guid Id { get; }
    public string Name { get; }
    public Guid Session { get; set; } = Guid.NewGuid();
    /// <summary> Okumayı bırakır: ağı çekilmiş ama bağlantısı henüz düşmemiş telefon. </summary>
    public bool Stalled { get; set; }
    public Action<Event>? OnEvent { get; set; }

    public Caller(Uri url, Guid group, Guid id, string name, string token)
    {
        (Group, Id, Name, _token) = (group, id, name, token);
        _hub = new Uri(url.ToString().Replace("http", "ws") + "hubs/dm");
        _http = new HttpClient { BaseAddress = url, Timeout = TimeSpan.FromSeconds(60) };
        _http.DefaultRequestHeaders.Authorization = new("Bearer", token);
        _http.DefaultRequestHeaders.Add("X-App-Version", "9.0.0");
    }

    public async Task ConnectAsync()
    {
        _life = new();
        var socket = new ClientWebSocket();
        socket.Options.SetRequestHeader("Authorization", "Bearer " + _token);
        socket.Options.CollectHttpResponseDetails = false;
        // Küçük alım tamponu, okumayan alıcının geri baskısını sunucuya çabuk yansıtır.
        using var handler = new SocketsHttpHandler
        {
            ConnectCallback = async (c, ct) =>
            {
                var s = new Socket(SocketType.Stream, ProtocolType.Tcp) { NoDelay = true, ReceiveBufferSize = 16 * 1024 };
                await s.ConnectAsync(c.DnsEndPoint, ct);
                return new NetworkStream(s, ownsSocket: true);
            },
        };
        await socket.ConnectAsync(_hub, new HttpMessageInvoker(handler, disposeHandler: false), _life.Token);
        _socket = socket;
        await SendAsync("{\"protocol\":\"json\",\"version\":1}");
        _ = ReadAsync(socket, _life.Token);
        _ = PingAsync(_life.Token);
        // Dönen ilk çağrı, sunucunun bağlantıyı kişisel gruba eklediğini de gösterir.
        if (await InvokeAsync("Typing", "yok", false) is { } error) throw new InvalidOperationException(error);
    }

    /// <summary> Bağlantıyı ağ kopmuş gibi, veda etmeden keser. </summary>
    public void Drop()
    {
        _life.Cancel();
        _socket?.Abort();
        _socket = null;
    }

    private async Task SendAsync(string frame)
    {
        await _writing.WaitAsync();
        try { await _socket!.SendAsync(Encoding.UTF8.GetBytes(frame + End), WebSocketMessageType.Text, true, default); }
        finally { _writing.Release(); }
    }

    private async Task PingAsync(CancellationToken ct)
    {
        try
        {
            while (true)
            {
                await Task.Delay(TimeSpan.FromSeconds(10), ct);
                await SendAsync("{\"type\":6}");
            }
        }
        catch (Exception) { }
    }

    private async Task ReadAsync(ClientWebSocket socket, CancellationToken ct)
    {
        var buffer = new byte[16 * 1024];
        using var frame = new MemoryStream();
        try
        {
            while (true)
            {
                while (Stalled) await Task.Delay(20, ct);
                var got = await socket.ReceiveAsync(buffer.AsMemory(), ct);
                if (got.MessageType == WebSocketMessageType.Close) return;
                frame.Write(buffer, 0, got.Count);
                if (!got.EndOfMessage) continue;
                var at = Stopwatch.GetTimestamp();
                var text = Encoding.UTF8.GetString(frame.GetBuffer(), 0, (int)frame.Length);
                frame.SetLength(0);
                foreach (var part in text.Split(End, StringSplitOptions.RemoveEmptyEntries)) Take(JsonNode.Parse(part)!, at);
            }
        }
        catch (Exception e) when (e is OperationCanceledException or WebSocketException or IOException or ObjectDisposedException) { }
        finally
        {
            lock (_invocations)
            {
                foreach (var waiting in _invocations.Values) waiting.TrySetResult("bağlantı kapandı");
                _invocations.Clear();
            }
        }
    }

    private void Take(JsonNode node, long at)
    {
        switch ((int?)node["type"])
        {
            case 1:
                var ev = new Event((string)node["target"]!, node["arguments"]!.AsArray().FirstOrDefault() ?? new JsonObject(), at);
                if (OnEvent is { } sink) sink(ev);
                else lock (_events) _events.Add(ev);
                break;
            case 3:
                lock (_invocations)
                    if (_invocations.Remove((string)node["invocationId"]!, out var done)) done.TrySetResult((string?)node["error"]);
                break;
        }
    }

    /// <summary> Sunucu yöntemi bitince döner; hata metni ya da null. </summary>
    public async Task<string?> InvokeAsync(string method, params object[] args)
    {
        var id = Interlocked.Increment(ref _invocation).ToString();
        var done = new TaskCompletionSource<string?>(TaskCreationOptions.RunContinuationsAsynchronously);
        lock (_invocations) _invocations[id] = done;
        await SendAsync(JsonSerializer.Serialize(new { type = 1, invocationId = id, target = method, arguments = args }));
        return await done.Task.WaitAsync(TimeSpan.FromSeconds(60));
    }

    public List<Event> Events(string name)
    {
        lock (_events) return _events.FindAll(e => e.Name == name);
    }

    public void Forget()
    {
        lock (_events) _events.Clear();
    }

    /// <summary> Olay gelmezse null. </summary>
    public async Task<Event?> WaitAsync(string name, double seconds, Func<JsonNode, bool>? which = null)
    {
        var until = Stopwatch.GetTimestamp() + (long)(seconds * Stopwatch.Frequency);
        while (true)
        {
            if (Events(name).Find(e => which?.Invoke(e.Body) ?? true) is { } hit) return hit;
            if (Stopwatch.GetTimestamp() > until) return null;
            await Task.Delay(5);
        }
    }

    private string Call(Guid session) => $"api/groups/{Group}/call/{session}";

    public Task<Reply> JoinAsync() => SendAsync(HttpMethod.Post, Call(Session));
    public Task<Reply> LeaveAsync(Guid? session = null) => SendAsync(HttpMethod.Delete, Call(session ?? Session));
    public Task<Reply> DeclineAsync() => SendAsync(HttpMethod.Post, $"api/groups/{Group}/call/decline");
    public Task<Reply> UnfriendAsync(Guid friend) => SendAsync(HttpMethod.Delete, $"api/friends/{friend}");
    public async Task<JsonArray> RingingAsync() => (await SendAsync(HttpMethod.Get, "api/call/ringing")).Body!.AsArray();
    public Task<Reply> StateAsync() => SendAsync(HttpMethod.Get, $"api/groups/{Group}/call");
    public Task<Reply> BeatAsync(bool muted = false, bool camera = false, bool screen = false) =>
        SendAsync(HttpMethod.Put, Call(Session), new { muted, camera, screen });
    public Task<Reply> SignalAsync(Guid to, string payload) =>
        SendAsync(HttpMethod.Post, Call(Session) + "/signal", new { toSessionId = to, payload });

    public async Task<Reply> SendAsync(HttpMethod method, string path, object? body = null)
    {
        using var request = new HttpRequestMessage(method, path);
        if (body is not null) request.Content = JsonContent.Create(body);
        var start = Stopwatch.GetTimestamp();
        using var response = await _http.SendAsync(request);
        var text = await response.Content.ReadAsStringAsync();
        return new Reply(response.StatusCode, text.Length > 0 && text[0] is ('{' or '[') ? JsonNode.Parse(text) : null, Stopwatch.GetElapsedTime(start));
    }

    public async Task<Reply> UploadAsync(string path, byte[] data, bool chunked = false)
    {
        using var request = new HttpRequestMessage(HttpMethod.Post, path) { Content = new ByteArrayContent(data) };
        request.Content.Headers.ContentType = new("application/octet-stream");
        if (chunked) request.Headers.TransferEncodingChunked = true;
        // Reddedilen gövde boşuna gönderilmesin; sunucu bağlantıyı yarıda kapatabilir.
        request.Headers.ExpectContinue = true;
        using var response = await _http.SendAsync(request);
        var text = await response.Content.ReadAsStringAsync();
        return new Reply(response.StatusCode, text.StartsWith('{') ? JsonNode.Parse(text) : null, TimeSpan.Zero);
    }

    public async Task<(HttpStatusCode Status, byte[] Data)> DownloadAsync(string path)
    {
        using var response = await _http.GetAsync(path);
        return (response.StatusCode, await response.Content.ReadAsByteArrayAsync());
    }

    public void Dispose()
    {
        Drop();
        _http.Dispose();
    }
}

public sealed record Reply(HttpStatusCode Status, JsonNode? Body, TimeSpan Took)
{
    public bool Ok => (int)Status is >= 200 and < 300;
    public List<JsonNode> People => Body?["participants"]?.AsArray().Select(p => p!).ToList() ?? [];
}
