using Mimir.Api.Services.Calls;

namespace Mimir.Api.Services.Pomodoro;

/// <summary> Turları kimse bakmasa da ilerletir, aramadan sessizce düşenleri ayıklar. </summary>
public class RoomClock(IServiceScopeFactory scopes, GroupCallService calls, ILogger<RoomClock> logger) : BackgroundService
{
    protected override async Task ExecuteAsync(CancellationToken stop)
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
                await calls.SweepAsync(stop);
                using var scope = scopes.CreateScope();
                var rooms = scope.ServiceProvider.GetRequiredService<PomodoroService>();
                foreach (var id in await rooms.DueAsync(stop)) await rooms.TickAsync(id, stop);
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                logger.LogError(ex, "Pomodoro sayacı ilerletilemedi");
            }
        }
    }
}
