using System.Text;
using Org.BouncyCastle.Math.EC.Rfc8032;

namespace Mimir.Api.Services.Security;

/// <summary>
/// İstemci çekirdeğinin (vodozemac) ürettiği dolgusuz base64 anahtar ve imzaları doğrular.
/// </summary>
public static class Ed25519Verifier
{
    public static bool TryDecode(string value, int expectedLength, out byte[] bytes)
    {
        bytes = [];
        var s = value.TrimEnd('=');
        s = s.PadRight(s.Length + (4 - s.Length % 4) % 4, '=');
        try { bytes = Convert.FromBase64String(s); }
        catch (FormatException) { return false; }
        return bytes.Length == expectedLength;
    }

    public static bool Verify(string publicKey, string message, string signature)
    {
        if (!TryDecode(publicKey, Ed25519.PublicKeySize, out var pk)) return false;
        if (!TryDecode(signature, Ed25519.SignatureSize, out var sig)) return false;
        var msg = Encoding.UTF8.GetBytes(message);
        return Ed25519.Verify(sig, 0, pk, 0, msg, 0, msg.Length);
    }
}
