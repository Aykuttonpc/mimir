namespace Mimir.Api.Middleware;

/// <summary> İstemcinin bildirdiği platformun ayarlardaki karşılığı; bilinmeyen Android sayılır. </summary>
public static class AppPlatform
{
    public static string ConfigKey(string? platform) => platform?.ToLowerInvariant() switch
    {
        "ios" => "Ios",
        "desktop" => "Desktop",
        _ => "Android",
    };
}
