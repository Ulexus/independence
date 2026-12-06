//! Linux evdev adapter for a physical button controller: a keyboard, or the
//! buttons of a known headset (see `crate::headset`).
//!
//! It reads Linux key events directly.  It deliberately does not translate a
//! keyboard layout, assemble text, or touch Crossterm/stdin.  Which key means
//! what comes from a `ButtonMap`.  The selected device is grabbed exclusively
//! while this adapter is active, so the same keys are not delivered to a local
//! console or the desktop as ordinary input.

use std::{
    collections::BTreeMap,
    fs, io,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use evdev::{EventSummary, KeyCode, raw_stream::RawDevice};
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use thiserror::Error;
use tokio::sync::mpsc::Sender;

use super::controls::{VoiceControlEvent, VoiceInputEvent, VoiceInputSource};

const RETRY_INTERVAL: Duration = Duration::from_millis(500);
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// The button-related keys a Linux input node advertises.  Listing reports
/// capabilities instead of guessing that every `/dev/input/event*` node is a
/// keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonCapabilities {
    pub enter: bool,
    pub photo: bool,
    pub cancel: bool,
}

impl ButtonCapabilities {
    fn from_device(device: &RawDevice) -> Self {
        let keys = device.supported_keys();
        Self {
            enter: keys.is_some_and(|keys| keys.contains(KeyCode::KEY_ENTER)),
            photo: keys.is_some_and(|keys| keys.contains(KeyCode::KEY_P)),
            cancel: keys.is_some_and(|keys| keys.contains(KeyCode::KEY_ESC)),
        }
    }

    fn supports_controller(self) -> bool {
        self.enter && self.photo && self.cancel
    }
}

/// How a device's talk key records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TalkMode {
    /// Hold to record, release to send (ENTER on a keyboard).
    Hold,
    /// Click to start, click again to send; a click while Independence is
    /// answering stops it. For headsets whose microphone is silent while a
    /// button is held (Apple's wired remotes share the microphone wire).
    Click,
}

/// Which Linux key means which control on one button device.  Only `talk` is
/// required; a device without a photo or cancel key leaves those to another
/// source (the terminal, for a headset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonMap {
    /// Shown in "button input lost/recovered" messages.
    pub name: &'static str,
    pub talk: KeyCode,
    pub talk_mode: TalkMode,
    pub photo: Option<KeyCode>,
    pub cancel: Option<KeyCode>,
    pub volume_up: Option<KeyCode>,
    pub volume_down: Option<KeyCode>,
}

impl ButtonMap {
    /// A keyboard used as the button controller (the Pi setup): ENTER to
    /// talk, P for a photo, Escape to cancel.
    pub const KEYBOARD: Self = Self {
        name: "Linux button keyboard",
        talk: KeyCode::KEY_ENTER,
        talk_mode: TalkMode::Hold,
        photo: Some(KeyCode::KEY_P),
        cancel: Some(KeyCode::KEY_ESC),
        volume_up: None,
        volume_down: None,
    };

    fn keys(&self) -> impl Iterator<Item = KeyCode> {
        [
            Some(self.talk),
            self.photo,
            self.cancel,
            self.volume_up,
            self.volume_down,
        ]
        .into_iter()
        .flatten()
    }

    /// Maps raw Linux evdev key values.  Values are specified by Linux input:
    /// press is `1`, release is `0`, and autorepeat is `2`.  Autorepeat is
    /// intentionally ignored so a held key cannot duplicate a talk, photo, or
    /// volume action.
    pub(crate) fn classify(&self, code: KeyCode, value: i32) -> Option<VoiceControlEvent> {
        match (value, self.talk_mode) {
            (1, TalkMode::Hold) if code == self.talk => Some(VoiceControlEvent::TalkPressed),
            (0, TalkMode::Hold) if code == self.talk => Some(VoiceControlEvent::TalkReleased),
            // A click acts on the press; its release means nothing.
            (1, TalkMode::Click) if code == self.talk => Some(VoiceControlEvent::TalkClicked),
            (_, TalkMode::Click) if code == self.talk => None,
            (value, _) => self.classify_other(code, value),
        }
    }

