//! Minimal reader for Fujifilm RAF raw files.
//!
//! A RAF file begins with a fixed big-endian header (`FUJIFILMCCD-RAW `) that
//! points directly to:
//! - the embedded JPEG preview (offsets 84..92), which carries the full EXIF APP1 block;
//! - the CFA metadata directory (offsets 92..100), which stores sensor dimensions
//!   (`0x0111` cropped size, `0x0100` full size).

const MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";
const JPEG_OFFSET_POS: usize = 84;
const JPEG_LEN_POS: usize = 88;
const CFA_HDR_OFFSET_POS: usize = 92;
const CFA_HDR_LEN_POS: usize = 96;
const TAG_RAW_FULL_SIZE: u16 = 0x0100;
const TAG_RAW_CROPPED_SIZE: u16 = 0x0111;

fn be_u16(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        data.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn be_u32(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

/// Returns true when `data` starts with the Fujifilm RAF magic header.
pub fn is_raf(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// Returns `(offset, length)` of the embedded JPEG preview from a RAF header slice.
pub fn preview_jpeg_range(header: &[u8]) -> Option<(usize, usize)> {
    if !is_raf(header) {
        return None;
    }
    let offset = usize::try_from(be_u32(header, JPEG_OFFSET_POS)?).ok()?;
    let len = usize::try_from(be_u32(header, JPEG_LEN_POS)?).ok()?;
    if len < 4 {
        return None;
    }
    offset.checked_add(len)?;
    Some((offset, len))
}

/// Extracts the embedded JPEG preview slice directly using header offsets.
pub fn preview_jpeg(data: &[u8]) -> Option<&[u8]> {
    let (offset, len) = preview_jpeg_range(data)?;
    let jpg = data.get(offset..offset.checked_add(len)?)?;
    jpg.starts_with(&[0xFF, 0xD8]).then_some(jpg)
}

/// Parses EXIF metadata from the embedded JPEG preview.
pub fn read_exif(data: &[u8]) -> Option<exif::Exif> {
    let jpg = preview_jpeg(data)?;
    exif::Reader::new()
        .read_from_container(&mut std::io::Cursor::new(jpg))
        .ok()
}

/// Returns EXIF orientation (1..=8) from the embedded JPEG preview.
pub fn orientation(data: &[u8]) -> Option<u32> {
    read_exif(data)?
        .get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
        .value
        .get_uint(0)
}

/// Reads sensor `(width, height)` from the CFA header, preferring cropped size (`0x0111`)
/// over full size (`0x0100`).
pub fn sensor_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if !is_raf(data) {
        return None;
    }
    let cfa_off = usize::try_from(be_u32(data, CFA_HDR_OFFSET_POS)?).ok()?;
    let cfa_len = usize::try_from(be_u32(data, CFA_HDR_LEN_POS)?).ok()?;
    let hdr = data.get(cfa_off..cfa_off.checked_add(cfa_len)?)?;
    let count = be_u32(hdr, 0)? as usize;

    let mut pos = 4usize;
    let mut full: Option<(u32, u32)> = None;
    let mut cropped: Option<(u32, u32)> = None;
    for _ in 0..count {
        let Some(tag) = be_u16(hdr, pos) else {
            break;
        };
        let Some(tlen) = be_u16(hdr, pos + 2).map(usize::from) else {
            break;
        };
        let value_start = pos.checked_add(4)?;
        let value_end = value_start.checked_add(tlen)?;
        let Some(val) = hdr.get(value_start..value_end) else {
            break;
        };
        pos = value_end;

        if tlen >= 4 && matches!(tag, TAG_RAW_FULL_SIZE | TAG_RAW_CROPPED_SIZE) {
            let h = be_u16(val, 0)? as u32;
            let w = be_u16(val, 2)? as u32;
            if w > 0 && h > 0 {
                if tag == TAG_RAW_CROPPED_SIZE {
                    cropped = Some((w, h));
                } else {
                    full = Some((w, h));
                }
            }
        }
    }
    cropped.or(full)
}

#[cfg(test)]
pub(crate) mod test_helpers {
    /// Builds a minimal little-endian TIFF/EXIF block with ASCII Make + SHORT tags.
    fn tiff_exif(make: &[u8], shorts: &[(u16, u16)]) -> Vec<u8> {
        let count = 1 + shorts.len();
        let make_with_nul: Vec<u8> = make.iter().copied().chain([0]).collect();
        // Header (8) + entry count (2) + entries (12 * count) + next IFD (4)
        let data_offset = (8 + 2 + 12 * count + 4) as u32;
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(count as u16).to_le_bytes());

        // Tag 0x010F: Make (ASCII = 2)
        out.extend_from_slice(&0x010Fu16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&(make_with_nul.len() as u32).to_le_bytes());
        if make_with_nul.len() <= 4 {
            let mut inline = [0u8; 4];
            inline[..make_with_nul.len()].copy_from_slice(&make_with_nul);
            out.extend_from_slice(&inline);
        } else {
            out.extend_from_slice(&data_offset.to_le_bytes());
        }

        for &(tag, val) in shorts {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&3u16.to_le_bytes()); // SHORT
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&(val as u32).to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes()); // no next IFD
        if make_with_nul.len() > 4 {
            out.extend_from_slice(&make_with_nul);
        }
        out
    }

    /// Injects an APP1 EXIF segment right after SOI (`FF D8`) of `jpeg`.
    pub(crate) fn with_exif(jpeg: &[u8], make: &[u8], orientation: u16) -> Vec<u8> {
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        let tiff = tiff_exif(make, &[(0x0112, orientation)]);
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(&tiff);
        let seg_len = (payload.len() + 2) as u16;

        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    /// Builds a valid Fujifilm RAF container wrapping `jpeg` and optional CFA size tags.
    pub(crate) fn sample_raf(
        jpeg: &[u8],
        full_size: Option<(u16, u16)>,
        cropped_size: Option<(u16, u16)>,
    ) -> Vec<u8> {
        let mut cfa_hdr = Vec::new();
        let mut tags: Vec<(u16, [u8; 4])> = Vec::new();
        if let Some((w, h)) = full_size {
            let mut b = [0u8; 4];
            b[0..2].copy_from_slice(&h.to_be_bytes());
            b[2..4].copy_from_slice(&w.to_be_bytes());
            tags.push((0x0100, b));
        }
        if let Some((w, h)) = cropped_size {
            let mut b = [0u8; 4];
            b[0..2].copy_from_slice(&h.to_be_bytes());
            b[2..4].copy_from_slice(&w.to_be_bytes());
            tags.push((0x0111, b));
        }
        if !tags.is_empty() {
            cfa_hdr.extend_from_slice(&(tags.len() as u32).to_be_bytes());
            for (tag, val) in tags {
                cfa_hdr.extend_from_slice(&tag.to_be_bytes());
                cfa_hdr.extend_from_slice(&4u16.to_be_bytes());
                cfa_hdr.extend_from_slice(&val);
            }
        }

        let jpeg_offset = 148u32;
        let jpeg_len = jpeg.len() as u32;
        let cfa_hdr_offset = jpeg_offset + jpeg_len;
        let cfa_hdr_len = cfa_hdr.len() as u32;

        let mut out = vec![0u8; jpeg_offset as usize];
        out[0..16].copy_from_slice(b"FUJIFILMCCD-RAW ");
        out[16..20].copy_from_slice(b"0201");
        out[84..88].copy_from_slice(&jpeg_offset.to_be_bytes());
        out[88..92].copy_from_slice(&jpeg_len.to_be_bytes());
        out[92..96].copy_from_slice(&cfa_hdr_offset.to_be_bytes());
        out[96..100].copy_from_slice(&cfa_hdr_len.to_be_bytes());
        out.extend_from_slice(jpeg);
        out.extend_from_slice(&cfa_hdr);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::{sample_raf, with_exif};
    use super::*;

    #[test]
    fn detects_raf_magic() {
        let raf = sample_raf(&[0xFF, 0xD8, 0xFF, 0xD9], None, None);
        assert!(is_raf(&raf));
        assert!(!is_raf(b"II*\0\x08\0\0\0"));
        assert!(!is_raf(&[]));
    }

    #[test]
    fn locates_preview_jpeg_from_header() {
        let jpg = [0xFF, 0xD8, 0x01, 0x02, 0x03, 0xFF, 0xD9];
        let raf = sample_raf(&jpg, None, None);
        assert_eq!(preview_jpeg_range(&raf), Some((148, jpg.len())));
        assert_eq!(preview_jpeg(&raf), Some(&jpg[..]));
    }

    #[test]
    fn reads_exif_and_orientation_from_embedded_jpeg() {
        let jpg = with_exif(&[0xFF, 0xD8, 0xFF, 0xD9], b"FUJIFILM", 6);
        let raf = sample_raf(&jpg, None, None);
        let exif = read_exif(&raf).expect("EXIF should be parsed");
        let make = exif
            .get_field(exif::Tag::Make, exif::In::PRIMARY)
            .map(|f| f.display_value().to_string());
        assert_eq!(make.as_deref(), Some("\"FUJIFILM\""));
        assert_eq!(orientation(&raf), Some(6));
    }

    #[test]
    fn reads_sensor_dimensions_preferring_cropped_over_full() {
        let jpg = [0xFF, 0xD8, 0xFF, 0xD9];
        let both = sample_raf(&jpg, Some((7872, 5196)), Some((7728, 5152)));
        assert_eq!(sensor_dimensions(&both), Some((7728, 5152)));

        let full_only = sample_raf(&jpg, Some((6240, 4160)), None);
        assert_eq!(sensor_dimensions(&full_only), Some((6240, 4160)));
    }

    #[test]
    fn malformed_or_truncated_input_yields_nothing() {
        let mut raf = sample_raf(&[0xFF, 0xD8, 0xFF, 0xD9], Some((100, 100)), None);
        raf.truncate(60);
        assert!(preview_jpeg(&raf).is_none());
        assert!(read_exif(&raf).is_none());
        assert!(orientation(&raf).is_none());
        assert!(sensor_dimensions(&raf).is_none());

        // Overflowing JPEG range must not panic.
        let mut bad = vec![0u8; 160];
        bad[0..16].copy_from_slice(b"FUJIFILMCCD-RAW ");
        bad[84..88].copy_from_slice(&u32::MAX.to_be_bytes());
        bad[88..92].copy_from_slice(&100u32.to_be_bytes());
        bad[92..96].copy_from_slice(&120u32.to_be_bytes());
        bad[96..100].copy_from_slice(&20u32.to_be_bytes());
        bad[120..124].copy_from_slice(&u32::MAX.to_be_bytes()); // huge CFA tag count
        assert!(preview_jpeg(&bad).is_none());
        assert!(sensor_dimensions(&bad).is_none());
    }

    #[test]
    fn reads_real_example4_raf_when_present() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("photos")
            .join("example4.RAF");
        if !path.exists() {
            return;
        }
        let data = std::fs::read(&path).unwrap();
        assert!(is_raf(&data));
        let jpg = preview_jpeg(&data).expect("RAF preview JPEG");
        assert!(jpg.starts_with(&[0xFF, 0xD8]) && jpg.ends_with(&[0xFF, 0xD9]));
        assert_eq!(sensor_dimensions(&data), Some((7728, 5152)));
        assert_eq!(orientation(&data), Some(1));
        let exif = read_exif(&data).expect("RAF EXIF");
        let make = exif
            .get_field(exif::Tag::Make, exif::In::PRIMARY)
            .map(|f| f.display_value().to_string());
        assert!(make.as_deref().is_some_and(|m| m.contains("FUJIFILM")));
    }
}
