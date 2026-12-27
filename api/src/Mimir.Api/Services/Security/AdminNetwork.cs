using System.Net;
using Microsoft.AspNetCore.Authorization;

namespace Mimir.Api.Services.Security;

/// <summary> Yönetici hesabının kullanılabildiği ağlar (ADR-033). Liste boşsa kısıtlama yoktur. </summary>
public sealed class AdminNetwork : IAuthorizationHandler
{
    private readonly IPNetwork[] _allowed;
    private readonly IHttpContextAccessor _http;

    public AdminNetwork(IConfiguration config, IHttpContextAccessor http)
    {
        // Yazım hatası kilidi sessizce açmasın: çözülemeyen değer açılışı durdurur.
        _allowed = (config["Admin:Networks"] ?? "")
            .Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
            .Select(IPNetwork.Parse).ToArray();
        _http = http;
    }

    public bool Allows(IPAddress? address)
    {
        if (_allowed.Length == 0) return true;
        if (address is null) return false;
        if (address.IsIPv4MappedToIPv6) address = address.MapToIPv4();
        return _allowed.Any(n => n.Contains(address));
    }

    public Task HandleAsync(AuthorizationHandlerContext context)
    {
        foreach (var need in context.PendingRequirements.OfType<AdminNetworkRequirement>().ToList())
            if (Allows(_http.HttpContext?.Connection.RemoteIpAddress)) context.Succeed(need);
        return Task.CompletedTask;
    }
}

public sealed class AdminNetworkRequirement : IAuthorizationRequirement;
