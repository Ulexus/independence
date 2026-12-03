//! The timing waterfall printed after every voice request.
//!
//! It draws one finished [`Timeline`] (the same record telemetry writes) with
//! one row per model, measured from the moment ENTER was released:
//!
//! ```text
//! ⏱ held 3.2s · 1 photo   ░ loading  █ processing + photo  ▒ writing  ◆ sentence
//!            0s        2s        4s        6s        8s        10s
//!   whisper  ███████
//!   model           ░░████████▒▒▒▒◆▒▒▒▒▒◆▒▒▒▒▒▒▒▒▒▒▒◆
//!   piper                         █       █              █
//!   speaker                        ▓▓▓▓▓▓▓│▓▓▓▓▓▓··········▓▓▓▓▓▓▓▓▓
//!                                                 ↑ waited 0.8s for the model
//!                                  ▲ first words 3.9s after release   ▲ done 10.0s
//! ```
//!
//! - whisper: transcribing the recording (░ while its model loads).
//! - model: ░ loading the model, █ processing the question (and photo)
//!   before the first word, ▒ writing, ◆ each sentence becoming ready.
//! - piper: turning each sentence into audio.
//! - speaker: playing it, │ between sentences, ··· where speech waited.
//!
//! "First words" is measured from releasing ENTER to the first audio: the
//! whole wait you experience.
//!
//! In a terminal each part has its own colour; otherwise it is plain text.
//! Only timings and stage names are used, never conversation text.

use crate::telemetry::Timeline;

const LABEL_WIDTH: usize = 11;
const MIN_COLUMNS: usize = 20;
const MAX_COLUMNS: usize = 100;
/// Gaps in speech shorter than this are just the pause between sentences.
const NOTABLE_GAP_MS: u64 = 300;
/// Axis steps, in seconds, from fine to coarse.
const AXIS_STEPS_S: [u64; 9] = [1, 2, 5, 10, 15, 20, 30, 60, 120];
/// Room for an axis label such as "10s" plus space.
const AXIS_LABEL_SPACING: usize = 6;

const RELEASED: &str = "voice.enter_released";
const PRESSED: &str = "voice.enter_pressed";
const TRANSCRIBED: &str = "whisper.final_transcript_accepted";
const DISPATCHED: &str = "turn.request_dispatched";
const FIRST_TEXT: &str = "ollama.first_text_received";
const SENTENCE_READY: &str = "answer.sentence_ready";
const CANCELLED: &str = "cancellation.requested";
const WHISPER_LOAD_STAGE: &str = "whisper.context.load";
const WHISPER_STAGE: &str = "whisper.final.recognition";
const MODEL_STAGES: [&str; 2] = ["ollama.stream.receive", "ollama.http.exchange"];
const PIPER_STAGE: &str = "piper.synthesis";
const PLAYBACK_STAGE: &str = "speech.playback";

/// One interval, in milliseconds after ENTER was released.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    start: u64,
    end: u64,
}

/// What happened, already shifted so 0 is the release.
#[derive(Debug, PartialEq, Eq)]
struct Shape {
    held_ms: Option<u64>,
    photos: u64,
    whisper_load: Option<Span>,
    whisper: Span,
    model: Span,
    model_load_ms: Option<u64>,
    first_text: Option<u64>,
    sentences_ready: Vec<u64>,
    piper: Vec<Span>,
    playbacks: Vec<Span>,
    stopped: Option<(u64, &'static str)>,
    done: u64,
}

impl Shape {
    fn loaded_something(&self) -> bool {
        self.whisper_load.is_some() || self.model_load_ms.is_some()
    }
}

/// Prints the waterfall for a finished voice request, sized to the terminal
/// and coloured when the terminal allows it.
pub fn print(timeline: &Timeline) {
    let width = crossterm::terminal::size()
        .map(|(columns, _)| usize::from(columns))
        .unwrap_or(80);
    let lines = if crate::interface::styled_output() {
        render_colored(timeline, width)
    } else {
        render(timeline, width)
    };
    if let Some(lines) = lines {
        crate::interface::timings(&lines);
    }
}

/// Draws the waterfall for a finished voice request as plain text, or `None`
/// when the request never reached the model (nothing heard, or cancelled
/// while recording): there is nothing to compare then.
pub fn render(timeline: &Timeline, width: usize) -> Option<Vec<String>> {
    Some(lines(timeline, width)?.iter().map(Line::plain).collect())
}

/// The same waterfall with ANSI colours.
pub fn render_colored(timeline: &Timeline, width: usize) -> Option<Vec<String>> {
    Some(lines(timeline, width)?.iter().map(Line::colored).collect())
}

fn lines(timeline: &Timeline, width: usize) -> Option<Vec<Line>> {
    let shape = shape(timeline)?;
    let columns = width
        .saturating_sub(LABEL_WIDTH + 1)
        .clamp(MIN_COLUMNS, MAX_COLUMNS);
    Some(draw(&shape, columns))
}

/// What a character stands for, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Plain,
    Dim,
    Loading,
    Whisper,
    Processing,
    Writing,
    Sentence,
    Piper,
    Speaking,
    Waiting,
    Stopped,
    FirstWords,
    Done,
}

