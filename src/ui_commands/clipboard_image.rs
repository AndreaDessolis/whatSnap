//! Pasting a picture that is on the clipboard as an image, not as a file: a
//! screenshot (Print Screen, Win+Shift+S) or "Copy image" in a browser. It is
//! written out as a PNG and then sent like a pasted file.

use std::io::Write;

use wxdragon::prelude::*;

/// Whether Ctrl+V should paste an attachment: files, or a picture that comes
/// without text. Copying from Word or a web page puts a picture of the text
/// next to the text itself, and that must stay a text paste.
///
/// Only asks which formats are there, which needs no OpenClipboard: a screen
/// reader reads the clipboard on the same Ctrl+V, and while one program has it
/// open the other's open fails (NVDA then shows an error).
pub(crate) fn clipboard_has_attachment() -> bool {
	#[cfg(windows)]
	{
		use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;
		const CF_TEXT: u32 = 1;
		const CF_BITMAP: u32 = 2;
		const CF_DIB: u32 = 8;
		const CF_UNICODETEXT: u32 = 13;
		const CF_HDROP: u32 = 15;
		const CF_DIBV5: u32 = 17;
		let has = |format: u32| unsafe { IsClipboardFormatAvailable(format).is_ok() };
		if has(CF_HDROP) {
			return true;
		}
		(has(CF_BITMAP) || has(CF_DIB) || has(CF_DIBV5)) && !has(CF_TEXT) && !has(CF_UNICODETEXT)
	}
	#[cfg(not(windows))]
	{
		false
	}
}

fn has_image_only(clipboard: &Clipboard) -> bool {
	const UNICODE_TEXT: i32 = 13; // wxDF_UNICODETEXT
	clipboard.is_format_supported(DataFormat::BITMAP)
		&& !clipboard.is_format_supported(DataFormat::TEXT)
		&& !clipboard.is_format_supported(UNICODE_TEXT)
}

/// The picture on the clipboard, saved as a PNG in a temporary folder, or
/// `None` when there is no picture (or it can't be read or written).
pub(crate) fn save_clipboard_image() -> Option<String> {
	let (rgba, width, height) = {
		let clipboard = Clipboard::get();
		let _locker = clipboard.locker()?;
		if !has_image_only(&clipboard) {
			return None;
		}
		let data = BitmapDataObject::new(&Bitmap::null_bitmap());
		if !clipboard.get_data(&data) {
			return None;
		}
		let bitmap = data.get_bitmap()?;
		if !bitmap.is_ok() {
			return None;
		}
		let (w, h) = (bitmap.get_width(), bitmap.get_height());
		(bitmap.get_rgba_data()?, u32::try_from(w).ok()?, u32::try_from(h).ok()?)
	};
	let png = encode_png(rgba, width, height)?;
	let dir = std::env::temp_dir().join("whatSnap pasted images");
	std::fs::create_dir_all(&dir).ok()?;
	let stamp = whatsnap::LocalTime::from_unix(
		std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64,
	)
	.map(|t| t.format("%Y-%m-%d at %H.%M.%S"))
	.unwrap_or_else(|| "image".to_string());
	let path = (0..100)
		.map(|n| {
			let name = if n == 0 { format!("Screenshot {stamp}.png") } else { format!("Screenshot {stamp} ({n}).png") };
			dir.join(name)
		})
		.find(|p| !p.exists())?;
	std::fs::write(&path, png).ok()?;
	Some(path.to_string_lossy().into_owned())
}

/// A plain 8-bit RGBA PNG. A screenshot taken as a bitmap with no alpha can
/// come with every pixel's alpha at zero, which would make it invisible; it
/// is then made opaque.
fn encode_png(mut rgba: Vec<u8>, width: u32, height: u32) -> Option<Vec<u8>> {
	let row = width as usize * 4;
	if width == 0 || height == 0 || rgba.len() != row * height as usize {
		return None;
	}
	if rgba.chunks_exact(4).all(|px| px[3] == 0) {
		rgba.chunks_exact_mut(4).for_each(|px| px[3] = 255);
	}
	let mut raw = Vec::with_capacity((row + 1) * height as usize);
	for line in rgba.chunks_exact(row) {
		raw.push(0); // no filter
		raw.extend_from_slice(line);
	}
	let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
	zlib.write_all(&raw).ok()?;
	let idat = zlib.finish().ok()?;

	let mut ihdr = Vec::with_capacity(13);
	ihdr.extend_from_slice(&width.to_be_bytes());
	ihdr.extend_from_slice(&height.to_be_bytes());
	ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit, RGBA, deflate, no filter, no interlace

	let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
	for (kind, data) in [(b"IHDR", &ihdr[..]), (b"IDAT", &idat[..]), (b"IEND", &[][..])] {
		png.extend_from_slice(&(data.len() as u32).to_be_bytes());
		let mut crc = flate2::Crc::new();
		crc.update(kind);
		crc.update(data);
		png.extend_from_slice(kind);
		png.extend_from_slice(data);
		png.extend_from_slice(&crc.sum().to_be_bytes());
	}
	Some(png)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn png_has_its_signature_header_and_end() {
		let png = encode_png(vec![255, 0, 0, 255, 0, 255, 0, 255], 2, 1).unwrap();
		assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
		assert_eq!(&png[12..16], b"IHDR");
		assert_eq!(&png[16..20], &2u32.to_be_bytes());
		assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
		// The CRC of an empty IEND chunk is fixed.
		assert_eq!(&png[png.len() - 4..], &[0xAE, 0x42, 0x60, 0x82]);
	}

	#[test]
	fn all_transparent_pixels_become_opaque() {
		let png = encode_png(vec![1, 2, 3, 0, 4, 5, 6, 0], 2, 1).unwrap();
		let idat_len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
		let mut raw = Vec::new();
		std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&png[41..41 + idat_len]), &mut raw).unwrap();
		assert_eq!(raw, vec![0, 1, 2, 3, 255, 4, 5, 6, 255]);
	}

	#[test]
	fn wrong_sizes_are_refused() {
		assert!(encode_png(vec![0; 7], 2, 1).is_none());
		assert!(encode_png(Vec::new(), 0, 0).is_none());
	}
}
