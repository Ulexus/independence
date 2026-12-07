//! Focused hardware-profile resolution for the existing voice application.
//!
//! This is configuration data, not a plugin system: it selects among the two
//! input adapters and two camera backends already compiled into Independence.
//! Explicit command-line selection takes precedence over profile defaults;
//! documented environment variables remain the next override layer.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use thiserror::Error;

use crate::{
    dictation::{WhisperLanguage, transcribe::is_english_only_model_name},
    headset::DetectedHeadset,
    launch::{
        HardwareProfile, HeadsetDetection, ModelBackend, VoiceInputMode, VoiceLaunchOptions,
        VoicePipeline,
    },
    speak::tts::{DEFAULT_HAL_MODEL, DEFAULT_PIPER_COMMAND, PiperConfig},
    think::{OllamaConfig, ThinkError},
    voices::{self, DEFAULT_VOICES_DIR, InstalledVoice, VoiceChoice, VoiceRequest},
};

const DEFAULT_OLLAMA_URL: &str = "http://127.0.0.1:11434";
const DEFAULT_HAILO_VLM_URL: &str = "http://127.0.0.1:11435";
const LAPTOP_MODEL: &str = "qwen3-vl:30b-a3b-instruct";
const PI_TEXT_MODEL: &str = "gemma3:1b";
/// This is the local bridge's model alias, not an Ollama model tag. The bridge
/// maps it to the pre-downloaded Hailo Qwen3-VL HEF.
const HAILO_VLM_MODEL: &str = "qwen3-vl:2b-instruct";
const DEFAULT_WHISPER_MODEL: &str = "local-data/whisper/ggml-base.en.bin";
/// Used when `--language` (or a voice chosen by name or region) selects a
/// language other than English and no Whisper model was given.
const MULTILINGUAL_WHISPER_MODEL: &str = "local-data/whisper/ggml-base.bin";

/// Camera backends that the one existing camera service can select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CameraBackendSelection {
    V4l,
    RpiCamStill,
}

impl CameraBackendSelection {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::V4l => "v4l2",
            Self::RpiCamStill => "rpicam-still",
        }
    }

    fn parse(value: &str) -> Result<Self, ProfileError> {
        match value {
            "v4l" | "v4l2" => Ok(Self::V4l),
            "rpicam" | "rpicam-still" => Ok(Self::RpiCamStill),
            _ => Err(ProfileError::InvalidCameraBackend(value.to_owned())),
        }
    }
}

/// The resolved input source.  Unlike raw CLI options, this always has one
/// complete choice and has rejected a missing device path for button mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedVoiceInput {
    Terminal,
    Buttons(PathBuf),
}

impl ResolvedVoiceInput {
    pub(crate) const fn label(&self) -> &'static str {
        match self {
            Self::Terminal => "terminal raw-key controls",
            Self::Buttons(_) => "exclusive Linux evdev button controller",
        }
    }
}

/// All values that must agree for one `--voice` launch.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedVoiceProfile {
    pub profile: Option<HardwareProfile>,
    pub input: ResolvedVoiceInput,
    pub microphone: Option<String>,
    pub audio_output: Option<String>,
    pub whisper_model: PathBuf,
    pub whisper_language: WhisperLanguage,
    pub piper: PiperConfig,
    /// Where the selected voice's optional persona would be (the voice's
    /// path with `.persona.txt`). Only the path is resolved here; voice
    /// startup reads it, and a missing file means no persona.
    pub voice_persona: PathBuf,
    /// The selected model's name belongs to the backend choice, not to a
    /// hardware profile. The fixture backend deliberately leaves it unused.
    pub model: String,
    /// Strict loopback-only configuration for an Ollama-compatible endpoint.
    /// This is absent for the fixture plumbing backend so it cannot
    /// accidentally probe or contact a model server.
    pub ollama: Option<OllamaConfig>,
    pub camera_backend: CameraBackendSelection,
    pub pipeline: VoicePipeline,
    pub backend: ModelBackend,
    /// Whether voice startup fails when no camera can be listed. The Hailo Pi
    /// is a camera device; the laptop and text-only Pi profile are not.
    pub require_camera: bool,
    /// Whether to look for a known headset before audio starts.
    pub headset_detection: HeadsetDetection,
    /// The headset in use, once one has been applied with `apply_headset`.
    pub headset: Option<DetectedHeadset>,
    /// The voice `--language`/`--region`/`--voice-name` chose, if any.
    pub chosen_voice: Option<InstalledVoice>,
}

/// Which audio directions a detected headset took over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeadsetAudio {
    pub microphone: bool,
    pub earphones: bool,
}