    fn classify_other(&self, code: KeyCode, value: i32) -> Option<VoiceControlEvent> {
        match value {
            1 if Some(code) == self.photo => Some(VoiceControlEvent::PhotoPressed),
            1 if Some(code) == self.cancel => Some(VoiceControlEvent::Cancel),
            1 if Some(code) == self.volume_up => Some(VoiceControlEvent::VolumeUp),
            1 if Some(code) == self.volume_down => Some(VoiceControlEvent::VolumeDown),
            _ => None,
        }
    }
}

/// Read-only inventory data for one Linux input node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputDeviceInfo {
    pub path: PathBuf,
    pub stable_path: Option<PathBuf>,
    pub name: Option<String>,
    pub physical_path: Option<String>,
    pub controls: Option<ButtonCapabilities>,
    pub access_error: Option<String>,
}

impl InputDeviceInfo {
    pub fn supports_controller(&self) -> bool {
        self.controls
            .is_some_and(ButtonCapabilities::supports_controller)
    }
}

/// Lists Linux event devices without grabbing one, reading events, opening a
/// microphone, or initializing models.  Inaccessible event nodes are shown as
/// such rather than silently treated as absent, which makes permission setup
/// diagnosable without running the application as root.
pub fn list_input_devices() -> Result<Vec<InputDeviceInfo>, InputDeviceError> {
    let mut stable_paths = stable_input_paths()?;
    let mut paths =
        fs::read_dir("/dev/input").map_err(|source| InputDeviceError::List { source })?;
    let mut devices = Vec::new();

    for entry in paths.by_ref() {
        let entry = entry.map_err(|source| InputDeviceError::List { source })?;
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if !file_name.starts_with("event") {
            continue;
        }

        let path = entry.path();
        let stable_path = stable_paths.remove(&canonical_or_self(&path));
        match RawDevice::open(&path) {
            Ok(device) => devices.push(InputDeviceInfo {
                path,
                stable_path,
                name: device.name().map(str::to_owned),
                physical_path: device.physical_path().map(str::to_owned),
                controls: Some(ButtonCapabilities::from_device(&device)),
                access_error: None,
            }),
            Err(error) => devices.push(InputDeviceInfo {
                path,
                stable_path,
                name: None,
                physical_path: None,
                controls: None,
                access_error: Some(error.to_string()),
            }),
        }
    }

    devices.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(devices)
}

fn stable_input_paths() -> Result<BTreeMap<PathBuf, PathBuf>, InputDeviceError> {
    let directory = Path::new("/dev/input/by-id");
    if !directory.exists() {
        return Ok(BTreeMap::new());
    }

    let entries =
        fs::read_dir(directory).map_err(|source| InputDeviceError::StablePaths { source })?;
    let mut result = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|source| InputDeviceError::StablePaths { source })?;
        let path = entry.path();
        let Ok(target) = fs::canonicalize(&path) else {
            continue;
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.contains("event") {
            result.entry(target).or_insert(path);
        }
    }
    Ok(result)
}

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// Owns one selected evdev device and its reader thread.
pub struct EvdevButtonInputSource {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl EvdevButtonInputSource {
    /// Opens and exclusively grabs the exact requested keyboard node before
    /// starting the worker.  This makes an incorrect path or permission
    /// problem a startup error; the application never falls back to terminal
    /// controls.
    pub fn open(path: PathBuf, sender: Sender<VoiceInputEvent>) -> Result<Self, InputDeviceError> {
        Self::open_with_map(path, ButtonMap::KEYBOARD, sender)
    }

