//! Headset profiles: known headsets that voice mode uses when they are
//! plugged in at startup.
//!
//! This is configuration data, like the hardware profiles, not a plugin
//! system.  A profile says how to recognise a headset (its USB vendor and
//! product IDs), which of its keys does what, and which mixer control is its
//! volume.  Detection only reads files Linux already exposes (`/proc/asound`
//! and `/sys/class/input`); it opens no microphone, speaker, or input device.
//!
//! Independence owns: recognising the headset, routing voice mode's audio and
//! buttons to it, and stepping its volume.  Linux owns the devices themselves
//! (ALSA for sound and the volume control, evdev for the buttons).

use std::{
    fs,
    path::{Path, PathBuf},
};

use evdev::KeyCode;
use thiserror::Error;
use tokio::sync::mpsc::Sender;

use crate::{
    launch::HeadsetDetection,
    listen::{
        controls::{CombinedInputSource, VoiceInputEvent, VoiceInputSource},
        evdev::{ButtonMap, EvdevButtonInputSource, TalkMode},
    },
    profile::ResolvedVoiceProfile,
    speak,
};

/// One headset Independence knows how to use.
#[derive(Debug, PartialEq, Eq)]
pub struct HeadsetProfile {
    /// Shown on screen at startup.
    pub label: &'static str,
    /// USB IDs as Linux prints them: four lowercase hex digits each.
    usb_vendor: &'static str,
    usb_product: &'static str,
    pub buttons: ButtonMap,
    /// The ALSA mixer control that sets the earphones' volume.
    volume_control: &'static str,
}

/// Apple's EarPods with a USB-C plug. Linux sees a USB sound card named
/// "EarPods" plus a small button device with play/pause and volume keys.
/// The middle button reports a press and a release, but the microphone
/// records silence while it is held (tested 2026-12-06: every held recording
/// failed the silence check; like Apple's wired remotes, the button appears
/// to share the microphone's wire). So it is click to start, click to send.
pub const APPLE_EARPODS_USB_C: HeadsetProfile = HeadsetProfile {
    label: "Apple EarPods (USB-C)",
    usb_vendor: "05ac",
    usb_product: "110b",
    buttons: ButtonMap {
        name: "EarPods buttons",
        talk: KeyCode::KEY_PLAYPAUSE,
        talk_mode: TalkMode::Click,
        photo: None,
        cancel: None,
        volume_up: Some(KeyCode::KEY_VOLUMEUP),
        volume_down: Some(KeyCode::KEY_VOLUMEDOWN),
    },
    volume_control: "Headset",
};

const KNOWN_HEADSETS: &[HeadsetProfile] = &[APPLE_EARPODS_USB_C];

/// A known headset found at startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedHeadset {
    pub profile: &'static HeadsetProfile,
    /// The ALSA card's short name (`EarPods`), used to name its devices.
    card_id: String,
    /// The buttons' input node, preferring its `/dev/input/by-path` name,
    /// which stays the same while the headset is in the same USB port. (The
    /// `by-id` name is avoided because it contains the headset's serial
    /// number.) `None` when the sound card was found but not the buttons.
    pub button_device: Option<PathBuf>,
}

impl DetectedHeadset {
    /// The headset's sound card as an Independence audio device ID, the
    /// same form `--audio-devices` and `--audio-input-devices` list.
    pub fn audio_device_id(&self) -> String {
        format!("alsa:plughw:CARD={},DEV=0", self.card_id)
    }

    /// The EarPods as detection would report them, for other modules' tests.
    #[cfg(test)]
    pub(crate) fn earpods_for_test() -> Self {
        Self {
            profile: &APPLE_EARPODS_USB_C,
            card_id: "EarPods".into(),
            button_device: Some("/dev/input/by-path/test-usb-event".into()),
        }
    }
}

