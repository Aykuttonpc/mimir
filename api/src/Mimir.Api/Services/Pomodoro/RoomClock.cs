using Mimir.Api.Services.Calls;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Turları kimse bakmasa da ilerletir, aramadan sessizce düşenleri ayıklar. </summary>
public class RoomClock(IServiceScopeFactory scopes, GroupCallService calls, ILogger<RoomClock> logger) : BackgroundService
{
    // Ayrı döngüler: yavaş veritabanı ya da bildirim, düşenin kamera ve ekran yerini tutmasın.
    protected override Task ExecuteAsync(CancellationToken stop) => Task.WhenAll(
        EverySecondAsync(() => { calls.Sweep(); return Task.CompletedTask; }, stop),
        EverySecondAsync(() => AdvanceAsync(stop), stop));

    private async Task AdvanceAsync(CancellationToken stop)
    {
        using var scope = scopes.CreateScope();
        var rooms = scope.ServiceProvider.GetRequiredService<PomodoroService>();
        foreach (var id in await rooms.DueAsync(stop)) await rooms.TickAsync(id, stop);
    }

    private async Task EverySecondAsync(Func<Task> work, CancellationToken stop)
    {
        try
        {
            using var scope = scopes.CreateScope();
            await scope.ServiceProvider.GetRequiredService<PomodoroService>().CatchUpAsync(stop);
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            logger.LogError(ex, "Eski odak kayıtları puana çevrilemedi");
        }

        using var timer = new PeriodicTimer(TimeSpan.FromSeconds(1));
        while (await timer.WaitForNextTickAsync(stop))
        {
            try
            {
                await work();
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                logger.LogError(ex, "Oda saati ilerletilemedi");
            }
        }
    }
}
