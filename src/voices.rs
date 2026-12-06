//! The installed Piper voices, and choosing one by language, region or name.
//!
//! There is no list of voices in the code. Each voice's settings file
//! (`name.onnx.json`) already says what it speaks (`"language": {"code":
//! "es_MX", "name_english": "Spanish"}`), so `installed` reads those files and
//! `choose` filters them. A voice downloaded later works with no change here.
//!
//! `choose` never guesses. Two Spanish voices and no region is a question only
//! the person can answer, so the result is either a voice, a question with its
//! options (`Ask`), or "nothing installed" with what is. Today the launcher
//! prints the question; the same result is what a spoken "Spain or Mexico?"
//! would be built from.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

/// Where voices live unless `INDEPENDENCE_VOICES_DIR` says otherwise:
/// `local-data/piper/<folder>/<name>.onnx`, beside `DEFAULT_HAL_MODEL`.
pub const DEFAULT_VOICES_DIR: &str = "local-data/piper";

/// One installed voice, described by its own settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledVoice {
    /// The `.onnx` file; its settings are the same path plus `.json`.
    pub model: PathBuf,
    /// Lower-case language code, e.g. `es`.
    pub language: String,
    /// Upper-case region code, e.g. `MX`, when the voice names one.
    pub region: Option<String>,
    /// The language's English name from the settings file, e.g. `Spanish`.
    pub language_name: Option<String>,
}

impl InstalledVoice {
    /// The name `--voice-name` accepts: the file name without `.onnx`.
    pub fn name(&self) -> String {
        self.model
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn folder(&self) -> Option<String> {
        self.model
            .parent()
            .and_then(Path::file_name)
            .map(|folder| folder.to_string_lossy().into_owned())
    }

    /// The file name or its folder name (`patrick-stewart` for
    /// `patrick-stewart/en_US-patrick-stewart-medium.onnx`).
    pub fn is_named(&self, name: &str) -> bool {
        self.name() == name || self.folder().as_deref() == Some(name)
    }

    /// "Spanish, MX", "en, US" or "es": what it speaks, for people.
    pub fn speaks(&self) -> String {
        let language = self.language_name.as_deref().unwrap_or(&self.language);
        match &self.region {
            Some(region) => format!("{language}, {region}"),
            None => language.to_owned(),
        }
    }
}

/// Every voice in `directory/*/*.onnx` whose settings file names a language,
/// sorted by path. A missing directory is an empty list; a settings file
/// that cannot be read or parsed is skipped.
pub fn installed(directory: &Path) -> Vec<InstalledVoice> {
    let Ok(folders) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut voices = Vec::new();
    for folder in folders.flatten() {
        let Ok(files) = fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let settings = file.path();
            let Some(model) = settings
                .to_str()
                .and_then(|path| path.strip_suffix(".onnx.json"))
                .map(|stem| PathBuf::from(format!("{stem}.onnx")))
            else {
                continue;
            };
            if let Some(voice) = read_voice(&settings, model) {
                voices.push(voice);
            }
        }
    }
    voices.sort_by(|left, right| left.model.cmp(&right.model));
    voices
}

/// Reads only `language.code` and `language.name_english`. Codes appear as
/// `es_MX` and `en-us` in published voices, so either separator is accepted.
fn read_voice(settings: &Path, model: PathBuf) -> Option<InstalledVoice> {
    let text = fs::read_to_string(settings).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let language = value.get("language")?;
    let code = language.get("code")?.as_str()?;
    let mut parts = code.split(['_', '-']);
    let language_code = parts.next()?.to_ascii_lowercase();
    if !is_code(&language_code) {
        return None;
    }
    let region = parts
        .next()
        .map(str::to_ascii_uppercase)
        .filter(|region| is_code(region));
    let language_name = language
        .get("name_english")
        .and_then(serde_json::Value::as_str)
        .map(|name| name.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|name| !name.trim().is_empty());
    Some(InstalledVoice {
        model,
        language: language_code,
        region,
        language_name,
    })
}

/// Two or three ASCII letters, as language and region codes are.
fn is_code(value: &str) -> bool {
    (2..=3).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphabetic())
}

/// A region code from the command line (`mx` → `MX`).
pub fn parse_region(value: &str) -> Result<String, String> {
    let region = value.trim().to_ascii_uppercase();
    if is_code(&region) {
        Ok(region)
    } else {
        Err(format!(
            "--region takes a region code such as MX or ES, not `{value}`"
        ))
    }
}