impl ResolvedVoiceProfile {
    /// Uses a detected headset for each audio direction that was not chosen
    /// explicitly (`--audio-input`/`--audio-output` or their environment
    /// variables keep winning), and records the headset so its buttons can be
    /// added. Returns which directions it took.
    pub(crate) fn apply_headset(&mut self, headset: DetectedHeadset) -> HeadsetAudio {
        let device = headset.audio_device_id();
        let microphone = self.microphone.is_none();
        let earphones = self.audio_output.is_none();
        if microphone {
            self.microphone = Some(device.clone());
        }
        if earphones {
            self.audio_output = Some(device);
        }
        self.headset = Some(headset);
        HeadsetAudio {
            microphone,
            earphones,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct EnvironmentOverrides {
    microphone: Option<String>,
    audio_output: Option<String>,
    whisper_model: Option<PathBuf>,
    whisper_language: Option<String>,
    tts_command: Option<OsString>,
    tts_model: Option<PathBuf>,
    tts_config: Option<PathBuf>,
    voices_dir: Option<PathBuf>,
    backend: Option<String>,
    model: Option<String>,
    ollama_url: Option<String>,
    hailo_vlm_url: Option<String>,
    // Kept for compatibility with the existing typed/Ollama launch path.
    ollama_model: Option<String>,
    camera_backend: Option<String>,
}

impl EnvironmentOverrides {
    fn from_process() -> Self {
        Self {
            microphone: nonempty_var("INDEPENDENCE_MICROPHONE"),
            audio_output: nonempty_var("INDEPENDENCE_AUDIO_OUTPUT"),
            whisper_model: env::var_os("INDEPENDENCE_WHISPER_MODEL").map(PathBuf::from),
            whisper_language: nonempty_var("INDEPENDENCE_WHISPER_LANGUAGE"),
            tts_command: env::var_os("INDEPENDENCE_PIPER_COMMAND"),
            tts_model: env::var_os("INDEPENDENCE_TTS_MODEL").map(PathBuf::from),
            tts_config: env::var_os("INDEPENDENCE_TTS_CONFIG").map(PathBuf::from),
            voices_dir: env::var_os("INDEPENDENCE_VOICES_DIR").map(PathBuf::from),
            backend: nonempty_var("INDEPENDENCE_BACKEND"),
            model: nonempty_var("INDEPENDENCE_MODEL"),
            ollama_url: nonempty_var("OLLAMA_URL"),
            hailo_vlm_url: nonempty_var("INDEPENDENCE_HAILO_VLM_URL"),
            ollama_model: nonempty_var("OLLAMA_MODEL"),
            camera_backend: nonempty_var("INDEPENDENCE_CAMERA_BACKEND"),
        }
    }
}

fn nonempty_var(key: &str) -> Option<String> {
    env::var(key).ok().filter(|value| !value.trim().is_empty())
}

#[derive(Clone, Copy)]
struct ProfileDefaults {
    input: VoiceInputMode,
    model: &'static str,
    backend: ModelBackend,
    camera_backend: CameraBackendSelection,
    require_camera: bool,
}

fn defaults_for(profile: Option<HardwareProfile>) -> ProfileDefaults {
    match profile {
        Some(HardwareProfile::RaspberryPi) => ProfileDefaults {
            input: VoiceInputMode::Buttons,
            model: PI_TEXT_MODEL,
            backend: ModelBackend::Ollama,
            camera_backend: CameraBackendSelection::RpiCamStill,
            require_camera: false,
        },
        Some(HardwareProfile::RaspberryPiHailo) => ProfileDefaults {
            input: VoiceInputMode::Buttons,
            model: HAILO_VLM_MODEL,
            backend: ModelBackend::HailoVlm,
            camera_backend: CameraBackendSelection::RpiCamStill,
            // Re-running Whisper on the growing recording while ENTER is held
            // saturates the Pi's CPU alongside the camera, and was linked to
            // lost recordings. Only the final transcript is produced here.
            require_camera: true,
        },
        None => ProfileDefaults {
            input: VoiceInputMode::Terminal,
            model: LAPTOP_MODEL,
            backend: ModelBackend::Ollama,
            camera_backend: CameraBackendSelection::V4l,
            require_camera: false,
        },
    }
}

/// Resolves profile defaults, existing environment overrides, and explicit
/// command-line selections. The precedence is:
///
/// `--input` / `--input-device` / `--audio-input` / `--audio-output` /
/// `--model` / `--pipeline` / `--backend` > environment > profile defaults >
/// ordinary laptop defaults. The Hailo Pi profile also chooses its documented
/// local bridge backend; model capabilities are still discovered from that
/// backend at runtime rather than assumed from a profile name.
pub(crate) fn resolve_voice_profile(
    options: &VoiceLaunchOptions,
) -> Result<ResolvedVoiceProfile, ProfileError> {
    resolve_with_environment(options, EnvironmentOverrides::from_process())
}

fn resolve_with_environment(
    options: &VoiceLaunchOptions,
    environment: EnvironmentOverrides,
) -> Result<ResolvedVoiceProfile, ProfileError> {
    let defaults = defaults_for(options.profile);
    let input_mode = options.input.unwrap_or(defaults.input);
    let input = match (input_mode, options.input_device.as_ref()) {
        (VoiceInputMode::Terminal, None) => ResolvedVoiceInput::Terminal,
        (VoiceInputMode::Terminal, Some(_)) => return Err(ProfileError::TerminalDevicePath),
        (VoiceInputMode::Buttons, Some(path)) => ResolvedVoiceInput::Buttons(path.clone()),
        (VoiceInputMode::Buttons, None) => return Err(ProfileError::MissingButtonDevice),
    };

    let pipeline = options
        .pipeline
        .unwrap_or(VoicePipeline::TranscribeAndSpeak);
    let backend = match options.backend {
        Some(backend) => backend,
        None => match environment.backend.as_deref() {
            Some(value) => ModelBackend::parse(value).map_err(ProfileError::InvalidBackend)?,
            None => defaults.backend,
        },
    };
    let model = options
        .model
        .clone()
        .or(environment.model)
        .or(environment.ollama_model)
        .unwrap_or_else(|| {
            if backend == ModelBackend::HailoVlm {
                HAILO_VLM_MODEL.to_owned()
            } else {
                defaults.model.to_owned()
            }
        });
    if model.trim().is_empty() {
        return Err(ProfileError::EmptyModel);
    }

    // Profile resolution selects names and local endpoint settings only. It
    // deliberately does not declare model capabilities or pipeline support:
    // the selected backend decides those at runtime from its own metadata and
    // implemented request/response contract.
    let ollama = if backend.uses_ollama_compatible_http() {
        let endpoint = environment
            .ollama_url
            .or(if backend == ModelBackend::HailoVlm {
                environment.hailo_vlm_url
            } else {
                None
            })
            .unwrap_or_else(|| match backend {
                ModelBackend::HailoVlm => DEFAULT_HAILO_VLM_URL.to_owned(),
                ModelBackend::Ollama => DEFAULT_OLLAMA_URL.to_owned(),
                ModelBackend::Fixture => unreachable!("fixture has no HTTP endpoint"),
            });
        Some(OllamaConfig::new(&endpoint, model.clone()).map_err(ProfileError::Ollama)?)
    } else {
        None
    };

    let chosen_voice = choose_voice(options, environment.voices_dir.as_deref())?;
    // The language you speak: `--language`, else the language of a voice
    // chosen by name or region. Either is a launch choice, so it beats the
    // environment; `--whisper-language` beats both (e.g. `auto` with a
    // Spanish voice for a mixed session).
    let spoken_language = match (&options.language, &chosen_voice) {
        (Some(language), _) => Some(language.clone()),
        (None, Some(voice)) => Some(
            WhisperLanguage::parse(&voice.language)
                .map_err(ProfileError::InvalidWhisperLanguage)?,
        ),
        (None, None) => None,
    };
    let whisper_language = match (
        &options.whisper_language,
        &spoken_language,
        &environment.whisper_language,
    ) {
        (Some(language), _, _) | (None, Some(language), _) => language.clone(),
        (None, None, Some(value)) => {
            WhisperLanguage::parse(value).map_err(ProfileError::InvalidWhisperLanguage)?
        }
        (None, None, None) => WhisperLanguage::english(),
    };
    let whisper_model = options
        .whisper_model
        .clone()
        .or(environment.whisper_model)
        .unwrap_or_else(|| {
            // Choosing a language picks a Whisper model that understands it.
            // `--whisper-language` alone keeps the English default, so an
            // English-only model is still reported rather than replaced.
            if spoken_language.is_some() && !whisper_language.is_english() {
                PathBuf::from(MULTILINGUAL_WHISPER_MODEL)
            } else {
                PathBuf::from(DEFAULT_WHISPER_MODEL)
            }
        });
    if !whisper_language.is_english() && is_english_only_model_name(&whisper_model) {
        // Caught here, before any model or device starts: whisper.cpp would
        // otherwise quietly transcribe the other language as English.
        return Err(ProfileError::EnglishOnlyWhisperModel {
            language: whisper_language.code().to_owned(),
            model: whisper_model,
        });
    }
    // A voice chosen with --tts-model always uses its own config file, so an
    // environment config left over for another voice cannot be paired with it.
    let (tts_model, tts_config) = match (&options.tts_model, &chosen_voice) {
        (_, Some(voice)) => (
            voice.model.clone(),
            PathBuf::from(format!("{}.json", voice.model.display())),
        ),
        (Some(model), None) => (
            model.clone(),
            PathBuf::from(format!("{}.json", model.display())),
        ),
        (None, None) => {
            let model = environment
                .tts_model
                .unwrap_or_else(|| PathBuf::from(DEFAULT_HAL_MODEL));
            let config = environment
                .tts_config
                .unwrap_or_else(|| PathBuf::from(format!("{}.json", model.display())));
            (model, config)
        }
    };
    let voice_persona = crate::think::persona::persona_path_for_voice(&tts_model);
    let piper = PiperConfig::new(
        environment
            .tts_command
            .unwrap_or_else(|| OsString::from(DEFAULT_PIPER_COMMAND)),
        tts_model,
        tts_config,
    );
    let camera_backend = match environment.camera_backend {
        Some(value) => CameraBackendSelection::parse(&value)?,
        None => defaults.camera_backend,
    };
    Ok(ResolvedVoiceProfile {
        profile: options.profile,
        input,
        microphone: options.audio_input.clone().or(environment.microphone),
        audio_output: options.audio_output.clone().or(environment.audio_output),
        whisper_model,
        whisper_language,
        piper,
        voice_persona,
        model,
        ollama,
        camera_backend,
        pipeline,
        backend,
        require_camera: defaults.require_camera,
        headset_detection: options.headset.unwrap_or_default(),
        headset: None,
        chosen_voice,
    })
}

/// The voice for `--language`/`--region`/`--voice-name`, read from the
/// installed voices. With `--tts-model`, `--language` only sets what Whisper
/// listens for; `--region` and `--voice-name` would be a second voice choice.
fn choose_voice(
    options: &VoiceLaunchOptions,
    voices_dir: Option<&Path>,
) -> Result<Option<InstalledVoice>, ProfileError> {
    let by_region_or_name = options.region.is_some() || options.voice_name.is_some();
    if options.tts_model.is_some() {
        return if by_region_or_name {
            Err(ProfileError::TwoVoiceChoices)
        } else {
            Ok(None)
        };
    }
    if options.language.is_none() && !by_region_or_name {
        return Ok(None);
    }
    let request = VoiceRequest {
        language: options
            .language
            .as_ref()
            .map(|language| language.code().to_owned()),
        region: options.region.clone(),
        name: options.voice_name.clone(),
    };
    let directory = voices_dir.unwrap_or(Path::new(DEFAULT_VOICES_DIR));
    match voices::choose(&request, &voices::installed(directory)) {
        VoiceChoice::Chosen(voice) => Ok(Some(voice)),
        unresolved => Err(ProfileError::VoiceChoice(Box::new(unresolved))),
    }
}

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error(
        "--input buttons requires --input-device <selected /dev/input path>; run --input-devices first"
    )]
    MissingButtonDevice,
    #[error("--input-device is meaningful only with --input buttons")]
    TerminalDevicePath,
    #[error("INDEPENDENCE_CAMERA_BACKEND must be `v4l2` or `rpicam-still`, not `{0}")]
    InvalidCameraBackend(String),
    #[error("unknown backend `{0}`; use `ollama`, `hailo-vlm`, or `fixture`")]
    InvalidBackend(String),
    #[error("model name must not be empty")]
    EmptyModel,
    #[error("invalid local Ollama configuration: {0}")]
    Ollama(#[source] ThinkError),
    #[error("INDEPENDENCE_WHISPER_LANGUAGE: {0}")]
    InvalidWhisperLanguage(String),
    #[error(
        "Whisper language `{language}` needs a multilingual model, but {} is English-only. Download ggml-base.bin and pass --whisper-model (or set INDEPENDENCE_WHISPER_MODEL)",
        model.display()
    )]
    EnglishOnlyWhisperModel { language: String, model: PathBuf },
    /// `--language`/`--region`/`--voice-name` did not single out one voice.
    /// Kept as data: it is the question to ask ("Spain or Mexico?").
    #[error("{0}")]
    VoiceChoice(Box<VoiceChoice>),
    #[error("--tts-model already chooses a voice file; use it or --region/--voice-name, not both")]
    TwoVoiceChoices,
}