    /// The same, for a device whose keys are described by `map`.
    pub fn open_with_map(
        path: PathBuf,
        map: ButtonMap,
        sender: Sender<VoiceInputEvent>,
    ) -> Result<Self, InputDeviceError> {
        let device = open_grabbed(&path, &map)?;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let thread = thread::Builder::new()
            .name("independence-evdev-buttons".to_owned())
            .spawn(move || run_reader(path, map, device, sender, worker_stop))
            .map_err(InputDeviceError::Spawn)?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl VoiceInputSource for EvdevButtonInputSource {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for EvdevButtonInputSource {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn open_grabbed(path: &Path, map: &ButtonMap) -> Result<RawDevice, InputDeviceError> {
    let mut device = RawDevice::open(path).map_err(|source| InputDeviceError::Open {
        path: path.to_owned(),
        source,
    })?;
    check_keys(&device, path, map)?;
    set_nonblocking(&device).map_err(|source| InputDeviceError::Configure {
        path: path.to_owned(),
        source,
    })?;
    device.grab().map_err(|source| InputDeviceError::Grab {
        path: path.to_owned(),
        source,
    })?;
    Ok(device)
}

/// Refuses a device that cannot report every key its map uses.  The keyboard
/// keeps its original, more specific error.
fn check_keys(device: &RawDevice, path: &Path, map: &ButtonMap) -> Result<(), InputDeviceError> {
    let supported = device.supported_keys();
    if map
        .keys()
        .all(|key| supported.is_some_and(|keys| keys.contains(key)))
    {
        return Ok(());
    }
    if *map == ButtonMap::KEYBOARD {
        return Err(InputDeviceError::UnsupportedControls {
            path: path.to_owned(),
            controls: ButtonCapabilities::from_device(device),
        });
    }
    Err(InputDeviceError::MissingKeys {
        path: path.to_owned(),
        device: map.name,
    })
}

fn set_nonblocking(device: &RawDevice) -> io::Result<()> {
    let raw_fd = device.as_raw_fd();
    let current = fcntl(raw_fd, FcntlArg::F_GETFL).map_err(io::Error::from)?;
    let mut flags = OFlag::from_bits_retain(current);
    flags.insert(OFlag::O_NONBLOCK);
    fcntl(raw_fd, FcntlArg::F_SETFL(flags)).map_err(io::Error::from)?;
    Ok(())
}

fn run_reader(
    path: PathBuf,
    map: ButtonMap,
    mut device: RawDevice,
    sender: Sender<VoiceInputEvent>,
    stop: Arc<AtomicBool>,
) {
    loop {
        match read_until_lost(&mut device, &map, &sender, &stop) {
            Ok(()) if stop.load(Ordering::Acquire) => {
                let _ = device.ungrab();
                return;
            }
            Ok(()) => unreachable!("a live evdev reader only returns on shutdown or failure"),
            Err(message) => {
                let _ = device.ungrab();
                if sender
                    .blocking_send(VoiceInputEvent::SourceLost {
                        source: map.name,
                        message,
                    })
                    .is_err()
                {
                    return;
                }
            }
        }

        while !stop.load(Ordering::Acquire) {
            thread::sleep(RETRY_INTERVAL);
            if let Ok(next) = open_grabbed(&path, &map) {
                device = next;
                if sender
                    .blocking_send(VoiceInputEvent::SourceRecovered { source: map.name })
                    .is_err()
                {
                    return;
                }
                break;
            }
        }

        if stop.load(Ordering::Acquire) {
            let _ = device.ungrab();
            return;
        }
    }
}

fn read_until_lost(
    device: &mut RawDevice,
    map: &ButtonMap,
    sender: &Sender<VoiceInputEvent>,
    stop: &AtomicBool,
) -> Result<(), String> {
    while !stop.load(Ordering::Acquire) {
        match device.fetch_events() {
            Ok(events) => {
                for event in events {
                    match event.destructure() {
                        EventSummary::Synchronization(
                            _,
                            evdev::SynchronizationCode::SYN_DROPPED,
                            _,
                        ) => {
                            // We might have missed a release. Cancelling is
                            // safer than submitting audio from an uncertain
                            // press lifecycle. Reopen/re-grab before any new
                            // press can be trusted.
                            return Err("event synchronization was lost".into());
                        }
                        EventSummary::Key(_, code, value) => {
                            if let Some(control) = map.classify(code, value)
                                && sender
                                    .blocking_send(VoiceInputEvent::Control(control))
                                    .is_err()
                            {
                                return Err(
                                    "the application stopped receiving button events".into()
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(IDLE_POLL_INTERVAL);
            }
            Err(error) => return Err(format!("could not read {}: {error}", map.name)),
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum InputDeviceError {
    #[error("could not inspect /dev/input: {source}")]
    List {
        #[source]
        source: io::Error,
    },
    #[error("could not inspect /dev/input/by-id: {source}")]
    StablePaths {
        #[source]
        source: io::Error,
    },
    #[error("could not open input device {}: {source}", path.display())]
    Open {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not configure input device {}: {source}", path.display())]
    Configure {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not exclusively grab input device {}: {source}", path.display())]
    Grab {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "input device {} cannot be the button controller: required keys enter={}, P={}, Escape={} are not all supported",
        path.display(), controls.enter, controls.photo, controls.cancel
    )]
    UnsupportedControls {
        path: PathBuf,
        controls: ButtonCapabilities,
    },
    #[error("input device {} does not report every key the {device} use", path.display())]
    MissingKeys { path: PathBuf, device: &'static str },
    #[error("could not start the input-device worker: {0}")]
    Spawn(#[source] io::Error),
}

#[cfg(test)]
mod tests {
    use evdev::KeyCode;

    use crate::listen::controls::VoiceControlEvent;

    use super::{ButtonMap, TalkMode};

    fn classify_button_key(code: KeyCode, value: i32) -> Option<VoiceControlEvent> {
        ButtonMap::KEYBOARD.classify(code, value)
    }

    #[test]
    fn maps_only_press_and_release_events_for_the_four_controls() {
        assert_eq!(
            classify_button_key(KeyCode::KEY_ENTER, 1),
            Some(VoiceControlEvent::TalkPressed)
        );
        assert_eq!(
            classify_button_key(KeyCode::KEY_ENTER, 0),
            Some(VoiceControlEvent::TalkReleased)
        );
        assert_eq!(
            classify_button_key(KeyCode::KEY_P, 1),
            Some(VoiceControlEvent::PhotoPressed)
        );
        assert_eq!(
            classify_button_key(KeyCode::KEY_ESC, 1),
            Some(VoiceControlEvent::Cancel)
        );
    }

    #[test]
    fn ignores_autorepeat_and_unrelated_keys() {
        assert_eq!(classify_button_key(KeyCode::KEY_ENTER, 2), None);
        assert_eq!(classify_button_key(KeyCode::KEY_P, 0), None);
        assert_eq!(classify_button_key(KeyCode::KEY_A, 1), None);
    }

    #[test]
    fn the_keyboard_has_no_volume_keys() {
        assert_eq!(classify_button_key(KeyCode::KEY_VOLUMEUP, 1), None);
        assert_eq!(classify_button_key(KeyCode::KEY_VOLUMEDOWN, 1), None);
    }

    #[test]
    fn a_headset_map_turns_its_keys_into_talk_and_volume() {
        let map = ButtonMap {
            name: "test headset buttons",
            talk: KeyCode::KEY_PLAYPAUSE,
            talk_mode: TalkMode::Hold,
            photo: None,
            cancel: None,
            volume_up: Some(KeyCode::KEY_VOLUMEUP),
            volume_down: Some(KeyCode::KEY_VOLUMEDOWN),
        };
        assert_eq!(
            map.classify(KeyCode::KEY_PLAYPAUSE, 1),
            Some(VoiceControlEvent::TalkPressed)
        );
        assert_eq!(
            map.classify(KeyCode::KEY_PLAYPAUSE, 0),
            Some(VoiceControlEvent::TalkReleased)
        );
        assert_eq!(
            map.classify(KeyCode::KEY_VOLUMEUP, 1),
            Some(VoiceControlEvent::VolumeUp)
        );
        assert_eq!(
            map.classify(KeyCode::KEY_VOLUMEDOWN, 1),
            Some(VoiceControlEvent::VolumeDown)
        );
        // Releases and autorepeat of volume keys do nothing; nor does ENTER,
        // which this map does not use.
        assert_eq!(map.classify(KeyCode::KEY_VOLUMEUP, 0), None);
        assert_eq!(map.classify(KeyCode::KEY_VOLUMEUP, 2), None);
        assert_eq!(map.classify(KeyCode::KEY_PLAYPAUSE, 2), None);
        assert_eq!(map.classify(KeyCode::KEY_ENTER, 1), None);
    }

    #[test]
    fn a_click_map_reports_one_click_per_press() {
        let map = ButtonMap {
            talk_mode: TalkMode::Click,
            ..crate::headset::APPLE_EARPODS_USB_C.buttons
        };
        assert_eq!(
            map.classify(KeyCode::KEY_PLAYPAUSE, 1),
            Some(VoiceControlEvent::TalkClicked)
        );
        assert_eq!(map.classify(KeyCode::KEY_PLAYPAUSE, 0), None);
        assert_eq!(map.classify(KeyCode::KEY_PLAYPAUSE, 2), None);
        assert_eq!(
            map.classify(KeyCode::KEY_VOLUMEUP, 1),
            Some(VoiceControlEvent::VolumeUp)
        );
    }
}
