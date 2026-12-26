using System.Buffers.Binary;

namespace Mimir.Api.Services.Profile;

/// <summary> Yüklenen baytların küçük bir JPEG olduğunu doğrular ve üstverisini atar. </summary>
public static class AvatarImage
{
    public const int MaxBytes = 96 * 1024;
    public const int MaxSide = 512;

    /// <summary> Çekim yeri gibi bilgiler taşıyan bölümler ayıklanmış resim; JPEG değilse ya da büyükse null. </summary>
    public static byte[]? Clean(ReadOnlySpan<byte> data)
    {
        if (data.Length is < 4 or > MaxBytes || data[0] != 0xFF || data[1] != 0xD8) return null;
        using var clean = new MemoryStream(data.Length);
        clean.Write(data[..2]);
        var at = 2;
        var sized = false;
        while (at + 4 <= data.Length)
        {
            if (data[at] != 0xFF) return null;
            var marker = data[at + 1];
            if (marker == 0xFF) { at++; continue; }
            if (marker is < 0xC0 or 0xD8 or 0xD9 or (>= 0xD0 and <= 0xD7)) return null;
            var length = BinaryPrimitives.ReadUInt16BigEndian(data[(at + 2)..]);
            if (length < 2 || at + 2 + length > data.Length) return null;
            var segment = data.Slice(at, 2 + length);
            if (marker is >= 0xC0 and <= 0xCF and not (0xC4 or 0xC8 or 0xCC))
            {
                if (length < 8) return null;
                int height = BinaryPrimitives.ReadUInt16BigEndian(segment[5..]), width = BinaryPrimitives.ReadUInt16BigEndian(segment[7..]);
                if (width is 0 or > MaxSide || height is 0 or > MaxSide) return null;
                sized = true;
            }
            // APP1–APP15 ve yorum: Exif, XMP, küçük önizleme. Resmi çizmek için gerekmez.
            if (marker is not ((>= 0xE1 and <= 0xEF) or 0xFE)) clean.Write(segment);
            at += segment.Length;
            if (marker != 0xDA) continue;

            // Bitiş işaretinden sonrasına gizlenmiş veri saklanmaz.
            var end = data[at..].LastIndexOf<byte>([0xFF, 0xD9]);
            if (!sized || end < 0) return null;
            clean.Write(data.Slice(at, end + 2));
            return clean.ToArray();
        }
        return null;
    }
}
