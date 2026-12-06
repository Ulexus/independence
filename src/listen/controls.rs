//! Device-independent controls for the button-controlled voice interaction.
//!
//! This module deliberately contains no terminal, evdev, microphone, camera,
//! or controller code.  It names the physical intentions which the terminal,
//! a directly attached Linux keyboard, and a headset's buttons can report.

/// One physical control accepted by the hold-to-talk voice interaction.
///
/// These are facts about a button, not commands or text.  In particular, a
/// button source never feeds characters into the terminal command parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceControlEvent {
    TalkPressed,
    TalkReleased,
    /// One click of a click-to-talk button (see `TalkMode::Click`). The
    /// runtime decides what it means: start, send, or stop an answer.
    TalkClicked,
    PhotoPressed,
    Cancel,
    /// A headset's + and − buttons.  They change only the headset's volume;
    /// they never start, stop, or cancel a recording or a turn.
    VolumeUp,
    VolumeDown,
}

/// Events delivered by a concrete voice-control adapter to the application.
///
/// `Interrupt` remains separate because it represents process-level shutdown
/// (for example Ctrl+C), rather than an input-device button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceInputEvent {
    Control(VoiceControlEvent),
    Interrupt,
    /// A source which cannot safely continue (the terminal reader, for
    /// example) has stopped.  The application cancels and exits rather than
    /// leaving a microphone or turn alive.
    SourceFailed {
        source: &'static str,
        message: String,
    },
    /// A recoverable physical device fault. The active interaction must be
    /// cancelled, but a source may later report that it was reacquired.
    SourceLost {
        source: &'static str,
        message: String,
    },
    /// A physical source has been reopened after a loss.  No held state is
    /// carried across that boundary; only a fresh press can start recording.
    SourceRecovered {
        source: &'static str,
    },
}

/// Owns the operating-system resource for one voice-control source.
///
/// The runtime invokes this before dictation and model cleanup, so raw
/// terminal state or an exclusive evdev grab cannot outlive the application.
pub trait VoiceInputSource: Send {
    fn shutdown(&mut self);
}

/// Several sources that all report into the same channel, such as the
/// terminal plus a headset's buttons.  Shutdown releases every one of them.
pub struct CombinedInputSource {
    sources: Vec<Box<dyn VoiceInputSource>>,
}

impl CombinedInputSource {
    pub fn new(sources: Vec<Box<dyn VoiceInputSource>>) -> Self {
        Self { sources }
    }
}

impl VoiceInputSource for CombinedInputSource {
    fn shutdown(&mut self) {
        for source in &mut self.sources {
            source.shutdown();
        }
    }
}

/// A controllable source used by runtime tests.  It has no terminal or Linux
/// device dependency; tests inject the same events that production adapters
/// would send.
#[cfg(test)]
pub(crate) struct FakeVoiceInputSource {
    sender: tokio::sync::mpsc::Sender<VoiceInputEvent>,
    shutdown: bool,
}

#[cfg(test)]
impl FakeVoiceInputSource {
    pub(crate) fn new(sender: tokio::sync::mpsc::Sender<VoiceInputEvent>) -> Self {
        Self {
            sender,
            shutdown: false,
        }
    }

    pub(crate) async fn emit(&self, event: VoiceInputEvent) {
        self.sender.send(event).await.unwrap();
    }

    pub(crate) fn was_shutdown(&self) -> bool {
        self.shutdown
    }
}

#[cfg(test)]
impl VoiceInputSource for FakeVoiceInputSource {
    fn shutdown(&mut self) {
        self.shutdown = true;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::{CombinedInputSource, VoiceInputSource};

    struct Counting(Arc<AtomicUsize>);

    impl VoiceInputSource for Counting {
        fn shutdown(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn a_combined_source_shuts_down_every_source() {
        let count = Arc::new(AtomicUsize::new(0));
        let mut combined = CombinedInputSource::new(vec![
            Box::new(Counting(count.clone())),
            Box::new(Counting(count.clone())),
        ]);
        combined.shutdown();
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}
