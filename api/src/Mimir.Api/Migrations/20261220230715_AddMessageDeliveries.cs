using System;
using Microsoft.EntityFrameworkCore.Migrations;
using Npgsql.EntityFrameworkCore.PostgreSQL.Metadata;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddMessageDeliveries : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.CreateTable(
                name: "message_deliveries",
                columns: table => new
                {
                    Seq = table.Column<long>(type: "bigint", nullable: false)
                        .Annotation("Npgsql:ValueGenerationStrategy", NpgsqlValueGenerationStrategy.IdentityAlwaysColumn),
                    MessageId = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    QueuedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_message_deliveries", x => x.Seq);
                    table.ForeignKey(
                        name: "FK_message_deliveries_messages_MessageId",
                        column: x => x.MessageId,
                        principalTable: "messages",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_message_deliveries_MessageId_UserId",
                table: "message_deliveries",
                columns: new[] { "MessageId", "UserId" },
                unique: true);

            migrationBuilder.CreateIndex(
                name: "IX_message_deliveries_QueuedAt",
                table: "message_deliveries",
                column: "QueuedAt");

            migrationBuilder.CreateIndex(
                name: "IX_message_deliveries_UserId_Seq",
                table: "message_deliveries",
                columns: new[] { "UserId", "Seq" });

            // Eski mesajlar da kuyruğa girer: güncellenen telefonlar geçmişi indirip sunucudan siler.
            migrationBuilder.Sql("""
                DELETE FROM messages WHERE "DeletedAt" IS NOT NULL;
                INSERT INTO message_deliveries ("MessageId", "UserId")
                SELECT m."Id", cm."UserId"
                FROM messages m
                JOIN conversation_members cm ON cm."ConversationId" = m."ConversationId"
                WHERE cm."LeftAt" IS NULL
                ORDER BY m."CreatedAt";
                """);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "message_deliveries");
        }
    }
}
