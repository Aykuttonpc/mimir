using System;
using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddPomodoroLessons : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.AddColumn<Guid>(
                name: "LessonId",
                table: "pomodoro_seats",
                type: "uuid",
                nullable: true);

            migrationBuilder.AddColumn<Guid>(
                name: "TaskId",
                table: "pomodoro_seats",
                type: "uuid",
                nullable: true);

            migrationBuilder.AddColumn<Guid>(
                name: "LessonId",
                table: "pomodoro_focus",
                type: "uuid",
                nullable: true);

            migrationBuilder.CreateTable(
                name: "pomodoro_lessons",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    Name = table.Column<string>(type: "character varying(60)", maxLength: 60, nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_lessons", x => x.Id);
                    table.ForeignKey(
                        name: "FK_pomodoro_lessons_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_lesson_days",
                columns: table => new
                {
                    LessonId = table.Column<Guid>(type: "uuid", nullable: false),
                    Day = table.Column<DateOnly>(type: "date", nullable: false),
                    Seconds = table.Column<int>(type: "integer", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_lesson_days", x => new { x.LessonId, x.Day });
                    table.ForeignKey(
                        name: "FK_pomodoro_lesson_days_pomodoro_lessons_LessonId",
                        column: x => x.LessonId,
                        principalTable: "pomodoro_lessons",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "pomodoro_tasks",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    LessonId = table.Column<Guid>(type: "uuid", nullable: true),
                    Text = table.Column<string>(type: "character varying(120)", maxLength: 120, nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false),
                    DoneAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: true)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_pomodoro_tasks", x => x.Id);
                    table.ForeignKey(
                        name: "FK_pomodoro_tasks_pomodoro_lessons_LessonId",
                        column: x => x.LessonId,
                        principalTable: "pomodoro_lessons",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_pomodoro_tasks_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_seats_LessonId",
                table: "pomodoro_seats",
                column: "LessonId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_seats_TaskId",
                table: "pomodoro_seats",
                column: "TaskId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_focus_LessonId",
                table: "pomodoro_focus",
                column: "LessonId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_lessons_UserId",
                table: "pomodoro_lessons",
                column: "UserId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_tasks_LessonId",
                table: "pomodoro_tasks",
                column: "LessonId");

            migrationBuilder.CreateIndex(
                name: "IX_pomodoro_tasks_UserId",
                table: "pomodoro_tasks",
                column: "UserId");

            migrationBuilder.AddForeignKey(
                name: "FK_pomodoro_focus_pomodoro_lessons_LessonId",
                table: "pomodoro_focus",
                column: "LessonId",
                principalTable: "pomodoro_lessons",
                principalColumn: "Id",
                onDelete: ReferentialAction.SetNull);

            migrationBuilder.AddForeignKey(
                name: "FK_pomodoro_seats_pomodoro_lessons_LessonId",
                table: "pomodoro_seats",
                column: "LessonId",
                principalTable: "pomodoro_lessons",
                principalColumn: "Id",
                onDelete: ReferentialAction.SetNull);

            migrationBuilder.AddForeignKey(
                name: "FK_pomodoro_seats_pomodoro_tasks_TaskId",
                table: "pomodoro_seats",
                column: "TaskId",
                principalTable: "pomodoro_tasks",
                principalColumn: "Id",
                onDelete: ReferentialAction.SetNull);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropForeignKey(
                name: "FK_pomodoro_focus_pomodoro_lessons_LessonId",
                table: "pomodoro_focus");

            migrationBuilder.DropForeignKey(
                name: "FK_pomodoro_seats_pomodoro_lessons_LessonId",
                table: "pomodoro_seats");

            migrationBuilder.DropForeignKey(
                name: "FK_pomodoro_seats_pomodoro_tasks_TaskId",
                table: "pomodoro_seats");

            migrationBuilder.DropTable(
                name: "pomodoro_lesson_days");

            migrationBuilder.DropTable(
                name: "pomodoro_tasks");

            migrationBuilder.DropTable(
                name: "pomodoro_lessons");

            migrationBuilder.DropIndex(
                name: "IX_pomodoro_seats_LessonId",
                table: "pomodoro_seats");

            migrationBuilder.DropIndex(
                name: "IX_pomodoro_seats_TaskId",
                table: "pomodoro_seats");

            migrationBuilder.DropIndex(
                name: "IX_pomodoro_focus_LessonId",
                table: "pomodoro_focus");

            migrationBuilder.DropColumn(
                name: "LessonId",
                table: "pomodoro_seats");

            migrationBuilder.DropColumn(
                name: "TaskId",
                table: "pomodoro_seats");

            migrationBuilder.DropColumn(
                name: "LessonId",
                table: "pomodoro_focus");
        }
    }
}