impl Style {
    fn ansi(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Dim => "\x1b[2m",
            Self::Loading => "\x1b[90m",
            Self::Whisper => "\x1b[36m",
            Self::Processing => "\x1b[33m",
            Self::Writing => "\x1b[35m",
            Self::Sentence => "\x1b[1;97m",
            Self::Piper => "\x1b[34m",
            Self::Speaking => "\x1b[32m",
            Self::Waiting => "\x1b[31m",
            Self::Stopped => "\x1b[1;31m",
            Self::FirstWords => "\x1b[1;32m",
            Self::Done => "\x1b[1m",
        }
    }
}

type Cell = (char, Style);

/// One line of styled characters, written out plain or coloured.
#[derive(Default)]
struct Line(Vec<Cell>);

impl Line {
    fn push(&mut self, text: &str, style: Style) {
        self.0
            .extend(text.chars().map(|character| (character, style)));
    }

    fn extend(&mut self, cells: &[Cell]) {
        self.0.extend_from_slice(cells);
    }

    fn visible(&self) -> &[Cell] {
        let end = self
            .0
            .iter()
            .rposition(|(character, _)| *character != ' ')
            .map_or(0, |last| last + 1);
        &self.0[..end]
    }

    fn plain(&self) -> String {
        self.visible()
            .iter()
            .map(|(character, _)| character)
            .collect()
    }

    fn colored(&self) -> String {
        let mut text = String::new();
        let mut current = Style::Plain;
        for &(character, style) in self.visible() {
            // A space shows no colour, so it never switches one on or off.
            if character != ' ' && style != current {
                if current != Style::Plain {
                    text.push_str("\x1b[0m");
                }
                text.push_str(style.ansi());
                current = style;
            }
            text.push(character);
        }
        if current != Style::Plain {
            text.push_str("\x1b[0m");
        }
        text
    }
}

