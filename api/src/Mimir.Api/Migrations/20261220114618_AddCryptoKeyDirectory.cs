using System;
using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddCryptoKeyDirectory : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.CreateTable(
                name: "crypto_devices",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    UserId = table.Column<Guid>(type: "uuid", nullable: false),
                    Curve25519Key = table.Column<string>(type: "character varying(44)", maxLength: 44, nullable: false),
                    Ed25519Key = table.Column<string>(type: "character varying(44)", maxLength: 44, nullable: false),
                    Label = table.Column<string>(type: "character varying(60)", maxLength: 60, nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()"),
                    LastSeenAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_crypto_devices", x => x.Id);
                    table.ForeignKey(
                        name: "FK_crypto_devices_users_UserId",
                        column: x => x.UserId,
                        principalTable: "users",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateTable(
                name: "one_time_keys",
                columns: table => new
                {
                    Id = table.Column<Guid>(type: "uuid", nullable: false),
                    DeviceId = table.Column<Guid>(type: "uuid", nullable: false),
                    KeyId = table.Column<string>(type: "character varying(32)", maxLength: 32, nullable: false),
                    Key = table.Column<string>(type: "character varying(44)", maxLength: 44, nullable: false),
                    Signature = table.Column<string>(type: "character varying(88)", maxLength: 88, nullable: false),
                    CreatedAt = table.Column<DateTime>(type: "timestamp with time zone", nullable: false, defaultValueSql: "now()")
                },
                constraints: table =>
                {
                    table.PrimaryKey("PK_one_time_keys", x => x.Id);
                    table.ForeignKey(
                        name: "FK_one_time_keys_crypto_devices_DeviceId",
                        column: x => x.DeviceId,
                        principalTable: "crypto_devices",
                        principalColumn: "Id",
                        onDelete: ReferentialAction.Cascade);
                });

            migrationBuilder.CreateIndex(
                name: "IX_crypto_devices_Curve25519Key",
                table: "crypto_devices",
                column: "Curve25519Key",
                unique: true);

            migrationBuilder.CreateIndex(
                name: "IX_crypto_devices_UserId",
                table: "crypto_devices",
                column: "UserId");

            migrationBuilder.CreateIndex(
                name: "IX_one_time_keys_DeviceId_CreatedAt",
                table: "one_time_keys",
                columns: new[] { "DeviceId", "CreatedAt" });

            migrationBuilder.CreateIndex(
                name: "IX_one_time_keys_DeviceId_KeyId",
                table: "one_time_keys",
                columns: new[] { "DeviceId", "KeyId" },
                unique: true);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropTable(
                name: "one_time_keys");

            migrationBuilder.DropTable(
                name: "crypto_devices");
        }
    }
}
