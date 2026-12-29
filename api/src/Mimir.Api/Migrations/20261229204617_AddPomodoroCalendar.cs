using System;
using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddPomodoroCalendar : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.CreateTable(
                name: "pomodoro_sessions",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    StartsAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    EndsAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    Reminded = table.Column<bool>(type: "boolean", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_sessions", x => x.Id);
                    table.ForeignKey(
                        name: "FK_pomodoro_sessions_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_session_votes",
                columns: table => new
                {
                    SessionId = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_session_votes", x => new { x.SessionId, x.UserId });
                    table.ForeignKey(
                        name: "FK_pomodoro_session_votes_pomodoro_sessions_SessionId",
                        column: x => x.SessionId,
                        principalTable: "pomodoro_sessions",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_session_votes_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_session_votes_UserId",
                table: "pomodoro_session_votes",
                column: "UserId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_sessions_ConversationId_StartsAt",
                table: "pomodoro_sessions",
                columns: new[] { "ConversationId", "StartsAt" });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_sessions_StartsAt",
                table: "pomodoro_sessions",
                column: "StartsAt",
                filter: "NOT \"Reminded\"");

            // Konmuş plan kaybolmasın: bitişi eski tur sayısından hesaplanır.
            migrationBuilder.Sql("""
                INSERT INTO pomodoro_sessions ("Id", "ConversationId", "StartsAt", "EndsAt", "Reminded")
                SELECT gen_random_uuid(), "ConversationId", "PlanAt",
                       "PlanAt" + make_interval(mins => GREATEST("PlanRounds", 1) * ("FocusMinutes" + "ShortBreakMinutes")), false
                FROM pomodoro_rooms WHERE "PlanAt" IS NOT NULL;
                INSERT INTO pomodoro_session_votes ("SessionId", "UserId")
                SELECT s."Id", v."UserId" FROM pomodoro_plan_votes v JOIN pomodoro_sessions s ON s."ConversationId" = v."ConversationId";
                UPDATE pomodoro_rooms SET "Phase" = 'ShortBreak' WHERE "Phase" = 'LongBreak';
                """);

            migrationBuilder.DropTable(
                name: "pomodoro_plan_votes");

            migrationBuilder.DropColumn(
                name: "LongBreakMinutes",
                table: "pomodoro_rooms");

            migrationBuilder.DropColumn(
                name: "PlanAt",
                table: "pomodoro_rooms");

            migrationBuilder.DropColumn(
                name: "PlanRounds",
                table: "pomodoro_rooms");

            migrationBuilder.DropColumn(
                name: "Round",
                table: "pomodoro_rooms");

            migrationBuilder.DropColumn(
                name: "RoundsPerSet",
                table: "pomodoro_rooms");

            migrationBuilder.DropColumn(
                name: "StopAfterRound",
                table: "pomodoro_rooms");
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "pomodoro_session_votes");

            migrationBuilder.DropTable(
                name: "pomodoro_sessions");

            migrationBuilder.AddColumn<int>(
                name: "LongBreakMinutes",
                table: "pomodoro_rooms",
                type: "integer",
                nullable: false,
                defaultValue: 15);

            migrationBuilder.AddColumn<DateTime>(
                name: "PlanAt",
                table: "pomodoro_rooms",
                type: "timestamp with time zone",
                nullable: true);

            migrationBuilder.AddColumn<int>(
                name: "PlanRounds",
                table: "pomodoro_rooms",
                type: "integer",
                nullable: false,
                defaultValue: 0);

            migrationBuilder.AddColumn<int>(
                name: "Round",
                table: "pomodoro_rooms",
                type: "integer",
                nullable: false,
                defaultValue: 0);

            migrationBuilder.AddColumn<int>(
                name: "RoundsPerSet",
                table: "pomodoro_rooms",
                type: "integer",
                nullable: false,
                defaultValue: 4);

            migrationBuilder.AddColumn<int>(
                name: "StopAfterRound",
                table: "pomodoro_rooms",
                type: "integer",
                nullable: false,
                defaultValue: 0);

            migrationBuilder.CreateTable(
                name: "pomodoro_plan_votes",
                columns: table => new
                {
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_plan_votes", x => new { x.ConversationId, x.UserId });
                    table.ForeignKey(
                        name: "FK_pomodoro_plan_votes_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_plan_votes_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_plan_votes_UserId",
                table: "pomodoro_plan_votes",
                column: "UserId");
        }
    }
}
