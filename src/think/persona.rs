//! An optional personality that travels with a Piper voice.
//!
//! A voice `name.onnx` may have a `name.persona.txt` next to it. When it
//! does, voice mode adds that text to the system message, between the
//! teacher guidance and the spoken-answer rules. This module only finds and
//! reads the file; what the model does with it is a request, not a guarantee.
//!
//! The text is the owner's own configuration, not private conversation data,
//! but it is still never logged: only the file name is.

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use thiserror::Error;

/// The most a persona file may hold. The Hailo reads the whole system
/// message on every question, so a long persona would slow every answer.
pub const MAX_PERSONA_BYTES: u64 = 2048;

/// Where the persona for a Piper voice lives: the voice's path with
/// `.onnx` replaced by `.persona.txt`.
pub fn persona_path_for_voice(voice_model: &Path) -> PathBuf {
    voice_model.with_extension("persona.txt")
}

/// Reads a voice's persona. A missing file means the voice has none; an
/// empty (or whitespace-only) file is treated the same way.
pub fn read_voice_persona(path: &Path) -> Result<Option<String>, PersonaError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(PersonaError::Read {
                path: path.into(),
                source,
            });
        }
    };
    let metadata = file.metadata().map_err(|source| PersonaError::Read {
        path: path.into(),
        source,
    })?;
    if !metadata.is_file() {
        return Err(PersonaError::NotAFile(path.into()));
    }
    // Read at most one byte past the limit, so a file that grows after the
    // size check is still caught without reading all of it.
    let mut bytes = Vec::new();
    file.take(MAX_PERSONA_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|source| PersonaError::Read {
            path: path.into(),
            source,
        })?;
    if bytes.len() as u64 > MAX_PERSONA_BYTES {
        return Err(PersonaError::TooLong(path.into()));
    }
    let text = String::from_utf8(bytes).map_err(|_| PersonaError::NotUtf8(path.into()))?;
    let text = text.trim();
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// Why a persona file could not be used. Messages name the file, never its
/// contents.
#[derive(Debug, Error)]
pub enum PersonaError {
    #[error("could not read the voice persona {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("the voice persona {0} is not a regular file")]
    NotAFile(PathBuf),

    #[error(
        "the voice persona {0} is longer than {MAX_PERSONA_BYTES} bytes; shorten it, since the model reads it on every question"
    )]
    TooLong(PathBuf),

    #[error("the voice persona {0} is not UTF-8 text")]
    NotUtf8(PathBuf),
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{MAX_PERSONA_BYTES, PersonaError, persona_path_for_voice, read_voice_persona};

    #[test]
    fn persona_sits_next_to_the_voice() {
        assert_eq!(
            persona_path_for_voice(Path::new(
                "local-data/piper/patrick-stewart/en_US-patrick-stewart-medium.onnx"
            )),
            Path::new("local-data/piper/patrick-stewart/en_US-patrick-stewart-medium.persona.txt")
        );
        assert_eq!(
            persona_path_for_voice(Path::new("local-data/piper/hal/hal.onnx")),
            Path::new("local-data/piper/hal/hal.persona.txt")
        );
    }

    #[test]
    fn a_missing_file_means_no_persona() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("voice.persona.txt");
        assert!(read_voice_persona(&path).unwrap().is_none());
    }

    #[test]
    fn the_text_is_read_and_trimmed() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("voice.persona.txt");
        std::fs::write(&path, "\n  Speak like a ship's captain.  \n\n").unwrap();
        assert_eq!(
            read_voice_persona(&path).unwrap().as_deref(),
            Some("Speak like a ship's captain.")
        );
    }

    #[test]
    fn a_blank_file_means_no_persona() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("voice.persona.txt");
        std::fs::write(&path, " \n\t\n").unwrap();
        assert!(read_voice_persona(&path).unwrap().is_none());
    }

    #[test]
    fn exactly_the_limit_is_accepted_and_one_more_byte_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("voice.persona.txt");
        std::fs::write(&path, "a".repeat(MAX_PERSONA_BYTES as usize)).unwrap();
        assert!(read_voice_persona(&path).unwrap().is_some());

        std::fs::write(&path, "a".repeat(MAX_PERSONA_BYTES as usize + 1)).unwrap();
        let error = read_voice_persona(&path).unwrap_err();
        assert!(matches!(error, PersonaError::TooLong(_)));
        assert!(
            !error.to_string().contains("aaaa"),
            "the message names the file, never its text"
        );
    }

    #[test]
    fn non_utf8_text_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("voice.persona.txt");
        std::fs::write(&path, [0x66, 0xff, 0x6f]).unwrap();
        assert!(matches!(
            read_voice_persona(&path).unwrap_err(),
            PersonaError::NotUtf8(_)
        ));
    }

    #[test]
    fn a_directory_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("voice.persona.txt");
        std::fs::create_dir(&path).unwrap();
        assert!(read_voice_persona(&path).is_err());
    }
}
