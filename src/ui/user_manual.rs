//! The user manual is built into the app, so it is always there and always
//! matches the version running. F1 writes it out next to whatSnap's data
//! and opens it in whatever app Windows uses for Markdown files.

const MANUAL: &str = include_str!("../../doc/readme.md");
const FILE_NAME: &str = "whatSnap User Manual.md";
const MANUAL_FR: &str = include_str!("../../doc/readme.fr.md");
const FILE_NAME_FR: &str = "Manuel d'utilisation de whatSnap.md";
const MANUAL_IT: &str = include_str!("../../doc/readme.it.md");
const FILE_NAME_IT: &str = "Manuale utente di whatSnap.md";

/// The manual in the interface language, when there is one, and its file name.
fn manual_for(language: &str) -> (&'static str, &'static str) {
	match language {
		"fr" => (MANUAL_FR, FILE_NAME_FR),
		"it" => (MANUAL_IT, FILE_NAME_IT),
		_ => (MANUAL, FILE_NAME),
	}
}

/// Writes the built-in manual for `language` to `dir` (replacing an older
/// copy) and returns where it went.
fn write_manual(dir: &std::path::Path, language: &str) -> std::io::Result<std::path::PathBuf> {
	let (manual, file_name) = manual_for(language);
	std::fs::create_dir_all(dir)?;
	let path = dir.join(file_name);
	std::fs::write(&path, manual)?;
	Ok(path)
}

/// Opens the user manual in the default app for `.md` files.
pub(crate) fn show(announcer: wxdragon::prelude::StaticText) {
	match write_manual(&crate::platform::paths::app_data_dir(), crate::i18n::current_language().as_str()) {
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
		let path = write_manual(&dir, "en").unwrap();
		assert_eq!(path.file_name().unwrap(), FILE_NAME);
		assert_eq!(std::fs::read_to_string(&path).unwrap(), MANUAL);
		assert!(MANUAL.starts_with("# whatSnap User Manual"));
		let _ = std::fs::remove_dir_all(dir);
	}

	#[test]
	fn french_gets_the_french_manual() {
		let dir = std::env::temp_dir().join(format!("whatsnap-manual-fr-test-{}", std::process::id()));
		let path = write_manual(&dir, "fr").unwrap();
		assert_eq!(path.file_name().unwrap(), FILE_NAME_FR);
		assert_eq!(std::fs::read_to_string(&path).unwrap(), MANUAL_FR);
		assert!(MANUAL_FR.starts_with("# Manuel d'utilisation de whatSnap"));
		let _ = std::fs::remove_dir_all(dir);
	}

	#[test]
	fn italian_gets_the_italian_manual() {
		let dir = std::env::temp_dir().join(format!("whatsnap-manual-it-test-{}", std::process::id()));
		let path = write_manual(&dir, "it").unwrap();
		assert_eq!(path.file_name().unwrap(), FILE_NAME_IT);
		assert_eq!(std::fs::read_to_string(&path).unwrap(), MANUAL_IT);
		assert!(MANUAL_IT.starts_with("# Manuale utente di whatSnap"));
		let _ = std::fs::remove_dir_all(dir);
	}
}