fn shape(timeline: &Timeline) -> Option<Shape> {
    let milestone = |name: &str| timeline.milestones_ms.get(name).copied();
    let released = milestone(RELEASED)?;
    let dispatched = milestone(DISPATCHED)?;
    let at = |ms: u64| ms.saturating_sub(released);
    let done = at(timeline.total_ms);
    let spans = |operation: &str| -> Vec<Span> {
        timeline
            .stages
            .iter()
            .filter(|stage| stage.operation == operation)
            .map(|stage| Span {
                start: at(stage.start_ms),
                end: at(stage.start_ms + stage.duration_ms),
            })
            .collect()
    };

    let stopped = match timeline.outcome {
        outcome if outcome.contains("cancel") => {
            Some((milestone(CANCELLED).map(at).unwrap_or(done), "cancelled"))
        }
        outcome if outcome.contains("failed") => Some((done, "failed")),
        _ => None,
    };
    // Nothing is drawn after a cancel or failure, even work that was still
    // winding down when it was recorded.
    let until = stopped.map_or(u64::MAX, |(at, _)| at);
    let clip = |spans: Vec<Span>| -> Vec<Span> {
        spans
            .into_iter()
            .filter(|span| span.start <= until)
            .map(|span| Span {
                start: span.start,
                end: span.end.min(until),
            })
            .collect()
    };

    let model_start = at(dispatched).min(until);
    let model_end = MODEL_STAGES
        .iter()
        .flat_map(|operation| spans(operation))
        .map(|span| span.end)
        .max()
        .or(stopped.map(|(at, _)| at))
        .unwrap_or(done)
        .max(model_start)
        .min(until);
    let transcribed = milestone(TRANSCRIBED).map(at).unwrap_or(model_start);
    let whisper = spans(WHISPER_STAGE).last().copied().unwrap_or(Span {
        start: 0,
        end: transcribed,
    });

    Some(Shape {
        held_ms: milestone(PRESSED).map(|pressed| released.saturating_sub(pressed)),
        photos: timeline.photo_count,
        whisper_load: spans(WHISPER_LOAD_STAGE).first().copied(),
        whisper,
        model: Span {
            start: model_start,
            end: model_end,
        },
        model_load_ms: timeline.model_load_ms.filter(|&load| load > 0),
        first_text: milestone(FIRST_TEXT)
            .map(at)
            .filter(|&first| first <= until),
        sentences_ready: timeline
            .repeated_ms
            .get(SENTENCE_READY)
            .map(|times| {
                times
                    .iter()
                    .copied()
                    .map(at)
                    .filter(|&ready| ready <= until)
                    .collect()
            })
            .unwrap_or_default(),
        piper: clip(spans(PIPER_STAGE)),
        playbacks: clip(spans(PLAYBACK_STAGE)),
        stopped,
        done,
    })
}

fn draw(shape: &Shape, columns: usize) -> Vec<Line> {
    let span_ms = shape.done.max(1);
    let column = |ms: u64| -> usize {
        ((ms.min(span_ms) as u128 * columns as u128) / span_ms as u128).min(columns as u128 - 1)
            as usize
    };
    let fill = |row: &mut [Cell], span: Span, cell: Cell| {
        let (start, end) = (column(span.start), column(span.end));
        for slot in &mut row[start..=end.max(start)] {
            *slot = cell;
        }
    };
    let blank = || vec![(' ', Style::Plain); columns];

    let mut lines = vec![header(shape), axis(span_ms, columns)];

    let mut whisper = blank();
    fill(&mut whisper, shape.whisper, ('█', Style::Whisper));
    // Drawn on top: loading happens inside the first transcription.
    if let Some(load) = shape.whisper_load {
        fill(&mut whisper, load, ('░', Style::Loading));
    }
    lines.push(row("whisper", &whisper));

    let mut model = blank();
    fill(&mut model, shape.model, ('▒', Style::Writing));
    let loaded = shape.model.start + shape.model_load_ms.unwrap_or(0);
    if let Some(first_text) = shape.first_text {
        fill(
            &mut model,
            Span {
                start: loaded.min(first_text),
                end: first_text,
            },
            ('█', Style::Processing),
        );
    }
    if shape.model_load_ms.is_some() {
        fill(
            &mut model,
            Span {
                start: shape.model.start,
                end: loaded.min(shape.model.end),
            },
            ('░', Style::Loading),
        );
    }
    for &ready in &shape.sentences_ready {
        model[column(ready)] = ('◆', Style::Sentence);
    }
    if let Some((stopped, _)) = shape.stopped {
        model[column(stopped)] = ('✕', Style::Stopped);
    }
    lines.push(row("model", &model));

    let mut piper = blank();
    for synthesis in &shape.piper {
        fill(&mut piper, *synthesis, ('█', Style::Piper));
    }
    lines.push(row("piper", &piper));

    let mut speaker = blank();
    let mut longest_gap: Option<(u64, u64, usize)> = None;
    for (index, playback) in shape.playbacks.iter().enumerate() {
        let mut after_gap = false;
        if let Some(previous) = index.checked_sub(1).map(|i| shape.playbacks[i]) {
            let gap = playback.start.saturating_sub(previous.end);
            if gap >= NOTABLE_GAP_MS {
                after_gap = true;
                fill(
                    &mut speaker,
                    Span {
                        start: previous.end,
                        end: playback.start,
                    },
                    ('·', Style::Waiting),
                );
                if longest_gap.is_none_or(|(longest, _, _)| gap > longest) {
                    longest_gap = Some((gap, previous.end, index));
                }
            }
        }
        fill(&mut speaker, *playback, ('▓', Style::Speaking));
        // Back-to-back sentences get a divider; after a gap the dots are one.
        if index > 0 && !after_gap {
            speaker[column(playback.start)] = ('│', Style::Speaking);
        }
    }
    if let Some((stopped, _)) = shape.stopped
        && shape
            .playbacks
            .first()
            .is_some_and(|first| first.start <= stopped)
    {
        speaker[column(stopped)] = ('✕', Style::Stopped);
    }
    lines.push(row("speaker", &speaker));

    if let Some((gap, from, index)) = longest_gap {
        // Speech waited for the model if the sentence it needed was not ready
        // when the previous one ended; otherwise Piper was the slow part.
        let cause = match shape.sentences_ready.get(index) {
            Some(&ready) if ready > from => "the model",
            Some(_) => "Piper",
            None => "the next sentence",
        };
        lines.push(marks(&[(
            column(from),
            format!("↑ waited {} for {cause}", seconds(gap)),
            Style::Waiting,
        )]));
    }

    let mut ends = Vec::new();
    if let Some(first) = shape.playbacks.first() {
        ends.push((
            column(first.start),
            format!("▲ first words {} after release", seconds(first.start)),
            Style::FirstWords,
        ));
    }
    ends.push(match shape.stopped {
        Some((at, how)) => (
            column(at),
            format!("✕ {how} at {}", seconds(at)),
            Style::Stopped,
        ),
        None => (
            column(shape.done),
            format!("▲ done {}", seconds(shape.done)),
            Style::Done,
        ),
    });
    lines.push(marks(&ends));
    lines
}