/// A voice name from the command line: a file or folder name, never a path.
pub fn parse_voice_name(value: &str) -> Result<String, String> {
    let valid = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !value.starts_with('.');
    if valid {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "--voice-name takes an installed voice's name (see --voices), not `{value}`"
        ))
    }
}

/// What the person asked for. At least one field is set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceRequest {
    /// Lower-case language code (already checked against Whisper's list).
    pub language: Option<String>,
    pub region: Option<String>,
    pub name: Option<String>,
}

impl VoiceRequest {
    fn matches(&self, voice: &InstalledVoice) -> bool {
        self.language
            .as_ref()
            .is_none_or(|language| &voice.language == language)
            && self
                .region
                .as_ref()
                .is_none_or(|region| voice.region.as_ref() == Some(region))
            && self.name.as_ref().is_none_or(|name| voice.is_named(name))
    }

    fn describe(&self) -> String {
        [
            self.name.as_ref().map(|name| format!("voice {name}")),
            self.language
                .as_ref()
                .map(|language| format!("language {language}")),
            self.region
                .as_ref()
                .map(|region| format!("region {region}")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
    }
}

/// Which detail the person still has to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Several regions match: "Spain or Mexico?" (`--region`).
    Region,
    /// Several voices share a region: "which voice?" (`--voice-name`).
    Name,
}

/// The result of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceChoice {
    Chosen(InstalledVoice),
    /// More than one voice matches; ask for `detail`. `options` are the
    /// matching voices.
    Ask {
        detail: Detail,
        options: Vec<InstalledVoice>,
    },
    /// Nothing matches. `installed` is what there is for that language, or
    /// every voice when the language has none.
    Missing {
        request: VoiceRequest,
        installed: Vec<InstalledVoice>,
    },
}

/// Chooses one voice, or says what is still needed.
pub fn choose(request: &VoiceRequest, voices: &[InstalledVoice]) -> VoiceChoice {
    let matches: Vec<_> = voices
        .iter()
        .filter(|voice| request.matches(voice))
        .cloned()
        .collect();
    match matches.len() {
        1 => VoiceChoice::Chosen(matches.into_iter().next().expect("one match")),
        0 => {
            let same_language: Vec<_> = voices
                .iter()
                .filter(|voice| {
                    request
                        .language
                        .as_ref()
                        .is_some_and(|language| &voice.language == language)
                })
                .cloned()
                .collect();
            VoiceChoice::Missing {
                request: request.clone(),
                installed: if same_language.is_empty() {
                    voices.to_vec()
                } else {
                    same_language
                },
            }
        }
        _ => {
            let mut regions: Vec<_> = matches.iter().map(|voice| &voice.region).collect();
            regions.sort();
            regions.dedup();
            let several_regions = request.region.is_none()
                && regions.len() > 1
                && matches.iter().all(|voice| voice.region.is_some());
            VoiceChoice::Ask {
                detail: if several_regions {
                    Detail::Region
                } else {
                    Detail::Name
                },
                options: matches,
            }
        }
    }
}

/// The shortest launch options that choose `voice` among `voices`:
/// `--language es --region MX`, or `--voice-name hal` when language and
/// region are not enough. Worked out with `choose`, so it cannot disagree
/// with what a launch would do.
pub fn options_for(voice: &InstalledVoice, voices: &[InstalledVoice]) -> String {
    let by_language = VoiceRequest {
        language: Some(voice.language.clone()),
        ..VoiceRequest::default()
    };
    let by_region = VoiceRequest {
        region: voice.region.clone(),
        ..by_language.clone()
    };
    let picks = |request: &VoiceRequest| matches!(choose(request, voices), VoiceChoice::Chosen(chosen) if &chosen == voice);
    if picks(&by_language) {
        format!("--language {}", voice.language)
    } else if voice.region.is_some() && picks(&by_region) {
        format!(
            "--language {} --region {}",
            voice.language,
            voice.region.as_deref().unwrap_or_default()
        )
    } else {
        format!("--voice-name {}", voice.name())
    }
}

