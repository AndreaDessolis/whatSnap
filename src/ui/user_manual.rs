//! The user manual is built into the app, so it is always there and always
//! matches the version running. F1 writes it out next to whatSnap's data
//! and opens it in whatever app Windows uses for Markdown files.

const MANUAL: &str = include_str!("../../doc/readme.md");
const FILE_NAME: &str = "whatSnap User Manual.md";

/// Writes the built-in manual to `dir` (replacing an older copy) and returns
/// where it went.
fn write_manual(dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
	std::fs::create_dir_all(dir)?;
	let path = dir.join(FILE_NAME);
	std::fs::write(&path, MANUAL)?;
	Ok(path)
}

/// Opens the user manual in the default app for `.md` files.
pub(crate) fn show(announcer: wxdragon::prelude::StaticText) {
	match write_manual(&crate::platform::paths::app_data_dir()) {
		Ok(path) => crate::platform::shell_open::open_file(&path),
		Err(e) => {
			eprintln!("[MANUAL] writing the user manual failed: {e}");
			crate::platform::announce::announce(announcer, crate::i18n::tr("Could not open the user manual."));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_manual_is_written_out_whole() {
		let dir = std::env::temp_dir().join(format!("whatsnap-manual-test-{}", std::process::id()));
		let path = write_manual(&dir).unwrap();
		assert_eq!(path.file_name().unwrap(), FILE_NAME);
		assert_eq!(std::fs::read_to_string(&path).unwrap(), MANUAL);
		assert!(MANUAL.starts_with("# whatSnap User Manual"));
		let _ = std::fs::remove_dir_all(dir);
	}
}
