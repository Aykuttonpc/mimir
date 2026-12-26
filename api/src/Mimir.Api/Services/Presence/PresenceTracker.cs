namespace Mimir.Api.Services.Presence;

/// <summary>
/// In-memory online users tracker. SignalR Hub OnConnected/OnDisconnected'tan
/// çağrılır. Tek-instance MVP'de yeterli; multi-replica olunca Redis-distributed'a taşınır.
///
/// Connection count: aynı kullanıcının çoklu cihazı/tab'ı varsa, hepsi disconnect olunca offline sayılır.
/// Sayma ve silme tek kilittedir: yeniden bağlananın kaydı, kapanan eski bağlantıyla birlikte silinmesin.
/// </summary>
public class PresenceTracker
{
    private readonly Dictionary<Guid, int> _connections = [];

    /// <summary> Yeni connection — userId zaten varsa count++. Returns true if user transitioned offline→online. </summary>
    public bool TrackConnect(Guid userId)
    {
        lock (_connections)
        {
            var count = _connections.GetValueOrDefault(userId) + 1;
            _connections[userId] = count;
            return count == 1;
        }
    }

    /// <summary> Connection kapandı — count-- (0 olunca remove). Returns true if user transitioned online→offline. </summary>
    public bool TrackDisconnect(Guid userId)
    {
        lock (_connections)
        {
            if (!_connections.TryGetValue(userId, out var count)) return false;
            if (count > 1)
            {
                _connections[userId] = count - 1;
                return false;
            }
            return _connections.Remove(userId);
        }
    }

    public bool IsOnline(Guid userId)
    {
        lock (_connections) return _connections.ContainsKey(userId);
    }

    public IReadOnlyCollection<Guid> OnlineUserIds
    {
        get { lock (_connections) return [.. _connections.Keys]; }
    }

    /// <summary> Bulk check — N user için single dictionary lookup yerine batch. </summary>
    public Dictionary<Guid, bool> AreOnline(IEnumerable<Guid> userIds)
    {
        lock (_connections) return userIds.ToDictionary(id => id, id => _connections.ContainsKey(id));
    }
}
