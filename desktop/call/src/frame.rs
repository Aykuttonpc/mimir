//! Görüntü kareleri: aygıtların verdiği biçimlerden I420'ye çevirme, ölçekleme ve pencereye paketleme.

use std::sync::Arc;

use libwebrtc::native::yuv_helper;
use libwebrtc::video_frame::{I420Buffer, VideoBuffer};

/// VP8 tam bu boyda, çok çekirdekli makinede sekiz iş parçacığını boşa döndürüyor (üç kat işlemci).
/// Alttan iki satır atmak bunu önler; ölçeklemek yazıyı bulanıklaştırırdı.
const FULL_HD: (u32, u32) = (1920, 1080);

/// Kopyalanmadan paylaşılan I420 kare; aynı kare birden çok bağlantıya gider.
#[derive(Clone)]
pub struct Frame(Arc<I420Buffer>);

impl AsRef<dyn VideoBuffer> for Frame {
    fn as_ref(&self) -> &(dyn VideoBuffer + 'static) {
        &*self.0
    }
}

/// Aygıttan gelen ham karenin biçimi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Raw {
    /// Bellekte mavi, yeşil, kırmızı, boş sırasıyla.
    Bgra { stride: u32 },
    Yuyv,
    Nv12,
    Mjpeg,
    Rgb,
    Bgr,
}

impl Frame {
    pub fn new(buffer: I420Buffer) -> Self {
        Self(Arc::new(buffer))
    }

    pub fn width(&self) -> u32 {
        self.0.width()
    }

    pub fn height(&self) -> u32 {
        self.0.height()
    }

    pub fn planes(&self) -> (&[u8], &[u8], &[u8]) {
        self.0.data()
    }

    /// Bozuk ya da eksik karede None: kamera sürücüleri ilk karelerde yarım veri verebiliyor.
    pub fn from_raw(raw: Raw, data: &[u8], width: u32, height: u32) -> Option<Self> {
        // Tek sayılı kenar kırpılır; kodlayıcı ve renk düzlemleri çift ister.
        let (w, h) = (width & !1, height & !1);
        if w < 2 || h < 2 || w > 16384 || h > 16384 {
            return None;
        }
        let (wu, hu, full) = (w as usize, h as usize, width as usize);
        let enough = |bytes: usize| data.len() >= bytes;
        let mut out = I420Buffer::new(w, h);
        let (sy, su, sv) = out.strides();
        let (sy, su, sv) = (sy as usize, su as usize, sv as usize);
        let (y, u, v) = out.data_mut();
        match raw {
            Raw::Bgra { stride } => {
                if stride < width * 4 || !enough(stride as usize * hu) {
                    return None;
                }
                yuv_helper::argb_to_i420(data, stride, y, sy as u32, u, su as u32, v, sv as u32, w as i32, h as i32);
            }
            Raw::Nv12 => {
                let chroma = full * height as usize;
                if !enough(chroma + full * hu / 2) {
                    return None;
                }
                yuv_helper::nv12_to_i420(
                    data, width, &data[chroma..], width, y, sy as u32, u, su as u32, v, sv as u32, w as i32, h as i32,
                );
            }
            Raw::Yuyv => {
                let stride = full * 2;
                if !enough(stride * hu) {
                    return None;
                }
                for row in 0..hu {
                    let line = &data[row * stride..][..wu * 2];
                    for (dst, src) in y[row * sy..][..wu].iter_mut().zip(line.chunks_exact(2)) {
                        *dst = src[0];
                    }
                    if row % 2 == 0 {
                        let (u, v) = (&mut u[row / 2 * su..][..wu / 2], &mut v[row / 2 * sv..][..wu / 2]);
                        for ((u, v), src) in u.iter_mut().zip(v).zip(line.chunks_exact(4)) {
                            *u = src[1];
                            *v = src[3];
                        }
                    }
                }
            }
            Raw::Rgb | Raw::Bgr => {
                let stride = full * 3;
                if !enough(stride * hu) {
                    return None;
                }
                let (r, b) = if raw == Raw::Rgb { (0, 2) } else { (2, 0) };
                let mut line = vec![255u8; wu * hu * 4];
                for (row, out) in line.chunks_exact_mut(wu * 4).enumerate() {
                    for (src, dst) in data[row * stride..].chunks_exact(3).zip(out.chunks_exact_mut(4)) {
                        dst[0] = src[b];
                        dst[1] = src[1];
                        dst[2] = src[r];
                    }
                }
                yuv_helper::argb_to_i420(&line, w * 4, y, sy as u32, u, su as u32, v, sv as u32, w as i32, h as i32);
            }
            Raw::Mjpeg => return Self::from_jpeg(data),
        }
        Some(Self::new(out))
    }