/// "⏱ held 3.2s · 1 photo" and a legend for the model row. "loading" is
/// listed only when something loaded during this request.
fn header(shape: &Shape) -> Line {
    let mut parts = Vec::new();
    if let Some(held) = shape.held_ms {
        parts.push(format!("held {}", seconds(held)));
    }
    match shape.photos {
        0 => {}
        1 => parts.push("1 photo".to_owned()),
        photos => parts.push(format!("{photos} photos")),
    }
    let mut line = Line::default();
    line.push(&format!("⏱ {}   ", parts.join(" · ")), Style::Dim);
    if shape.loaded_something() {
        line.push("░", Style::Loading);
        line.push(" loading  ", Style::Dim);
    }
    line.push("█", Style::Processing);
    line.push(
        if shape.photos > 0 {
            " processing + photo  "
        } else {
            " processing  "
        },
        Style::Dim,
    );
    line.push("▒", Style::Writing);
    line.push(" writing  ", Style::Dim);
    line.push("◆", Style::Sentence);
    line.push(" sentence", Style::Dim);
    line
}

/// "0s 2s 4s …" with a step chosen so the labels do not collide.
fn axis(span_ms: u64, columns: usize) -> Line {
    let span_s = span_ms.div_ceil(1000).max(1);
    let step = AXIS_STEPS_S
        .into_iter()
        .find(|step| (step * columns as u64) / span_s >= AXIS_LABEL_SPACING as u64)
        .unwrap_or(*AXIS_STEPS_S.last().expect("steps are not empty"));
    let mut axis = vec![' '; columns + AXIS_LABEL_SPACING];
    let mut second = 0;
    while second * 1000 <= span_ms {
        let at = ((second * 1000) as u128 * columns as u128 / span_ms as u128) as usize;
        for (offset, character) in format!("{second}s").chars().enumerate() {
            if let Some(cell) = axis.get_mut(at + offset) {
                *cell = character;
            }
        }
        second += step;
    }
    let mut line = Line::default();
    line.push(&" ".repeat(LABEL_WIDTH), Style::Plain);
    line.push(&axis.into_iter().collect::<String>(), Style::Dim);
    line
}