/// Looks for a known headset in the running system.
pub fn detect() -> Option<DetectedHeadset> {
    detect_in(
        Path::new("/proc/asound"),
        Path::new("/sys/class/input"),
        Path::new("/dev/input"),
    )
}

/// Voice startup, before any audio device opens: looks for a known headset
/// (unless `--headset off`), uses it for the audio directions that were not
/// chosen explicitly, and shows what is used. Without one, nothing changes.
pub(crate) fn use_detected_headset(resolved: &mut ResolvedVoiceProfile) {
    if resolved.headset_detection == HeadsetDetection::Off {
        return;
    }
    let Some(headset) = detect() else {
        return;
    };
    let label = headset.profile.label;
    let has_buttons = headset.button_device.is_some();
    let audio = resolved.apply_headset(headset);
    speak::process(
        "headset",
        headset_summary(label, audio.microphone, audio.earphones, has_buttons),
    );
}

/// Shown once the headset's buttons are open, so the person knows how its
/// talk button works.
fn announce_buttons(map: &ButtonMap) {
    let talk = match map.talk_mode {
        TalkMode::Hold => "hold the middle button to talk",
        TalkMode::Click => {
            "click the middle button to talk, click again to send; click while it answers to stop it"
        }
    };
    let volume = if map.volume_up.is_some() {
        "; + and - change the volume"
    } else {
        ""
    };
    speak::process("headset_controls", format!("{talk}{volume}"));
}

fn headset_summary(label: &str, microphone: bool, earphones: bool, buttons: bool) -> String {
    let parts: Vec<&str> = [
        (microphone, "microphone"),
        (earphones, "earphones"),
        (buttons, "buttons"),
    ]
    .into_iter()
    .filter_map(|(used, part)| used.then_some(part))
    .collect();
    match parts.as_slice() {
        [] => label.to_owned(),
        [only] => format!("{label}, using its {only}"),
        [first, last] => format!("{label}, using its {first} and {last}"),
        [first, second, last] => format!("{label}, using its {first}, {second} and {last}"),
        _ => unreachable!("three parts at most"),
    }
}

/// Adds the headset's buttons beside `primary` (the terminal or button
/// keyboard), which keeps working. If the buttons can't be opened, most often
/// because the permission rule isn't installed yet, voice mode carries on with
/// `primary` and says so. When the buttons are in use, the headset's volume
/// control is opened too, remembering its starting level.
pub(crate) fn add_headset_buttons(
    primary: Box<dyn VoiceInputSource>,
    headset: Option<&DetectedHeadset>,
    sender: Sender<VoiceInputEvent>,
) -> (Box<dyn VoiceInputSource>, Option<HeadsetVolume>) {
    let Some((headset, path)) =
        headset.and_then(|headset| Some((headset, headset.button_device.clone()?)))
    else {
        return (primary, None);
    };
    match EvdevButtonInputSource::open_with_map(path, headset.profile.buttons, sender) {
        Ok(buttons) => {
            announce_buttons(&headset.profile.buttons);
            let volume = match HeadsetVolume::open(headset) {
                Ok(volume) => Some(volume),
                Err(_) => {
                    speak::warning(
                        "headset_volume_unavailable",
                        "the headset volume control could not be opened",
                    );
                    None
                }
            };
            (
                Box::new(CombinedInputSource::new(vec![primary, Box::new(buttons)])),
                volume,
            )
        }
        Err(_) => {
            speak::warning(
                "headset_buttons_unavailable",
                "the headset buttons could not be opened",
            );
            (primary, None)
        }
    }
}