    fn from_jpeg(data: &[u8]) -> Option<Self> {
        use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
        let options = DecoderOptions::new_fast()
            .set_strict_mode(false)
            .set_max_width(8192)
            .set_max_height(8192)
            .jpeg_set_out_colorspace(ColorSpace::YCbCr);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(data), options);
        let pixels = decoder.decode().ok()?;
        let (width, height) = decoder.dimensions()?;
        let (w, h) = (width & !1, height & !1);
        if w < 2 || h < 2 || pixels.len() < width * height * 3 {
            return None;
        }
        // JPEG tam aralık kullanır, görüntü kodlayıcısı 16–235 bekler; çevrilmezse karşıda soluk görünür.
        let luma: [u8; 256] = std::array::from_fn(|i| (16 + (i * 219 + 127) / 255) as u8);
        let chroma: [u8; 256] = std::array::from_fn(|i| (128 + ((i as i32 - 128) * 224) / 255) as u8);
        let mut out = I420Buffer::new(w as u32, h as u32);
        let (sy, su, sv) = out.strides();
        let (y, u, v) = out.data_mut();
        for row in 0..h {
            let line = &pixels[row * width * 3..][..w * 3];
            for (dst, src) in y[row * sy as usize..][..w].iter_mut().zip(line.chunks_exact(3)) {
                *dst = luma[src[0] as usize];
            }
            if row % 2 == 0 {
                let u = &mut u[row / 2 * su as usize..][..w / 2];
                let v = &mut v[row / 2 * sv as usize..][..w / 2];
                for ((u, v), src) in u.iter_mut().zip(v).zip(line.chunks_exact(6)) {
                    *u = chroma[(src[1] as usize + src[4] as usize) / 2];
                    *v = chroma[(src[2] as usize + src[5] as usize) / 2];
                }
            }
        }
        Some(Self::new(out))
    }

    pub fn from_buffer(buffer: &dyn VideoBuffer) -> Option<Self> {
        // Yazılımsal VP8 çözücü hep I420 verir; başka biçim gelirse kare atlanır.
        buffer.as_i420().map(|source| Self::new(duplicate(source)))
    }

    /// Oran korunarak kutuya sığdırılır; küçük kare büyütülmez.
    pub fn fit(&self, max_width: u32, max_height: u32) -> Self {
        let (w, h) = fitted(self.width(), self.height(), max_width, max_height);
        let fitted = if (w, h) == (self.width(), self.height()) {
            self.clone()
        } else {
            // scale kaynağı yazılabilir ister; kare paylaşıldığı için kopyası ölçeklenir.
            let mut source = duplicate(&self.0);
            Self::new(source.scale(w as i32, h as i32))
        };
        if (w, h) == FULL_HD {
            return Self::new(top_left(&fitted.0, w, h - 2));
        }
        fitted
    }

    pub fn same_picture(&self, other: &Frame) -> bool {
        (self.width(), self.height()) == (other.width(), other.height()) && self.planes() == other.planes()
    }

    /// Pencereye giden paket: sıra no, en, boy (u32 LE), ardından boşluksuz Y, U, V.
    pub fn pack(&self, seq: u32) -> Vec<u8> {
        let (w, h) = (self.width(), self.height());
        let (cw, ch) = (self.0.chroma_width(), self.0.chroma_height());
        let mut out = Vec::with_capacity(12 + (w * h + 2 * cw * ch) as usize);
        for n in [seq, w, h] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        let (y, u, v) = self.planes();
        let (sy, su, sv) = self.0.strides();
        for (plane, stride, width, height) in [(y, sy, w, h), (u, su, cw, ch), (v, sv, cw, ch)] {
            if stride == width {
                out.extend_from_slice(&plane[..(width * height) as usize]);
            } else {
                for row in plane.chunks(stride as usize).take(height as usize) {
                    out.extend_from_slice(&row[..width as usize]);
                }
            }
        }
        out
    }
}

fn duplicate(source: &I420Buffer) -> I420Buffer {
    top_left(source, source.width(), source.height())
}

/// Sol üstten `w`×`h` parçanın kopyası.
fn top_left(source: &I420Buffer, w: u32, h: u32) -> I420Buffer {
    let mut out = I420Buffer::new(w, h);
    let (cw, ch) = (out.chroma_width(), out.chroma_height());
    let ((sy, su, sv), (dy, du, dv)) = (source.strides(), out.strides());
    let (y, u, v) = source.data();
    let (oy, ou, ov) = out.data_mut();
    copy(y, sy, oy, dy, w, h);
    copy(u, su, ou, du, cw, ch);
    copy(v, sv, ov, dv, cw, ch);
    out
}

