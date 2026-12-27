using System.Diagnostics;
using System.Reflection;
using Mimir.Api.Tests;

// Kullanım: dotnet run [-- ad parçası ...] | dotnet run -c Release -- yuk [oda sayısı]
using var server = new TestServer();
await server.CreateDatabaseAsync();
await server.StartAsync();
var failed = 0;
try
{
    if (args is ["yuk", ..])
    {
        await new LoadTest(server).RunAsync(args.Length > 1 ? int.Parse(args[1]) : 40);
        return 0;
    }
    var tests = new[] { typeof(CallTests), typeof(PhotoTests), typeof(AdminTests), typeof(DeviceTests) }
        .SelectMany(t => t.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
        .Where(m => m.ReturnType == typeof(Task) && (args.Length == 0 || args.Any(a => m.Name.Contains(a, StringComparison.OrdinalIgnoreCase))));
    foreach (var test in tests)
    {
        server.Reset();
        // Önceki sınamadan ya da açılıştan kalan ilk bağlantı gecikmesi ölçüme karışmasın.
        (await server.RoomAsync(1)).Dispose();
        var suite = Activator.CreateInstance(test.DeclaringType!, server)!;
        var clock = Stopwatch.StartNew();
        string? error = null;
        try { await (Task)test.Invoke(suite, null)!; }
        catch (Exception e) { error = e is CheckFailed ? e.Message : e.ToString(); }
        if (error is not null) failed++;
        Console.WriteLine($"{(error is null ? "GEÇTİ" : "KALDI")} {test.Name} ({clock.Elapsed.TotalSeconds:0.0} sn){(suite as CallTests)?.Notes}");
        if (error is not null) Console.WriteLine("      " + error);
    }
    Console.WriteLine(failed == 0 ? "Hepsi geçti." : $"{failed} sınama kaldı.");
}
catch (Exception e)
{
    // Zaman aşımının SIGTERM'i de buraya düşer; yakalanmazsa her seferinde çekirdek dökümü bırakır.
    Console.WriteLine("Yarıda kesildi: " + e.GetType().Name + " " + e.Message);
    failed++;
}
finally
{
    server.Reset();
    await server.StopAsync();
    await server.DropDatabaseAsync();
}
return failed == 0 ? 0 : 1;