fn row(label: &str, cells: &[Cell]) -> Line {
    let mut line = Line::default();
    line.push(
        &format!("  {label:<width$}", width = LABEL_WIDTH - 2),
        Style::Dim,
    );
    line.extend(cells);
    line
}

/// Places labels at their columns, moving a label right if it would overlap
/// the previous one.
fn marks(labels: &[(usize, String, Style)]) -> Line {
    let mut line = Line::default();
    line.push(&" ".repeat(LABEL_WIDTH), Style::Plain);
    let mut used = 0;
    for (column, label, style) in labels {
        let at = (*column).max(if used == 0 { 0 } else { used + 3 });
        line.push(&" ".repeat(at - used), Style::Plain);
        line.push(label, *style);
        used = at + label.chars().count();
    }
    line
}

fn seconds(ms: u64) -> String {
    format!("{:.1}s", ms as f64 / 1000.0)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::telemetry::{Timeline, TimelineStage};

    const WHISPER_ROW: usize = 2;
    const MODEL_ROW: usize = 3;
    const PIPER_ROW: usize = 4;
    const SPEAKER_ROW: usize = 5;
    const RELEASE: u64 = 3_200;

    fn stage(operation: &str, start_ms: u64, duration_ms: u64) -> TimelineStage {
        TimelineStage {
            operation: operation.into(),
            outcome: "completed".into(),
            start_ms,
            duration_ms,
        }
    }

    /// Pressed at 0, released at 3.2 s; every other time is after release.
    fn timeline(outcome: &'static str, after_release: &[(&str, u64)]) -> Timeline {
        let mut milestones_ms =
            BTreeMap::from([(PRESSED.to_owned(), 0), (RELEASED.to_owned(), RELEASE)]);
        for (name, ms) in after_release {
            milestones_ms.insert((*name).to_owned(), RELEASE + ms);
        }
        Timeline {
            outcome,
            total_ms: RELEASE + 10_000,
            photo_count: 1,
            milestones_ms,
            ..Timeline::default()
        }
    }

    /// Whisper 0.1–1.45 s, model from 1.5 s (first text 2.9 s), sentences
    /// ready at 3.8 / 5.0 / 7.3 s, Piper 0.05 s each, audio from 3.9 s.
    fn answered() -> Timeline {
        let mut timeline = timeline(
            "accepted_text_spoken",
            &[
                (TRANSCRIBED, 1_500),
                (DISPATCHED, 1_500),
                (FIRST_TEXT, 2_900),
            ],
        );
        timeline.repeated_ms.insert(
            SENTENCE_READY.into(),
            vec![RELEASE + 3_800, RELEASE + 5_000, RELEASE + 7_300],
        );
        timeline.stages = vec![
            stage(WHISPER_STAGE, RELEASE + 100, 1_350),
            stage("ollama.stream.receive", RELEASE + 1_500, 5_900),
            stage(PIPER_STAGE, RELEASE + 3_830, 50),
            stage(PLAYBACK_STAGE, RELEASE + 3_900, 1_500),
            stage(PIPER_STAGE, RELEASE + 5_030, 50),
            stage(PLAYBACK_STAGE, RELEASE + 5_400, 1_200),
            stage(PIPER_STAGE, RELEASE + 7_330, 50),
            stage(PLAYBACK_STAGE, RELEASE + 7_400, 2_600),
        ];
        timeline
    }

    #[test]
    fn each_model_has_its_own_row_from_release() {
        let lines = render(&answered(), 80).unwrap();
        let text = lines.join("\n");
        assert!(lines[0].starts_with("⏱ held 3.2s · 1 photo"));
        assert!(lines[1].trim_start().starts_with("0s"));
        assert!(lines[WHISPER_ROW].starts_with("  whisper  "), "{text}");
        assert!(lines[WHISPER_ROW].contains('█'));
        assert!(lines[MODEL_ROW].starts_with("  model    "));
        assert!(lines[PIPER_ROW].starts_with("  piper    "));
        assert!(lines[SPEAKER_ROW].starts_with("  speaker  "));
        assert_eq!(lines[MODEL_ROW].matches('◆').count(), 3, "one per sentence");
        assert!(lines[MODEL_ROW].contains('█') && lines[MODEL_ROW].contains('▒'));
        assert_eq!(
            lines[PIPER_ROW].split_whitespace().count() - 1,
            3,
            "each sentence's synthesis: {text}"
        );
        assert_eq!(
            lines[SPEAKER_ROW].matches('│').count(),
            1,
            "back-to-back sentences"
        );
        assert!(lines[SPEAKER_ROW].contains("··▓"), "a gap before the third");
        assert!(text.contains("↑ waited 0.8s for the model"));
        assert!(text.contains("▲ done 10.0s"));
        assert!(!text.contains("loading"), "nothing loaded this time");
    }

    #[test]
    fn first_words_are_measured_from_releasing_enter() {
        // Audio started 3.9 s after release (Whisper finished at 1.5 s).
        let text = render(&answered(), 80).unwrap().join("\n");
        assert!(text.contains("▲ first words 3.9s after release"), "{text}");
    }

    #[test]
    fn model_and_whisper_loading_are_shown_when_they_happen() {
        let mut timeline = answered();
        timeline.model_load_ms = Some(1_000);
        timeline
            .stages
            .push(stage(WHISPER_LOAD_STAGE, RELEASE + 20, 80));
        let lines = render(&timeline, 80).unwrap();
        assert!(lines[0].contains("░ loading  █ processing + photo"));
        let model = &lines[MODEL_ROW];
        let load = model.find('░').expect("model loading drawn");
        let processing = model.find('█').expect("processing drawn");
        assert!(load < processing, "{model}");
        assert!(lines[WHISPER_ROW].contains('░'));
    }

    #[test]
    fn a_gap_caused_by_a_ready_sentence_is_blamed_on_piper() {
        let mut timeline = answered();
        timeline.repeated_ms.insert(
            SENTENCE_READY.into(),
            vec![RELEASE + 3_800, RELEASE + 5_000, RELEASE + 6_500],
        );
        let text = render(&timeline, 80).unwrap().join("\n");
        assert!(text.contains("↑ waited 0.8s for Piper"), "{text}");
    }

    #[test]
    fn a_cancelled_answer_stops_at_the_cancel() {
        let mut timeline = answered();
        timeline.outcome = "accepted_text_speech_cancelled";
        timeline
            .milestones_ms
            .insert(CANCELLED.into(), RELEASE + 5_200);
        let lines = render(&timeline, 80).unwrap();
        let text = lines.join("\n");
        assert!(
            lines[MODEL_ROW].ends_with('✕') && lines[SPEAKER_ROW].ends_with('✕'),
            "nothing after a cancel: {text}"
        );
        assert_eq!(
            lines[PIPER_ROW].split_whitespace().count() - 1,
            2,
            "the third sentence never reached Piper: {text}"
        );
        assert!(text.contains("✕ cancelled at 5.2s"));
        assert!(!text.contains("done"));
    }

    #[test]
    fn a_failed_request_is_marked_failed() {
        let timeline = timeline("failed", &[(TRANSCRIBED, 1_500), (DISPATCHED, 1_500)]);
        let text = render(&timeline, 80).unwrap().join("\n");
        assert!(text.contains("✕ failed at 10.0s"), "{text}");
        assert!(!text.contains("first words"));
    }

    #[test]
    fn nothing_is_drawn_when_the_model_was_never_asked() {
        let timeline = timeline("no_speech", &[(TRANSCRIBED, 1_500)]);
        assert_eq!(render(&timeline, 80), None);
        let mut not_released = answered();
        not_released.milestones_ms.remove(RELEASED);
        assert_eq!(render(&not_released, 80), None);
    }

    #[test]
    fn the_chart_fits_narrow_and_wide_terminals() {
        for width in [10, 40, 80, 300] {
            let lines = render(&answered(), width).unwrap();
            let chart_width = width
                .saturating_sub(LABEL_WIDTH + 1)
                .clamp(MIN_COLUMNS, MAX_COLUMNS);
            for line in &lines[WHISPER_ROW..=SPEAKER_ROW] {
                assert!(
                    line.chars().count() <= LABEL_WIDTH + chart_width,
                    "{width}: {line}"
                );
            }
        }
    }

    #[test]
    fn the_axis_steps_keep_labels_apart() {
        assert_eq!(
            axis(10_000, 50).plain().trim(),
            "0s        2s        4s        6s        8s        10s"
        );
        let long = axis(95_000, 50).plain();
        assert!(
            long.contains("15s") && long.contains("90s") && !long.contains(" 5s"),
            "{long}"
        );
    }

    #[test]
    fn the_legend_says_when_a_photo_was_processed() {
        let with_photo = render(&answered(), 80).unwrap();
        assert!(with_photo[0].contains("█ processing + photo  ▒ writing"));
        let mut without = answered();
        without.photo_count = 0;
        let without = render(&without, 80).unwrap();
        assert!(without[0].starts_with("⏱ held 3.2s   █ processing  ▒ writing"));
    }

    #[test]
    fn colours_mark_each_part_and_plain_text_has_none() {
        let mut timeline = answered();
        timeline.model_load_ms = Some(500);
        let plain = render(&timeline, 80).unwrap().join("\n");
        assert!(!plain.contains('\x1b'));
        let colored = render_colored(&timeline, 80).unwrap();
        for (row, code, what) in [
            (WHISPER_ROW, "\x1b[36m█", "whisper is cyan"),
            (MODEL_ROW, "\x1b[90m░", "loading is grey"),
            (MODEL_ROW, "\x1b[33m█", "processing is yellow"),
            (MODEL_ROW, "\x1b[35m▒", "writing is magenta"),
            (MODEL_ROW, "\x1b[1;97m◆", "sentences are bright"),
            (PIPER_ROW, "\x1b[34m█", "piper is blue"),
            (SPEAKER_ROW, "\x1b[32m▓", "speech is green"),
            (SPEAKER_ROW, "\x1b[31m·", "waiting is red"),
            (SPEAKER_ROW + 1, "\x1b[31m↑ waited", "the wait note is red"),
        ] {
            assert!(colored[row].contains(code), "{what}");
        }
        assert!(colored.iter().all(|line| line.ends_with("\x1b[0m")));
        let stripped = colored
            .iter()
            .map(|line| strip_ansi(line))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(stripped, plain, "colour changes nothing else");
    }

    fn strip_ansi(text: &str) -> String {
        let mut plain = String::new();
        let mut chars = text.chars();
        while let Some(character) = chars.next() {
            if character == '\x1b' {
                for code in chars.by_ref() {
                    if code == 'm' {
                        break;
                    }
                }
            } else {
                plain.push(character);
            }
        }
        plain
    }

    /// See the colours: `cargo test --lib waterfall::tests::preview -- --ignored --nocapture`
    #[test]
    #[ignore = "prints sample charts for a person to look at"]
    fn preview() {
        let mut cold = answered();
        cold.model_load_ms = Some(1_000);
        cold.stages
            .push(stage(WHISPER_LOAD_STAGE, RELEASE + 20, 80));
        let mut cancelled = answered();
        cancelled.outcome = "accepted_text_speech_cancelled";
        cancelled
            .milestones_ms
            .insert(CANCELLED.into(), RELEASE + 5_200);
        cancelled.photo_count = 0;
        for timeline in [answered(), cold, cancelled] {
            println!("{}\n", render_colored(&timeline, 90).unwrap().join("\n"));
        }
    }

    #[test]
    fn very_short_requests_still_draw_every_row() {
        let mut timeline = timeline(
            "accepted_text_spoken",
            &[(TRANSCRIBED, 10), (DISPATCHED, 10), (FIRST_TEXT, 20)],
        );
        timeline.total_ms = RELEASE + 50;
        let lines = render(&timeline, 80).unwrap();
        assert!(lines[WHISPER_ROW].contains('█') && lines[MODEL_ROW].contains('█'));
    }
}