/// Detection over explicit roots, so tests can use a temporary directory.
fn detect_in(asound: &Path, sys_input: &Path, dev_input: &Path) -> Option<DetectedHeadset> {
    let mut cards = sorted_entries(asound, "card");
    cards.retain(|card| card.is_dir());
    for card in cards {
        let Some(usb_id) = read_trimmed(&card.join("usbid")) else {
            continue;
        };
        let Some(profile) = KNOWN_HEADSETS.iter().find(|profile| {
            usb_id.eq_ignore_ascii_case(&format!("{}:{}", profile.usb_vendor, profile.usb_product))
        }) else {
            continue;
        };
        let Some(card_id) = read_trimmed(&card.join("id")).filter(|id| is_safe_card_id(id)) else {
            continue;
        };
        return Some(DetectedHeadset {
            profile,
            card_id,
            button_device: find_button_device(profile, sys_input, dev_input),
        });
    }
    None
}

/// ALSA card IDs are short alphanumeric names; anything else is ignored so it
/// can never change the shape of the device string built from it.
fn is_safe_card_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn find_button_device(
    profile: &HeadsetProfile,
    sys_input: &Path,
    dev_input: &Path,
) -> Option<PathBuf> {
    let event = sorted_entries(sys_input, "event")
        .into_iter()
        .find(|event| {
            let id = event.join("device").join("id");
            read_trimmed(&id.join("vendor"))
                .is_some_and(|vendor| vendor.eq_ignore_ascii_case(profile.usb_vendor))
                && read_trimmed(&id.join("product"))
                    .is_some_and(|product| product.eq_ignore_ascii_case(profile.usb_product))
        })?;
    let node = dev_input.join(event.file_name()?);
    Some(stable_path_for(&node, &dev_input.join("by-path")).unwrap_or(node))
}

/// The `by-path` link that points at `node`, if there is one.
fn stable_path_for(node: &Path, by_path: &Path) -> Option<PathBuf> {
    let target = fs::canonicalize(node).ok()?;
    sorted_entries(by_path, "")
        .into_iter()
        .filter(|link| {
            link.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with("-event"))
        })
        .find(|link| fs::canonicalize(link).is_ok_and(|resolved| resolved == target))
}

fn sorted_entries(directory: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
        .collect();
    // card10 after card9, event10 after event9.
    paths.sort_by_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let number: Option<u32> = name.trim_start_matches(prefix).parse().ok();
        (number.unwrap_or(u32::MAX), name)
    });
    paths
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// Which way a volume button asks to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeDirection {
    Up,
    Down,
}

/// The headset's own volume (its ALSA mixer control), stepped by its + and −
/// buttons. It remembers the level from startup and puts it back when
/// dropped, so a session's changes are not left behind.
pub struct HeadsetVolume {
    card_id: String,
    control: &'static str,
    min: i64,
    max: i64,
    original: i64,
    changed: bool,
}

impl HeadsetVolume {
    pub fn open(headset: &DetectedHeadset) -> Result<Self, VolumeError> {
        let card_id = headset.card_id.clone();
        let control = headset.profile.volume_control;
        let (min, max, original) = with_control(&card_id, control, |selem| {
            let (min, max) = selem.get_playback_volume_range();
            let current = selem.get_playback_volume(alsa::mixer::SelemChannelId::mono())?;
            Ok((min, max, current))
        })?;
        if max <= min {
            return Err(VolumeError::NoRange);
        }
        Ok(Self {
            card_id,
            control,
            min,
            max,
            original,
            changed: false,
        })
    }

    /// Moves one step and returns the new level as a percentage. The current
    /// level is read first, so a change made elsewhere (a desktop slider) is
    /// respected.
    pub fn step(&mut self, direction: VolumeDirection) -> Result<u8, VolumeError> {
        let (min, max) = (self.min, self.max);
        let level = with_control(&self.card_id, self.control, |selem| {
            let current = selem.get_playback_volume(alsa::mixer::SelemChannelId::mono())?;
            let next = next_level(current, min, max, direction);
            if next != current {
                selem.set_playback_volume_all(next)?;
            }
            Ok(next)
        })?;
        self.changed |= level != self.original;
        Ok(percent(level, min, max))
    }