#[cfg(test)]
mod tests {
    use super::{
        CameraBackendSelection, EnvironmentOverrides, ResolvedVoiceInput, defaults_for,
        resolve_with_environment,
    };
    use crate::{
        headset::DetectedHeadset,
        launch::{
            HardwareProfile, HeadsetDetection, ModelBackend, VoiceInputMode, VoiceLaunchOptions,
            VoicePipeline,
        },
    };

    #[test]
    fn a_headset_takes_the_audio_directions_that_were_not_chosen() {
        let mut resolved = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(resolved.headset_detection, HeadsetDetection::Auto);
        let audio = resolved.apply_headset(DetectedHeadset::earpods_for_test());
        assert!(audio.microphone && audio.earphones);
        assert_eq!(
            resolved.microphone.as_deref(),
            Some("alsa:plughw:CARD=EarPods,DEV=0")
        );
        assert_eq!(
            resolved.audio_output.as_deref(),
            Some("alsa:plughw:CARD=EarPods,DEV=0")
        );
        assert!(resolved.headset.is_some());
        // The keyboard/terminal input choice is not replaced; the buttons are
        // added beside it at startup.
        assert!(matches!(resolved.input, ResolvedVoiceInput::Terminal));
    }

    #[test]
    fn explicit_audio_choices_win_over_a_headset() {
        let mut resolved = resolve_with_environment(
            &VoiceLaunchOptions {
                audio_output: Some("alsa:usb-speaker".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                microphone: Some("alsa:environment-microphone".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        let audio = resolved.apply_headset(DetectedHeadset::earpods_for_test());
        assert!(!audio.microphone && !audio.earphones);
        assert_eq!(
            resolved.microphone.as_deref(),
            Some("alsa:environment-microphone")
        );
        assert_eq!(resolved.audio_output.as_deref(), Some("alsa:usb-speaker"));
    }

    #[test]
    fn headset_detection_follows_the_option() {
        let resolved = resolve_with_environment(
            &VoiceLaunchOptions {
                headset: Some(HeadsetDetection::Off),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(resolved.headset_detection, HeadsetDetection::Off);
        assert!(resolved.headset.is_none());
    }

    #[test]
    fn the_laptop_default_is_the_mixture_of_experts_vision_model() {
        // About 20 GB, but it reads only its ~3B active weights per token,
        // so on the laptop it writes as fast as the 4B model did.
        let defaults = defaults_for(None);
        assert_eq!(defaults.model, "qwen3-vl:30b-a3b-instruct");
        assert_eq!(defaults.backend, ModelBackend::Ollama);
    }

    #[test]
    fn pi_defaults_select_hardware_and_text_model_without_claiming_capabilities() {
        let defaults = defaults_for(Some(HardwareProfile::RaspberryPi));
        assert_eq!(defaults.input, VoiceInputMode::Buttons);
        assert_eq!(defaults.model, "gemma3:1b");
        assert_eq!(defaults.backend, ModelBackend::Ollama);
        assert_eq!(defaults.camera_backend, CameraBackendSelection::RpiCamStill);
    }

    #[test]
    fn hailo_pi_profile_selects_the_local_bridge_but_not_its_capabilities() {
        let defaults = defaults_for(Some(HardwareProfile::RaspberryPiHailo));
        assert_eq!(defaults.input, VoiceInputMode::Buttons);
        assert_eq!(defaults.model, "qwen3-vl:2b-instruct");
        assert_eq!(defaults.backend, ModelBackend::HailoVlm);
        assert_eq!(defaults.camera_backend, CameraBackendSelection::RpiCamStill);

        let resolved = resolve_with_environment(
            &VoiceLaunchOptions {
                profile: Some(HardwareProfile::RaspberryPiHailo),
                input_device: Some("/dev/input/by-id/hailo-buttons".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(resolved.backend, ModelBackend::HailoVlm);
        assert_eq!(resolved.model, "qwen3-vl:2b-instruct");
        assert_eq!(
            resolved.ollama,
            Some(
                crate::think::OllamaConfig::new("http://127.0.0.1:11435", "qwen3-vl:2b-instruct")
                    .unwrap()
            )
        );
        assert!(
            resolved.require_camera,
            "the Hailo Pi profile needs its camera"
        );
    }

    #[test]
    fn laptop_voice_does_not_require_a_camera() {
        let resolved = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert!(
            !resolved.require_camera,
            "a laptop may run voice without a camera"
        );
    }

    #[test]
    fn defaults_keep_english_whisper_and_the_hal_voice() {
        let resolved = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(resolved.whisper_language.code(), "en");
        assert_eq!(
            resolved.whisper_model,
            std::path::Path::new("local-data/whisper/ggml-base.en.bin")
        );
        assert_eq!(
            resolved.piper.model_path(),
            std::path::Path::new("local-data/piper/hal/hal.onnx")
        );
        assert_eq!(
            resolved.piper.config_path(),
            std::path::Path::new("local-data/piper/hal/hal.onnx.json")
        );
        assert_eq!(
            resolved.voice_persona,
            std::path::Path::new("local-data/piper/hal/hal.persona.txt")
        );
    }

    #[test]
    fn tts_model_flag_brings_its_own_config_and_beats_the_environment() {
        let options = VoiceLaunchOptions {
            tts_model: Some("voices/es_MX-claude-high.onnx".into()),
            ..VoiceLaunchOptions::default()
        };
        let resolved = resolve_with_environment(
            &options,
            EnvironmentOverrides {
                // As the Pi launcher used to set: HAL's config must not be
                // paired with the Spanish voice.
                tts_model: Some("hal/hal.onnx".into()),
                tts_config: Some("hal/hal.onnx.json".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(
            resolved.piper.model_path(),
            std::path::Path::new("voices/es_MX-claude-high.onnx")
        );
        assert_eq!(
            resolved.piper.config_path(),
            std::path::Path::new("voices/es_MX-claude-high.onnx.json")
        );
        assert_eq!(
            resolved.voice_persona,
            std::path::Path::new("voices/es_MX-claude-high.persona.txt"),
            "the persona follows the chosen voice, like its config"
        );
    }

    #[test]
    fn whisper_language_and_model_come_from_flags_then_environment() {
        let from_environment = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides {
                whisper_model: Some("whisper/ggml-base.bin".into()),
                whisper_language: Some("auto".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(from_environment.whisper_language.code(), "auto");
        assert_eq!(
            from_environment.whisper_model,
            std::path::Path::new("whisper/ggml-base.bin")
        );

        let options = VoiceLaunchOptions {
            whisper_model: Some("whisper/ggml-small.bin".into()),
            whisper_language: Some(crate::dictation::WhisperLanguage::parse("es").unwrap()),
            ..VoiceLaunchOptions::default()
        };
        let from_flags = resolve_with_environment(
            &options,
            EnvironmentOverrides {
                whisper_model: Some("whisper/ggml-base.bin".into()),
                whisper_language: Some("auto".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(from_flags.whisper_language.code(), "es");
        assert_eq!(
            from_flags.whisper_model,
            std::path::Path::new("whisper/ggml-small.bin")
        );

        let invalid = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides {
                whisper_language: Some("klingon".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap_err();
        assert!(invalid.to_string().contains("klingon"));
    }

    #[test]
    fn another_language_with_an_english_only_whisper_model_fails_at_launch() {
        for language in ["es", "auto"] {
            let options = VoiceLaunchOptions {
                whisper_language: Some(crate::dictation::WhisperLanguage::parse(language).unwrap()),
                ..VoiceLaunchOptions::default()
            };
            let error = resolve_with_environment(&options, EnvironmentOverrides::default())
                .unwrap_err()
                .to_string();
            assert!(error.contains("English-only"), "{error}");
            assert!(error.contains("ggml-base.bin"), "{error}");
        }
    }

    /// Resolves with the fake laptop voices (`voices::tests::laptop_voices`).
    fn resolve_with_voices(
        options: VoiceLaunchOptions,
        environment: EnvironmentOverrides,
    ) -> (
        tempfile::TempDir,
        Result<super::ResolvedVoiceProfile, super::ProfileError>,
    ) {
        let voices = crate::voices::tests::laptop_voices();
        let environment = EnvironmentOverrides {
            voices_dir: Some(voices.path().to_path_buf()),
            ..environment
        };
        let resolved = resolve_with_environment(&options, environment);
        (voices, resolved)
    }

    fn language(code: &str) -> Option<crate::dictation::WhisperLanguage> {
        Some(crate::dictation::WhisperLanguage::parse(code).unwrap())
    }

    #[test]
    fn language_and_region_choose_the_voice_and_a_whisper_model_that_understands_it() {
        let (voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                language: language("es"),
                region: Some("MX".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                // A launch choice beats the environment.
                whisper_language: Some("en".into()),
                tts_model: Some("from-environment.onnx".into()),
                tts_config: Some("from-environment.onnx.json".into()),
                ..EnvironmentOverrides::default()
            },
        );
        let resolved = resolved.unwrap();
        let model = voices
            .path()
            .join("es_MX-claude-high/es_MX-claude-high.onnx");
        assert_eq!(resolved.piper.model_path(), model);
        assert_eq!(
            resolved.piper.config_path(),
            voices
                .path()
                .join("es_MX-claude-high/es_MX-claude-high.onnx.json")
        );
        assert_eq!(
            resolved.voice_persona,
            voices
                .path()
                .join("es_MX-claude-high/es_MX-claude-high.persona.txt")
        );
        assert_eq!(resolved.whisper_language.code(), "es");
        assert_eq!(
            resolved.whisper_model,
            std::path::Path::new("local-data/whisper/ggml-base.bin")
        );
        assert_eq!(resolved.chosen_voice.unwrap().name(), "es_MX-claude-high");
    }

    #[test]
    fn an_ambiguous_language_is_a_question_not_a_guess() {
        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                language: language("es"),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        );
        let error = resolved.unwrap_err();
        assert!(matches!(
            &error,
            super::ProfileError::VoiceChoice(choice)
                if matches!(**choice, crate::voices::VoiceChoice::Ask {
                    detail: crate::voices::Detail::Region,
                    ..
                })
        ));
        assert!(error.to_string().contains("--region ES or --region MX"));
    }

    #[test]
    fn whisper_language_and_model_flags_still_win_over_the_chosen_language() {
        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                language: language("es"),
                region: Some("ES".into()),
                whisper_language: language("auto"),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        );
        let resolved = resolved.unwrap();
        assert_eq!(resolved.whisper_language.code(), "auto");
        assert_eq!(
            resolved.whisper_model,
            std::path::Path::new("local-data/whisper/ggml-base.bin")
        );

        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                language: language("es"),
                region: Some("ES".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                whisper_model: Some("my/ggml-small.bin".into()),
                ..EnvironmentOverrides::default()
            },
        );
        assert_eq!(
            resolved.unwrap().whisper_model,
            std::path::Path::new("my/ggml-small.bin")
        );
    }

    #[test]
    fn a_voice_name_sets_the_language_from_the_voice() {
        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                voice_name: Some("patrick-stewart".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                whisper_language: Some("es".into()),
                ..EnvironmentOverrides::default()
            },
        );
        let resolved = resolved.unwrap();
        assert_eq!(resolved.whisper_language.code(), "en");
        assert_eq!(
            resolved.whisper_model,
            std::path::Path::new("local-data/whisper/ggml-base.en.bin")
        );
    }

    #[test]
    fn tts_model_with_a_language_sets_only_whisper_and_with_a_region_is_refused() {
        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                language: language("es"),
                tts_model: Some("my-voice.onnx".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        );
        let resolved = resolved.unwrap();
        assert_eq!(
            resolved.piper.model_path(),
            std::path::Path::new("my-voice.onnx")
        );
        assert_eq!(resolved.whisper_language.code(), "es");
        assert!(resolved.chosen_voice.is_none());

        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions {
                region: Some("MX".into()),
                tts_model: Some("my-voice.onnx".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        );
        assert!(matches!(
            resolved.unwrap_err(),
            super::ProfileError::TwoVoiceChoices
        ));
    }

    #[test]
    fn without_voice_options_nothing_changes() {
        let (_voices, resolved) = resolve_with_voices(
            VoiceLaunchOptions::default(),
            EnvironmentOverrides::default(),
        );
        let resolved = resolved.unwrap();
        assert!(resolved.chosen_voice.is_none());
        assert_eq!(
            resolved.piper.model_path(),
            std::path::Path::new("local-data/piper/hal/hal.onnx")
        );
        assert_eq!(resolved.whisper_language.code(), "en");
    }

    #[test]
    fn text_only_pi_profile_does_not_require_a_camera() {
        assert!(!defaults_for(Some(HardwareProfile::RaspberryPi)).require_camera);
    }

    #[test]
    fn hailo_endpoint_override_is_specific_and_still_loopback_validated() {
        let options = VoiceLaunchOptions {
            profile: Some(HardwareProfile::RaspberryPiHailo),
            input_device: Some("/dev/input/by-id/hailo-buttons".into()),
            ..VoiceLaunchOptions::default()
        };
        let resolved = resolve_with_environment(
            &options,
            EnvironmentOverrides {
                hailo_vlm_url: Some("http://127.0.0.1:11500".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(
            resolved.ollama,
            Some(
                crate::think::OllamaConfig::new("http://127.0.0.1:11500", "qwen3-vl:2b-instruct")
                    .unwrap()
            )
        );

        let error = resolve_with_environment(
            &options,
            EnvironmentOverrides {
                hailo_vlm_url: Some("http://192.0.2.10:11500".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("loopback"));
    }

    #[test]
    fn explicit_audio_selections_beat_environment_and_profile_defaults() {
        let options = VoiceLaunchOptions {
            profile: Some(HardwareProfile::RaspberryPi),
            input: Some(VoiceInputMode::Buttons),
            input_device: Some("/dev/input/by-id/button-kbd".into()),
            audio_input: Some("alsa:usb-microphone".into()),
            audio_output: Some("alsa:usb-speaker".into()),
            ..VoiceLaunchOptions::default()
        };
        let resolved = resolve_with_environment(
            &options,
            EnvironmentOverrides {
                microphone: Some("alsa:default-microphone".into()),
                audio_output: Some("alsa:default".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.audio_output.as_deref(), Some("alsa:usb-speaker"));
        assert_eq!(resolved.microphone.as_deref(), Some("alsa:usb-microphone"));
        assert!(matches!(resolved.input, ResolvedVoiceInput::Buttons(_)));
    }

    #[test]
    fn pi_profile_requires_explicit_button_device() {
        let error = resolve_with_environment(
            &VoiceLaunchOptions {
                profile: Some(HardwareProfile::RaspberryPi),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("--input-device"));
    }

    #[test]
    fn profile_resolves_a_model_without_declaring_its_capabilities() {
        let options = VoiceLaunchOptions::default();
        let resolved = resolve_with_environment(
            &options,
            EnvironmentOverrides {
                ollama_model: Some("a-verified-vision-model".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.model, "a-verified-vision-model");
        assert!(resolved.ollama.is_some());
    }

    #[test]
    fn explicit_model_and_pipeline_are_not_part_of_the_hardware_profile() {
        let resolved = resolve_with_environment(
            &VoiceLaunchOptions {
                model: Some("my-local-model".into()),
                pipeline: Some(VoicePipeline::AudioToAudio),
                backend: Some(ModelBackend::Fixture),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(resolved.model, "my-local-model");
        assert_eq!(resolved.pipeline, VoicePipeline::AudioToAudio);
        assert_eq!(resolved.backend, ModelBackend::Fixture);
        assert!(resolved.ollama.is_none());
    }

    #[test]
    fn backend_precedence_is_cli_then_environment_then_ollama_default() {
        let explicit = resolve_with_environment(
            &VoiceLaunchOptions {
                pipeline: Some(VoicePipeline::AudioToAudio),
                backend: Some(ModelBackend::Fixture),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                backend: Some("ollama".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(explicit.backend, ModelBackend::Fixture);

        let from_environment = resolve_with_environment(
            &VoiceLaunchOptions {
                pipeline: Some(VoicePipeline::AudioToAudio),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                backend: Some("fixture".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(from_environment.backend, ModelBackend::Fixture);

        let default_backend = resolve_with_environment(
            &VoiceLaunchOptions {
                pipeline: Some(VoicePipeline::AudioToAudio),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(default_backend.backend, ModelBackend::Ollama);
        assert!(default_backend.ollama.is_some());

        let invalid = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides {
                backend: Some("some-future-backend".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap_err();
        assert!(invalid.to_string().contains("unknown backend"));
    }

    #[test]
    fn profile_defers_fixture_pipeline_support_to_runtime() {
        let resolved = resolve_with_environment(
            &VoiceLaunchOptions {
                backend: Some(ModelBackend::Fixture),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides::default(),
        )
        .unwrap();
        assert_eq!(resolved.backend, ModelBackend::Fixture);
        assert_eq!(resolved.pipeline, VoicePipeline::TranscribeAndSpeak);
        assert!(resolved.ollama.is_none());
    }

    #[test]
    fn generic_model_environment_beats_legacy_ollama_model() {
        let resolved = resolve_with_environment(
            &VoiceLaunchOptions::default(),
            EnvironmentOverrides {
                model: Some("generic-selected-model".into()),
                ollama_model: Some("legacy-ollama-model".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(resolved.model, "generic-selected-model");
        assert_eq!(
            resolved.ollama.as_ref().unwrap().model(),
            "generic-selected-model"
        );

        let explicit = resolve_with_environment(
            &VoiceLaunchOptions {
                model: Some("command-line-model".into()),
                ..VoiceLaunchOptions::default()
            },
            EnvironmentOverrides {
                model: Some("generic-selected-model".into()),
                ollama_model: Some("legacy-ollama-model".into()),
                ..EnvironmentOverrides::default()
            },
        )
        .unwrap();
        assert_eq!(explicit.model, "command-line-model");
    }
}
