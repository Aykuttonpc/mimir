using System.Reflection;
using Mimir.Api.LevelTests;

// Kullanım: dotnet run [-- ad parçası ...]. Postgres 5433 ve Redis 6380 ister, veritabanını kendisi kurup siler.
var server = new TestServer();
await server.CreateDatabaseAsync();
var failed = 0;
try
{
    await server.StartAsync();
    var tests = new[] { typeof(LevelTests), typeof(AccountTests), typeof(PushTests), typeof(AvatarTests) }
        .SelectMany(t => t.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly))
        .Where(m => m.ReturnType == typeof(Task) && (args.Length == 0 || args.Any(a => m.Name.Contains(a, StringComparison.OrdinalIgnoreCase))));
    foreach (var test in tests)
    {
        string? error = null;
        try { await (Task)test.Invoke(Activator.CreateInstance(test.DeclaringType!, server), null)!; }
        catch (Exception e) { error = e is CheckFailed ? e.Message : e.ToString(); }
        if (error is not null) failed++;
        Console.WriteLine($"{(error is null ? "GEÇTİ" : "KALDI")} {test.Name}{(error is null ? "" : "\n      " + error)}");
    }
    Console.WriteLine(failed == 0 ? "Hepsi geçti." : $"{failed} sınama kaldı.");
}
finally
{
    await server.StopAsync();
    await server.DropDatabaseAsync();
}
return failed == 0 ? 0 : 1;
