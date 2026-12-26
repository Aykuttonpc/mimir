using System;
using Microsoft.EntityFrameworkCore.Migrations;
using Npgsql.EntityFrameworkCore.PostgreSQL.Metadata;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddPomodoroRooms : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.AddColumn<bool>(
                name: "IsPomodoro",
                table: "conversations",
                type: "boolean",
                nullable: false,
                defaultValue: false);

            migrationBuilder.AddColumn<bool>(
                name: "CanRunTimer",
                table: "conversation_members",
                type: "boolean",
                nullable: false,
                defaultValue: false);

            migrationBuilder.CreateTable(
                name: "pomodoro_rooms",
                columns: table => new
                {
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    FocusMinutes = table.Column<int>(type: "integer", nullable: false),
                    ShortBreakMinutes = table.Column<int>(type: "integer", nullable: false),
                    LongBreakMinutes = table.Column<int>(type: "integer", nullable: false),
                    RoundsPerSet = table.Column<int>(type: "integer", nullable: false),
                    Phase = table.Column<string>(type: "character varying(12)", maxLength: 12, nullable: false),
                    Round = table.Column<int>(type: "integer", nullable: false),
                    PhaseStartedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    PhaseEndsAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: true),
                    PausedSecondsLeft = table.Column<int>(type: "integer", nullable: true),
                    WeeklyGoalMinutes = table.Column<int>(type: "integer", nullable: false),
                    PlanAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: true),
                    PlanRounds = table.Column<int>(type: "integer", nullable: false),
                    StopAfterRound = table.Column<int>(type: "integer", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_rooms", x => x.ConversationId);
                    table.ForeignKey(
                        name: "FK_pomodoro_rooms_conversations_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "conversations",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_focus",
                columns: table => new
                {
                    Id = table.Column<long>(type: "bigint", nullable: false)
                        .Annotation("Npgsql:ValueGenerationStrategy", NpgsqlValueGenerationStrategy.IdentityAlwaysColumn),
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    EndedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    Seconds = table.Column<int>(type: "integer", nullable: false),
                    Completed = table.Column<bool>(type: "boolean", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_focus", x => x.Id);
                    table.ForeignKey(
                        name: "FK_pomodoro_focus_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_focus_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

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

            migrationBuilder.CreateTable(
                name: "pomodoro_seats",
                columns: table => new
                {
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    JoinedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    LastSeenAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    CountedFrom = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    Goal = table.Column<string>(type: "character varying(120)", maxLength: 120, nullable: true),
                    GoalDone = table.Column<bool>(type: "boolean", nullable: true)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_seats", x => new { x.ConversationId, x.UserId });
                    table.ForeignKey(
                        name: "FK_pomodoro_seats_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_seats_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_focus_ConversationId_EndedAt",
                table: "pomodoro_focus",
                columns: new[] { "ConversationId", "EndedAt" });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_focus_UserId",
                table: "pomodoro_focus",
                column: "UserId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_plan_votes_UserId",
                table: "pomodoro_plan_votes",
                column: "UserId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_rooms_PhaseEndsAt",
                table: "pomodoro_rooms",
                column: "PhaseEndsAt");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_seats_UserId",
                table: "pomodoro_seats",
                column: "UserId");
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "pomodoro_focus");

            migrationBuilder.DropTable(
                name: "pomodoro_plan_votes");

            migrationBuilder.DropTable(
                name: "pomodoro_seats");

            migrationBuilder.DropTable(
                name: "pomodoro_rooms");

            migrationBuilder.DropColumn(
                name: "IsPomodoro",
                table: "conversations");

            migrationBuilder.DropColumn(
                name: "CanRunTimer",
                table: "conversation_members");
        }
    }
}
