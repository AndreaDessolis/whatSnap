//! The file list of a zip (an msix is one): each entry's name and CRC-32,
//! read from the central directory. makeappx stamps every build with new
//! times, so two packs of the same files differ in bytes but not in this list.

/// Names and CRC-32s of the entries, sorted by name, or None when `data`
/// isn't a zip this can read.
pub fn entries(data: &[u8]) -> Option<Vec<(String, u32)>> {
	let eocd = (0..=data.len().checked_sub(22)?).rev().take(65_557).find(|&i| u32_at(data, i) == Some(0x0605_4b50))?;
	let mut count = u64::from(u16_at(data, eocd + 10)?);
	let mut offset = u64::from(u32_at(data, eocd + 16)?);
	if count == 0xffff || offset == 0xffff_ffff {
		// Zip64: the locator just before the end record points at the zip64 end record.
		let locator = eocd.checked_sub(20)?;
		if u32_at(data, locator)? != 0x0706_4b50 {
			return None;
		}
		let end64 = usize::try_from(u64_at(data, locator + 8)?).ok()?;
		if u32_at(data, end64)? != 0x0606_4b50 {
			return None;
		}
		count = u64_at(data, end64 + 32)?;
		offset = u64_at(data, end64 + 48)?;
	}
	let mut at = usize::try_from(offset).ok()?;
	let mut out = Vec::new();
	for _ in 0..count {
		if u32_at(data, at)? != 0x0201_4b50 {
			return None;
		}
		let crc = u32_at(data, at + 16)?;
		let name_len = usize::from(u16_at(data, at + 28)?);
		let extra_len = usize::from(u16_at(data, at + 30)?);
		let comment_len = usize::from(u16_at(data, at + 32)?);
		let name = data.get(at + 46..at + 46 + name_len)?;
		out.push((String::from_utf8_lossy(name).into_owned(), crc));
		at += 46 + name_len + extra_len + comment_len;
	}
	out.sort();
	Some(out)
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
	Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
	Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
	Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
	use super::entries;

	/// A stored (uncompressed) zip with the given files and a fixed time.
	fn zip(files: &[(&str, &[u8], u16)]) -> Vec<u8> {
		let mut data = Vec::new();
		let mut central = Vec::new();
		for (name, body, time) in files {
			let crc = crc32(body);
			let offset = data.len() as u32;
			for (buf, sig) in [(&mut data, 0x0403_4b50_u32)] {
				buf.extend_from_slice(&sig.to_le_bytes());
				buf.extend_from_slice(&[20, 0, 0, 0, 0, 0]);
				buf.extend_from_slice(&time.to_le_bytes());
				buf.extend_from_slice(&[0, 0]);
				buf.extend_from_slice(&crc.to_le_bytes());
				buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
				buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
				buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
				buf.extend_from_slice(&[0, 0]);
				buf.extend_from_slice(name.as_bytes());
				buf.extend_from_slice(body);
			}
			central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
			central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0]);
			central.extend_from_slice(&time.to_le_bytes());
			central.extend_from_slice(&[0, 0]);
			central.extend_from_slice(&crc.to_le_bytes());
			central.extend_from_slice(&(body.len() as u32).to_le_bytes());
			central.extend_from_slice(&(body.len() as u32).to_le_bytes());
			central.extend_from_slice(&(name.len() as u16).to_le_bytes());
			central.extend_from_slice(&[0; 12]);
			central.extend_from_slice(&offset.to_le_bytes());
			central.extend_from_slice(name.as_bytes());
		}
		let cd_offset = data.len() as u32;
		data.extend_from_slice(&central);
		data.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
		data.extend_from_slice(&[0; 4]);
		data.extend_from_slice(&(files.len() as u16).to_le_bytes());
		data.extend_from_slice(&(files.len() as u16).to_le_bytes());
		data.extend_from_slice(&(central.len() as u32).to_le_bytes());
		data.extend_from_slice(&cd_offset.to_le_bytes());
		data.extend_from_slice(&[0, 0]);
		data
	}

	fn crc32(bytes: &[u8]) -> u32 {
		let mut crc = !0u32;
		for &b in bytes {
			crc ^= u32::from(b);
			for _ in 0..8 {
				crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
			}
		}
		!crc
	}

	#[test]
	fn same_files_at_other_times_match() {
		let a = zip(&[("AppxManifest.xml", b"<a/>", 1), ("x.exe", b"MZ", 1)]);
		let b = zip(&[("x.exe", b"MZ", 9), ("AppxManifest.xml", b"<a/>", 9)]);
		assert_ne!(a, b);
		assert_eq!(entries(&a), entries(&b));
		assert_eq!(entries(&a).unwrap().len(), 2);
	}

	#[test]
	fn changed_file_differs() {
		let a = zip(&[("x.exe", b"MZ1", 1)]);
		let b = zip(&[("x.exe", b"MZ2", 1)]);
		assert_ne!(entries(&a), entries(&b));
	}

	#[test]
	fn not_a_zip() {
		assert_eq!(entries(b"hello"), None);
	}
}
