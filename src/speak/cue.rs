//! Short built-in sounds that confirm an action without words.
//!
//! There is one so far: the cancel sound, two quick falling notes played
//! whenever the screen shows "Cancelled.", so a headset user hears that a
//! click (or ESC) stopped Independence. Rodio generates the notes and writes
//! them as an in-memory WAV, the same format Piper produces, so the speech
//! worker plays them through the same queue, device and cancellation as an
//! answer. Nothing is read from or written to disk. Every other status
//! ("Listening...", "Thinking...") stays silent.

use std::{io::Cursor, sync::OnceLock, time::Duration};

use rodio::{
    Source,
    source::{SineWave, from_iter},
};

/// A built-in sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// Something in progress was stopped (ESC, or a headset click while
    /// Independence was listening, thinking or speaking).
    Cancelled,
}

impl Cue {
    /// Notes as (frequency in Hz, length in milliseconds).
    fn notes(self) -> &'static [(f32, u64)] {
        match self {
            // E5 then A4: a short, falling "bloop", about 0.2 s.
            Self::Cancelled => &[(659.0, 80), (440.0, 130)],
        }
    }
}

/// Quiet relative to speech; the headset or system volume still applies.
const NOTE_VOLUME: f32 = 0.2;
/// Ramps each note in so it doesn't start with a click.
const NOTE_ATTACK: Duration = Duration::from_millis(4);

/// The cue as WAV bytes, made once and reused. `None` only if Rodio could
/// not write the WAV, in which case Independence stays silent and the screen
/// still says what happened.
pub(crate) fn wav(cue: Cue) -> Option<&'static [u8]> {
    static CANCELLED: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    let slot = match cue {
        Cue::Cancelled => &CANCELLED,
    };
    slot.get_or_init(|| render(cue.notes())).as_deref()
}

fn render(notes: &'static [(f32, u64)]) -> Option<Vec<u8>> {
    let sound = from_iter(notes.iter().map(|&(frequency, milliseconds)| {
        let mut note = SineWave::new(frequency).take_duration(Duration::from_millis(milliseconds));
        // Each note fades to silence over its own length: a soft pluck.
        note.set_filter_fadeout();
        note.amplify(NOTE_VOLUME).fade_in(NOTE_ATTACK)
    }));
    let mut writer = Cursor::new(Vec::new());
    rodio::wav_to_writer(sound, &mut writer).ok()?;
    Some(writer.into_inner())
}

#[cfg(test)]
mod tests {
    use super::{Cue, wav};
    use crate::speak::playback::wav_duration;

    #[test]
    fn the_cancel_cue_is_a_short_wav_the_player_can_decode() {
        let bytes = wav(Cue::Cancelled).expect("cue renders");
        assert_eq!(&bytes[..4], b"RIFF");
        let duration = wav_duration(bytes).expect("decodable WAV with a duration");
        assert!(
            (150..=300).contains(&duration.as_millis()),
            "cue lasts {duration:?}"
        );
    }

    #[test]
    fn the_cue_is_made_once() {
        let first = wav(Cue::Cancelled).unwrap().as_ptr();
        let second = wav(Cue::Cancelled).unwrap().as_ptr();
        assert_eq!(first, second);
    }
}