    fn restore(&mut self) -> Result<(), VolumeError> {
        if !self.changed {
            return Ok(());
        }
        let original = self.original;
        with_control(&self.card_id, self.control, |selem| {
            selem.set_playback_volume_all(original)
        })?;
        self.changed = false;
        Ok(())
    }
}

impl Drop for HeadsetVolume {
    fn drop(&mut self) {
        // Best effort: a headset unplugged before exit has nothing to restore.
        if self.restore().is_err() {
            tracing::warn!(
                target: "process",
                event = "headset_volume_restore_failed",
                "headset volume"
            );
        }
    }
}

/// Opens the card's mixer for one operation. Opening per operation keeps no
/// ALSA handle alive between button presses.
fn with_control<T>(
    card_id: &str,
    control: &str,
    operation: impl FnOnce(&alsa::mixer::Selem<'_>) -> Result<T, alsa::Error>,
) -> Result<T, VolumeError> {
    let mixer = alsa::mixer::Mixer::new(&format!("hw:{card_id}"), false)?;
    let selem = mixer
        .find_selem(&alsa::mixer::SelemId::new(control, 0))
        .filter(alsa::mixer::Selem::has_playback_volume)
        .ok_or(VolumeError::NoControl)?;
    Ok(operation(&selem)?)
}

/// About 20 presses from silent to full. On the EarPods (0–120, 0.5 dB per
/// unit) that is 6 units, 3 dB, close to one press of the desktop's volume
/// keys at a normal listening level.
fn next_level(current: i64, min: i64, max: i64, direction: VolumeDirection) -> i64 {
    let step = ((max - min) / 20).max(1);
    match direction {
        VolumeDirection::Up => (current + step).min(max),
        VolumeDirection::Down => (current - step).max(min),
    }
}

fn percent(level: i64, min: i64, max: i64) -> u8 {
    let span = (max - min).max(1);
    (((level - min) * 100 + span / 2) / span).clamp(0, 100) as u8
}

#[derive(Debug, Error)]
pub enum VolumeError {
    #[error("could not use the headset's volume control: {0}")]
    Alsa(#[from] alsa::Error),
    #[error("the headset has no volume control Independence knows")]
    NoControl,
    #[error("the headset's volume control has no usable range")]
    NoRange,
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::symlink, path::Path};

    use super::{
        APPLE_EARPODS_USB_C, VolumeDirection, detect_in, headset_summary, is_safe_card_id,
        next_level, percent,
    };

    #[test]
    fn the_startup_line_names_what_is_used() {
        assert_eq!(
            headset_summary("Apple EarPods (USB-C)", true, true, true),
            "Apple EarPods (USB-C), using its microphone, earphones and buttons"
        );
        assert_eq!(
            headset_summary("Apple EarPods (USB-C)", false, true, true),
            "Apple EarPods (USB-C), using its earphones and buttons"
        );
        assert_eq!(
            headset_summary("Apple EarPods (USB-C)", true, false, false),
            "Apple EarPods (USB-C), using its microphone"
        );
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A fake system with the laptop's own card, the EarPods as card 2, the
    /// keyboard as event10 and the EarPods buttons as event14.
    fn fake_system(root: &Path, earpods: bool) {
        write(&root.join("asound/card1/id"), "Generic_1\n");
        let input = root.join("input");
        write(&input.join("event10/device/id/vendor"), "32ac\n");
        write(&input.join("event10/device/id/product"), "0012\n");
        fs::create_dir_all(root.join("dev/by-path")).unwrap();
        fs::write(root.join("dev/event10"), "").unwrap();
        if earpods {
            write(&root.join("asound/card2/id"), "EarPods\n");
            write(&root.join("asound/card2/usbid"), "05ac:110b\n");
            write(&input.join("event14/device/id/vendor"), "05ac\n");
            write(&input.join("event14/device/id/product"), "110b\n");
            fs::write(root.join("dev/event14"), "").unwrap();
            symlink(
                root.join("dev/event14"),
                root.join("dev/by-path/pci-0000:c1:00.3-usb-0:1:2.3-event"),
            )
            .unwrap();
        }
    }

    #[test]
    fn finds_the_earpods_card_and_buttons() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fake_system(root, true);

        let headset = detect_in(&root.join("asound"), &root.join("input"), &root.join("dev"))
            .expect("the EarPods are plugged in");
        assert_eq!(headset.profile, &APPLE_EARPODS_USB_C);
        assert_eq!(headset.audio_device_id(), "alsa:plughw:CARD=EarPods,DEV=0");
        assert_eq!(
            headset.button_device.unwrap(),
            root.join("dev/by-path/pci-0000:c1:00.3-usb-0:1:2.3-event")
        );
    }

    #[test]
    fn no_known_headset_means_none() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fake_system(root, false);
        assert!(detect_in(&root.join("asound"), &root.join("input"), &root.join("dev")).is_none());
    }

    #[test]
    fn a_card_without_its_buttons_is_still_used_for_audio() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fake_system(root, true);
        fs::remove_dir_all(root.join("input/event14")).unwrap();

        let headset =
            detect_in(&root.join("asound"), &root.join("input"), &root.join("dev")).unwrap();
        assert!(headset.button_device.is_none());
    }

    #[test]
    fn without_a_stable_link_the_event_node_is_used() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fake_system(root, true);
        fs::remove_dir_all(root.join("dev/by-path")).unwrap();

        let headset =
            detect_in(&root.join("asound"), &root.join("input"), &root.join("dev")).unwrap();
        assert_eq!(headset.button_device.unwrap(), root.join("dev/event14"));
    }

    #[test]
    fn an_odd_card_name_is_not_used_in_a_device_string() {
        assert!(is_safe_card_id("EarPods"));
        assert!(is_safe_card_id("Generic_1"));
        assert!(!is_safe_card_id("Ear,Pods"));
        assert!(!is_safe_card_id("EarPods:DEV=1"));
        assert!(!is_safe_card_id(""));

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fake_system(root, true);
        write(&root.join("asound/card2/id"), "Ear,Pods\n");
        assert!(detect_in(&root.join("asound"), &root.join("input"), &root.join("dev")).is_none());
    }

    /// Hardware check, run by hand with the headset plugged in:
    /// `cargo test real_headset -- --ignored --nocapture`. It only reads:
    /// detection, and the volume control's range and current level.
    #[test]
    #[ignore = "needs a real headset plugged in"]
    fn real_headset_is_detected_and_its_volume_can_be_read() {
        let headset = super::detect().expect("plug in a known headset first");
        println!(
            "{}: audio {}, buttons {}",
            headset.profile.label,
            headset.audio_device_id(),
            if headset.button_device.is_some() {
                "found"
            } else {
                "not found"
            }
        );
        let volume = super::HeadsetVolume::open(&headset).expect("the volume control opens");
        println!(
            "volume {}% (range {}..{})",
            percent(volume.original, volume.min, volume.max),
            volume.min,
            volume.max
        );
    }

    #[test]
    fn volume_steps_stop_at_the_ends() {
        // The EarPods' range: 0 to 120, so a step is 6.
        assert_eq!(next_level(73, 0, 120, VolumeDirection::Up), 79);
        assert_eq!(next_level(73, 0, 120, VolumeDirection::Down), 67);
        assert_eq!(next_level(118, 0, 120, VolumeDirection::Up), 120);
        assert_eq!(next_level(120, 0, 120, VolumeDirection::Up), 120);
        assert_eq!(next_level(3, 0, 120, VolumeDirection::Down), 0);
        // A tiny range still moves.
        assert_eq!(next_level(2, 0, 5, VolumeDirection::Up), 3);
    }

    #[test]
    fn percent_matches_alsamixer() {
        assert_eq!(percent(73, 0, 120), 61);
        assert_eq!(percent(0, 0, 120), 0);
        assert_eq!(percent(120, 0, 120), 100);
    }
}
