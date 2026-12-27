using System;
using Microsoft.EntityFrameworkCore.Migrations;
using Npgsql.EntityFrameworkCore.PostgreSQL.Metadata;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddPomodoroBoard : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.AddColumn<Guid>(
                name: "CardId",
                table: "pomodoro_seats",
                type: "uuid",
                nullable: true);

            migrationBuilder.AddColumn<bool>(
                name: "NoGoal",
                table: "pomodoro_seats",
                type: "boolean",
                nullable: false,
                defaultValue: false);

            migrationBuilder.AddColumn<int>(
                name: "Cards",
                table: "pomodoro_days",
                type: "integer",
                nullable: false,
                defaultValue: 0);

            migrationBuilder.CreateTable(
                name: "pomodoro_cards",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    CreatedById = table.Column<Guid>(type: "uuid", nullable: true),
                    AssigneeId = table.Column<Guid>(type: "uuid", nullable: true),
                    Title = table.Column<string>(type: "character varying(120)", maxLength: 120, nullable: false),
                    Note = table.Column<string>(type: "character varying(1000)", maxLength: 1000, nullable: true),
                    State = table.Column<string>(type: "character varying(8)", maxLength: 8, nullable: false),
                    Priority = table.Column<int>(type: "integer", nullable: false),
                    DueOn = table.Column<DateOnly>(type: "date", nullable: true),
                    RemindAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: true),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    DoneAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: true),
                    FocusSeconds = table.Column<int>(type: "integer", nullable: false),
                    Rewarded = table.Column<bool>(type: "boolean", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_cards", x => x.Id);
                    table.ForeignKey(
                        name: "FK_pomodoro_cards_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_cards_users_AssigneeId",
                        column: x => x.AssigneeId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.SetNull);
                    table.ForeignKey(
                        name: "FK_pomodoro_cards_users_CreatedById",
                        column: x => x.CreatedById,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.SetNull);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_visits",
                columns: table => new
                {
                    Id = table.Column<long>(type: "bigint", nullable: false)
                        .Annotation("Npgsql:ValueGenerationStrategy", NpgsqlValueGenerationStrategy.IdentityAlwaysColumn),
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    JoinedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    LeftAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_visits", x => x.Id);
                    table.ForeignKey(
                        name: "FK_pomodoro_visits_pomodoro_rooms_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "pomodoro_rooms",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_visits_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_seats_CardId",
                table: "pomodoro_seats",
                column: "CardId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_cards_AssigneeId",
                table: "pomodoro_cards",
                column: "AssigneeId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_cards_ConversationId_State",
                table: "pomodoro_cards",
                columns: new[] { "ConversationId", "State" });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_cards_CreatedById",
                table: "pomodoro_cards",
                column: "CreatedById");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_cards_RemindAt",
                table: "pomodoro_cards",
                column: "RemindAt");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_visits_ConversationId_LeftAt",
                table: "pomodoro_visits",
                columns: new[] { "ConversationId", "LeftAt" });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_visits_UserId",
                table: "pomodoro_visits",
                column: "UserId");

            migrationBuilder.AddForeignKey(
                name: "FK_pomodoro_seats_pomodoro_cards_CardId",
                table: "pomodoro_seats",
                column: "CardId",
                principalTable: "pomodoro_cards",
                principalColumn: "Id",
                onDelete: ReferentialAction.SetNull);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropForeignKey(
                name: "FK_pomodoro_seats_pomodoro_cards_CardId",
                table: "pomodoro_seats");

            migrationBuilder.DropTable(
                name: "pomodoro_cards");

            migrationBuilder.DropTable(
                name: "pomodoro_visits");

            migrationBuilder.DropIndex(
                name: "IX_pomodoro_seats_CardId",
                table: "pomodoro_seats");

            migrationBuilder.DropColumn(
                name: "CardId",
                table: "pomodoro_seats");

            migrationBuilder.DropColumn(
                name: "NoGoal",
                table: "pomodoro_seats");

            migrationBuilder.DropColumn(
                name: "Cards",
                table: "pomodoro_days");
        }
    }
}
