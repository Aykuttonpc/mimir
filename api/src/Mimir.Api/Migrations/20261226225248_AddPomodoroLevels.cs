using System;
using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddPomodoroLevels : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.CreateTable(
                name: "pomodoro_days",
                columns: table => new
                {
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    Day = table.Column<DateOnly>(type: "date", nullable: false),
                    Seconds = table.Column<int>(type: "integer", nullable: false),
                    GoalMinutes = table.Column<int>(type: "integer", nullable: false),
                    GoalMet = table.Column<bool>(type: "boolean", nullable: false),
                    Bonus = table.Column<int>(type: "integer", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_days", x => new { x.UserId, x.Day });
                    table.ForeignKey(
                        name: "FK_pomodoro_days_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_levels",
                columns: table => new
                {
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    Points = table.Column<int>(type: "integer", nullable: false),
                    TotalSeconds = table.Column<int>(type: "integer", nullable: false),
                    BestDaySeconds = table.Column<int>(type: "integer", nullable: false),
                    GoalDays = table.Column<int>(type: "integer", nullable: false),
                    Streak = table.Column<int>(type: "integer", nullable: false),
                    BestStreak = table.Column<int>(type: "integer", nullable: false),
                    StreakEnd = table.Column<DateOnly>(type: "date", nullable: true),
                    GoalMinutes = table.Column<int>(type: "integer", nullable: false),
                    GoalFrom = table.Column<DateOnly>(type: "date", nullable: false),
                    PreviousGoalMinutes = table.Column<int>(type: "integer", nullable: false),
                    WeekBonusOn = table.Column<DateOnly>(type: "date", nullable: true),
                    WeekBonuses = table.Column<int>(type: "integer", nullable: false),
                    CountedId = table.Column<long>(type: "bigint", nullable: false),
                    CountedUntil = table.Column<DateTime>(type: "timestamp with time zone", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_levels", x => x.UserId);
                    table.ForeignKey(
                        name: "FK_pomodoro_levels_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_weeks",
                columns: table => new
                {
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    Monday = table.Column<DateOnly>(type: "date", nullable: false),
                    GoalMinutes = table.Column<int>(type: "integer", nullable: false),
                    Met = table.Column<bool>(type: "boolean", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_weeks", x => new { x.ConversationId, x.Monday });
                    table.ForeignKey(
                        name: "FK_pomodoro_weeks_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                });
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "pomodoro_days");

            migrationBuilder.DropTable(
                name: "pomodoro_levels");

            migrationBuilder.DropTable(
                name: "pomodoro_weeks");
        }
    }
}
