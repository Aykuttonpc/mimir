using System;
using Microsoft.EntityFrameworkCore.Migrations;
using Npgsql.EntityFrameworkCore.PostgreSQL.Metadata;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddEncryptedGroups : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.CreateTable(
                name: "mls_groups",
                columns: table => new
                {
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    Generation = table.Column<int>(type: "integer", nullable: false),
                    Epoch = table.Column<long>(type: "bigint", nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_mls_groups", x => x.ConversationId);
                    table.ForeignKey(
                        name: "FK_mls_groups_conversations_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "conversations",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "mls_key_packages",
                columns: table => new
                {
                    Seq = table.Column<long>(type: "bigint", nullable: false)
                        .Annotation("Npgsql:ValueGenerationStrategy", NpgsqlValueGenerationStrategy.IdentityAlwaysColumn),
                    DeviceId = table.Column<Guid>(type: "uuid", nullable: false),
                    PackageId = table.Column<string>(type: "character varying(100)", maxLength: 100, nullable: false),
                    Content = table.Column<string>(type: "text", nullable: false),
                    LastResort = table.Column<bool>(type: "boolean", nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_mls_key_packages", x => x.Seq);
                    table.ForeignKey(
                        name: "FK_mls_key_packages_crypto_devices_DeviceId",
                        column: x => x.DeviceId,
                        principalTable: "crypto_devices",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "mls_commits",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    Generation = table.Column<int>(type: "integer", nullable: false),
                    Epoch = table.Column<long>(type: "bigint", nullable: false),
                    SenderId = table.Column<Guid>(type: "uuid", nullable: false),
                    SenderCurve25519 = table.Column<string>(type: "character varying(44)", maxLength: 44, nullable: false),
                    Content = table.Column<string>(type: "text", nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_mls_commits", x => x.Id);
                    table.ForeignKey(
                        name: "FK_mls_commits_mls_groups_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "mls_groups",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "mls_members",
                columns: table => new
                {
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    Curve25519Key = table.Column<string>(type: "character varying(44)", maxLength: 44, nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    DeviceId = table.Column<Guid>(type: "uuid", nullable: true),
                    AckedEpoch = table.Column<long>(type: "bigint", nullable: false),
                    Rejoining = table.Column<bool>(type: "boolean", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_mls_members", x => new { x.ConversationId, x.Curve25519Key });
                    table.ForeignKey(
                        name: "FK_mls_members_crypto_devices_DeviceId",
                        column: x => x.DeviceId,
                        principalTable: "crypto_devices",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.SetNull);
                    table.ForeignKey(
                        name: "FK_mls_members_mls_groups_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "mls_groups",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "mls_welcomes",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    ConversationId = table.Column<Guid>(type: "uuid", nullable: false),
                    Generation = table.Column<int>(type: "integer", nullable: false),
                    Epoch = table.Column<long>(type: "bigint", nullable: false),
                    Content = table.Column<string>(type: "text", nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_mls_welcomes", x => x.Id);
                    table.ForeignKey(
                        name: "FK_mls_welcomes_mls_groups_ConversationId",
                        column: x => x.ConversationId,
                        principalTable: "mls_groups",
                        principalColumn: "ConversationId",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "mls_welcome_targets",
                columns: table => new
                {
                    WelcomeId = table.Column<Guid>(type: "uuid", nullable: false),
                    DeviceId = table.Column<Guid>(type: "uuid", nullable: false)
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_mls_welcome_targets", x => new { x.WelcomeId, x.DeviceId });
                    table.ForeignKey(
                        name: "FK_mls_welcome_targets_crypto_devices_DeviceId",
                        column: x => x.DeviceId,
                        principalTable: "crypto_devices",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                    table.ForeignKey(
                        name: "FK_mls_welcome_targets_mls_welcomes_WelcomeId",
                        column: x => x.WelcomeId,
                        principalTable: "mls_welcomes",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_mls_commits_ConversationId_Generation_Epoch",
                table: "mls_commits",
                columns: new[] { "ConversationId", "Generation", "Epoch" },
                unique: true);

            migrationBuilder.CreateIndex(
                name: "IX_mls_commits_CreatedAt",
                table: "mls_commits",
                column: "CreatedAt");

            migrationBuilder.CreateIndex(
                name: "IX_mls_key_packages_DeviceId_PackageId",
                table: "mls_key_packages",
                columns: new[] { "DeviceId", "PackageId" },
                unique: true);

            migrationBuilder.CreateIndex(
                name: "IX_mls_members_DeviceId",
                table: "mls_members",
                column: "DeviceId");

            migrationBuilder.CreateIndex(
                name: "IX_mls_welcome_targets_DeviceId",
                table: "mls_welcome_targets",
                column: "DeviceId");

            migrationBuilder.CreateIndex(
                name: "IX_mls_welcomes_ConversationId",
                table: "mls_welcomes",
                column: "ConversationId");
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "mls_commits");

            migrationBuilder.DropTable(
                name: "mls_key_packages");

            migrationBuilder.DropTable(
                name: "mls_members");

            migrationBuilder.DropTable(
                name: "mls_welcome_targets");

            migrationBuilder.DropTable(
                name: "mls_welcomes");

            migrationBuilder.DropTable(
                name: "mls_groups");
        }
    }
}