fn copy(src: &[u8], src_stride: u32, dst: &mut [u8], dst_stride: u32, width: u32, height: u32) {
    for (from, to) in src.chunks(src_stride as usize).zip(dst.chunks_mut(dst_stride as usize)).take(height as usize) {
        to[..width as usize].copy_from_slice(&from[..width as usize]);
    }
}

pub fn fitted(width: u32, height: u32, max_width: u32, max_height: u32) -> (u32, u32) {
    if width <= max_width && height <= max_height {
        return (width & !1, height & !1);
    }
    let scale = (max_width as f64 / width as f64).min(max_height as f64 / height as f64);
    let even = |n: u32| (((n as f64 * scale) as u32) & !1).max(2);
    (even(width), even(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: u8, b: u8) -> bool {
        a.abs_diff(b) <= 2
    }

    #[test]
    fn every_raw_format_gives_the_same_grey() {
        // Orta gri: sınırlı aralıkta Y≈126, U=V=128.
        let (w, h) = (64u32, 48u32);
        let n = (w * h) as usize;
        let nv12: Vec<u8> = [vec![126; n], vec![128; n / 2]].concat();
        let cases = [
            (Raw::Bgra { stride: w * 4 }, [128, 128, 128, 255].repeat(n)),
            (Raw::Rgb, vec![128; n * 3]),
            (Raw::Yuyv, [126, 128].repeat(n)),
            (Raw::Nv12, nv12),
        ];
        for (raw, data) in cases {
            let frame = Frame::from_raw(raw, &data, w, h).unwrap();
            let (y, u, v) = frame.planes();
            assert!(close(y[0], 126) && close(u[0], 128) && close(v[0], 128), "{raw:?}: {} {} {}", y[0], u[0], v[0]);
            assert!(Frame::from_raw(raw, &data[..data.len() / 2], w, h).is_none(), "{raw:?} yarım kareyi kabul etti");
        }
    }

    #[test]
    fn red_stays_red_in_both_byte_orders() {
        let bgra = Frame::from_raw(Raw::Bgra { stride: 256 }, &[0, 0, 255, 255].repeat(64 * 2), 64, 2).unwrap();
        let rgb = Frame::from_raw(Raw::Rgb, &[255, 0, 0].repeat(64 * 2), 64, 2).unwrap();
        for frame in [bgra, rgb] {
            let (_, u, v) = frame.planes();
            assert!(u[0] < 100 && v[0] > 230, "{} {}", u[0], v[0]);
        }
    }

    #[test]
    fn broken_jpeg_is_dropped() {
        assert!(Frame::from_raw(Raw::Mjpeg, &[0xff, 0xd8, 0xff, 0x00, 1, 2, 3], 64, 48).is_none());
        assert!(Frame::from_raw(Raw::Mjpeg, &[], 64, 48).is_none());
    }

    #[test]
    fn fitting_keeps_the_ratio_and_never_enlarges() {
        assert_eq!(fitted(1280, 720, 320, 180), (320, 180));
        assert_eq!(fitted(3440, 1440, 1920, 1920), (1920, 802));
        assert_eq!(fitted(640, 480, 320, 180), (240, 180));
        assert_eq!(fitted(300, 200, 1280, 720), (300, 200));
    }

    #[test]
    fn full_hd_loses_two_rows_but_no_sharpness() {
        let (w, h) = (1920usize, 1080usize);
        let mut data: Vec<u8> = (0..w * h).map(|i| if (i / w + i % w) % 2 == 0 { 235 } else { 16 }).collect();
        data.resize(w * h * 3 / 2, 128);
        let screen = Frame::from_raw(Raw::Nv12, &data, 1920, 1080).unwrap();
        let sent = screen.fit(1920, 1920);
        assert_eq!((sent.width(), sent.height()), (1920, 1078));
        assert_eq!(sent.planes().0[..w * 1078], data[..w * 1078]);
        let bigger = Frame::new(I420Buffer::new_black(2560, 1440)).fit(1920, 1920);
        assert_eq!(bigger.height(), 1078);
    }

    #[test]
    fn packed_frame_has_no_padding() {
        let frame = Frame::new(I420Buffer::new_black(322, 182)).fit(320, 180);
        let packed = frame.pack(7);
        let (w, h) = (frame.width(), frame.height());
        assert_eq!(packed.len() as u32, 12 + w * h * 3 / 2);
        assert_eq!(packed[..12], [7u32.to_le_bytes(), w.to_le_bytes(), h.to_le_bytes()].concat());
    }
}
