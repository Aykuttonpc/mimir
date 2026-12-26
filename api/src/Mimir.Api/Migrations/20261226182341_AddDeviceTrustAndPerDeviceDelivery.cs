using System;
using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddDeviceTrustAndPerDeviceDelivery : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropIndex(
                name: "IX_message_deliveries_MessageId_UserId",
                table: "message_deliveries");

            migrationBuilder.AddColumn<Guid>(
                name: "DeviceId",
                table: "message_deliveries",
                type: "uuid",
                nullable: true);

            migrationBuilder.AddColumn<string>(
                name: "ApprovalSignature",
                table: "crypto_devices",
                type: "character varying(88)",
                maxLength: 88,
                nullable: true);

            migrationBuilder.AddColumn<string>(
                name: "ApprovedByEd25519",
                table: "crypto_devices",
                type: "character varying(44)",
                maxLength: 44,
                nullable: true);

            migrationBuilder.AddColumn<string>(
                name: "Signature",
                table: "crypto_devices",
                type: "character varying(88)",
                maxLength: 88,
                nullable: true);

            migrationBuilder.CreateIndex(
                name: "IX_message_deliveries_DeviceId",
                table: "message_deliveries",
                column: "DeviceId");

            migrationBuilder.CreateIndex(
                name: "IX_message_deliveries_MessageId_UserId_DeviceId",
                table: "message_deliveries",
                columns: new[] { "MessageId", "UserId", "DeviceId" },
                unique: true)
                .Annotation("Npgsql:NullsDistinct", false);

            migrationBuilder.AddForeignKey(
                name: "FK_message_deliveries_crypto_devices_DeviceId",
                table: "message_deliveries",
                column: "DeviceId",
                principalTable: "crypto_devices",
                principalColumn: "Id",
                onDelete: ReferentialAction.Cascade);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropForeignKey(
                name: "FK_message_deliveries_crypto_devices_DeviceId",
                table: "message_deliveries");

            migrationBuilder.DropIndex(
                name: "IX_message_deliveries_DeviceId",
                table: "message_deliveries");

            migrationBuilder.DropIndex(
                name: "IX_message_deliveries_MessageId_UserId_DeviceId",
                table: "message_deliveries");

            migrationBuilder.DropColumn(
                name: "DeviceId",
                table: "message_deliveries");

            migrationBuilder.DropColumn(
                name: "ApprovalSignature",
                table: "crypto_devices");

            migrationBuilder.DropColumn(
                name: "ApprovedByEd25519",
                table: "crypto_devices");

            migrationBuilder.DropColumn(
                name: "Signature",
                table: "crypto_devices");

            migrationBuilder.CreateIndex(
                name: "IX_message_deliveries_MessageId_UserId",
                table: "message_deliveries",
                columns: new[] { "MessageId", "UserId" },
                unique: true);
        }
    }
}
