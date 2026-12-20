using Microsoft.EntityFrameworkCore.Migrations;

#nullable disable

namespace Mimir.Api.Migrations
{
    /// <inheritdoc />
    public partial class AddCryptoFallbackKey : Migration
    {
        /// <inheritdoc />
        protected override void Up(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.AddColumn<string>(
                name: "FallbackKey",
                table: "crypto_devices",
                type: "character varying(44)",
                maxLength: 44,
                nullable: true);

            migrationBuilder.AddColumn<string>(
                name: "FallbackKeyId",
                table: "crypto_devices",
                type: "character varying(32)",
                maxLength: 32,
                nullable: true);

            migrationBuilder.AddColumn<string>(
                name: "FallbackKeySignature",
                table: "crypto_devices",
                type: "character varying(88)",
                maxLength: 88,
                nullable: true);
        }

        /// <inheritdoc />
        protected override void Down(MigrationBuilder migrationBuilder)
        {
            migrationBuilder.DropColumn(
                name: "FallbackKey",
                table: "crypto_devices");

            migrationBuilder.DropColumn(
                name: "FallbackKeyId",
                table: "crypto_devices");

            migrationBuilder.DropColumn(
                name: "FallbackKeySignature",
                table: "crypto_devices");
        }
    }
}