/// "ES es_ES-davefx-medium, MX es_MX-claude-high"
fn list(voices: &[InstalledVoice]) -> String {
    voices
        .iter()
        .map(|voice| {
            format!(
                "{} {}",
                voice.region.as_deref().unwrap_or("(no region)"),
                voice.name()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for VoiceChoice {
    /// The message shown when a launch cannot go ahead (never for `Chosen`).
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Chosen(voice) => write!(formatter, "{} ({})", voice.name(), voice.speaks()),
            Self::Ask { detail, options } => {
                let first = &options[0];
                let language = match &first.language_name {
                    Some(name) => format!("{name} ({})", first.language),
                    None => first.language.clone(),
                };
                let choices = match detail {
                    Detail::Region => {
                        let mut regions: Vec<_> = options
                            .iter()
                            .filter_map(|voice| voice.region.as_deref())
                            .collect();
                        regions.sort_unstable();
                        regions.dedup();
                        regions
                            .iter()
                            .map(|region| format!("--region {region}"))
                            .collect::<Vec<_>>()
                            .join(" or ")
                    }
                    Detail::Name => options
                        .iter()
                        .map(|voice| format!("--voice-name {}", voice.name()))
                        .collect::<Vec<_>>()
                        .join(" or "),
                };
                write!(
                    formatter,
                    "Which voice? Voices installed for {language}: {}. Choose one with {choices}",
                    list(options)
                )
            }
            Self::Missing { request, installed } => {
                let what = request.describe();
                if installed.is_empty() {
                    write!(
                        formatter,
                        "no voice for {what}: no voices are installed. See docs/voice-and-language.md to download one"
                    )
                } else if let Some(language) = request
                    .language
                    .as_ref()
                    .filter(|language| installed.iter().any(|v| &&v.language == language))
                {
                    write!(
                        formatter,
                        "no voice for {what}. Installed for {language}: {}. See docs/voice-and-language.md to download another",
                        list(installed)
                    )
                } else {
                    write!(
                        formatter,
                        "no voice for {what}. Installed: {}. See docs/voice-and-language.md to download one",
                        list(installed)
                    )
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{fs, path::Path};

    use tempfile::TempDir;

    use super::{
        Detail, InstalledVoice, VoiceChoice, VoiceRequest, choose, installed, parse_region,
        parse_voice_name,
    };

    /// Writes a fake voice: an `.onnx` stand-in and its settings file.
    pub(crate) fn add_voice(
        root: &Path,
        folder: &str,
        name: &str,
        code: &str,
        english: Option<&str>,
    ) {
        let directory = root.join(folder);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join(format!("{name}.onnx")), "fake voice").unwrap();
        let mut language = serde_json::json!({ "code": code });
        if let Some(english) = english {
            language["name_english"] = english.into();
        }
        fs::write(
            directory.join(format!("{name}.onnx.json")),
            serde_json::json!({ "language": language }).to_string(),
        )
        .unwrap();
    }

    /// The owner's laptop: Spanish from Mexico and Spain, and two US English
    /// voices, one without an English language name (HAL).
    pub(crate) fn laptop_voices() -> TempDir {
        let root = TempDir::new().unwrap();
        add_voice(
            root.path(),
            "es_MX-claude-high",
            "es_MX-claude-high",
            "es_MX",
            Some("Spanish"),
        );
        add_voice(
            root.path(),
            "es_ES-davefx-medium",
            "es_ES-davefx-medium",
            "es_ES",
            Some("Spanish"),
        );
        add_voice(root.path(), "hal", "hal", "en-us", None);
        add_voice(
            root.path(),
            "patrick-stewart",
            "en_US-patrick-stewart-medium",
            "en-us",
            None,
        );
        root
    }

    fn request(language: Option<&str>, region: Option<&str>, name: Option<&str>) -> VoiceRequest {
        VoiceRequest {
            language: language.map(str::to_owned),
            region: region.map(str::to_owned),
            name: name.map(str::to_owned),
        }
    }

    fn chosen(choice: VoiceChoice) -> InstalledVoice {
        match choice {
            VoiceChoice::Chosen(voice) => voice,
            other => panic!("expected a voice, got: {other}"),
        }
    }

    #[test]
    fn voices_describe_themselves_in_either_code_style() {
        let root = laptop_voices();
        let voices = installed(root.path());
        let summary: Vec<_> = voices
            .iter()
            .map(|voice| (voice.name(), voice.speaks()))
            .collect();
        assert_eq!(
            summary,
            [
                ("es_ES-davefx-medium".to_owned(), "Spanish, ES".to_owned()),
                ("es_MX-claude-high".to_owned(), "Spanish, MX".to_owned()),
                ("hal".to_owned(), "en, US".to_owned()),
                (
                    "en_US-patrick-stewart-medium".to_owned(),
                    "en, US".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn unreadable_or_unlabelled_settings_are_skipped() {
        let root = laptop_voices();
        fs::create_dir_all(root.path().join("broken")).unwrap();
        fs::write(root.path().join("broken/broken.onnx.json"), "{not json").unwrap();
        fs::create_dir_all(root.path().join("nolang")).unwrap();
        fs::write(root.path().join("nolang/nolang.onnx.json"), "{}").unwrap();
        assert_eq!(installed(root.path()).len(), 4);
        assert!(installed(&root.path().join("missing")).is_empty());
    }

    #[test]
    fn language_and_region_choose_one_regional_voice() {
        let root = laptop_voices();
        let voices = installed(root.path());
        let voice = chosen(choose(&request(Some("es"), Some("MX"), None), &voices));
        assert_eq!(voice.name(), "es_MX-claude-high");
        assert_eq!(
            voice.model,
            root.path().join("es_MX-claude-high/es_MX-claude-high.onnx")
        );
    }

    #[test]
    fn several_regions_ask_for_the_region_instead_of_guessing() {
        let voices = installed(laptop_voices().path());
        let choice = choose(&request(Some("es"), None, None), &voices);
        assert!(matches!(
            &choice,
            VoiceChoice::Ask { detail: Detail::Region, options } if options.len() == 2
        ));
        assert_eq!(
            choice.to_string(),
            "Which voice? Voices installed for Spanish (es): ES es_ES-davefx-medium, MX es_MX-claude-high. \
             Choose one with --region ES or --region MX"
        );
    }

    #[test]
    fn voices_sharing_a_region_ask_for_a_name_and_a_name_chooses() {
        let voices = installed(laptop_voices().path());
        let choice = choose(&request(Some("en"), Some("US"), None), &voices);
        assert!(matches!(
            &choice,
            VoiceChoice::Ask {
                detail: Detail::Name,
                ..
            }
        ));
        assert!(choice.to_string().ends_with(
            "Choose one with --voice-name hal or --voice-name en_US-patrick-stewart-medium"
        ));
        // The folder name works too.
        let voice = chosen(choose(
            &request(None, None, Some("patrick-stewart")),
            &voices,
        ));
        assert_eq!(voice.language, "en");
    }

    #[test]
    fn one_voice_for_a_language_needs_no_region() {
        let root = laptop_voices();
        fs::remove_dir_all(root.path().join("es_ES-davefx-medium")).unwrap();
        let voices = installed(root.path());
        assert_eq!(
            chosen(choose(&request(Some("es"), None, None), &voices)).name(),
            "es_MX-claude-high"
        );
    }

    #[test]
    fn nothing_matching_lists_what_is_installed() {
        let voices = installed(laptop_voices().path());
        let choice = choose(&request(Some("es"), Some("AR"), None), &voices);
        assert_eq!(
            choice.to_string(),
            "no voice for language es, region AR. Installed for es: ES es_ES-davefx-medium, \
             MX es_MX-claude-high. See docs/voice-and-language.md to download another"
        );
        let choice = choose(&request(Some("fr"), None, None), &voices);
        assert!(choice.to_string().starts_with(
            "no voice for language fr. Installed: ES es_ES-davefx-medium, MX es_MX-claude-high, US hal"
        ));
        let choice = choose(&request(Some("es"), None, None), &[]);
        assert!(choice.to_string().contains("no voices are installed"));
    }

    #[test]
    fn each_voice_is_listed_with_the_shortest_options_that_choose_it() {
        let root = laptop_voices();
        let voices = installed(root.path());
        let options: Vec<_> = voices
            .iter()
            .map(|voice| super::options_for(voice, &voices))
            .collect();
        assert_eq!(
            options,
            [
                "--language es --region ES",
                "--language es --region MX",
                "--voice-name hal",
                "--voice-name en_US-patrick-stewart-medium",
            ]
        );
        fs::remove_dir_all(root.path().join("es_ES-davefx-medium")).unwrap();
        let voices = installed(root.path());
        assert_eq!(super::options_for(&voices[0], &voices), "--language es");
    }

    #[test]
    fn region_and_name_are_checked_before_use() {
        assert_eq!(parse_region("mx").unwrap(), "MX");
        assert!(parse_region("Mexico").is_err());
        assert!(parse_region("").is_err());
        assert_eq!(
            parse_voice_name("es_MX-claude-high").unwrap(),
            "es_MX-claude-high"
        );
        for bad in ["../hal", "a/b", "", ".hidden", "two words"] {
            assert!(parse_voice_name(bad).is_err(), "{bad}");
        }
    }
}
