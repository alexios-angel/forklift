//! Shows the input with marks below the places where patterns were found or weren't.
//!
//! Follows `llvm/utils/FileCheck/FileCheck.cpp` of LLVM 23.1.4.

use std::collections::HashMap;

use crate::Filter;
use crate::check::{Note, Outcome, State};
use crate::pattern::Kind;
use crate::text::{At, Color, Output, Texts};

/// The marks of one annotation on one line of the input.
struct Mark {
    /// The number of the annotation, in the order in which they were made.
    number: usize,
    label: String,
    /// Whether it is on the first line of its annotation.
    first: bool,
    line: usize,
    /// The columns, counted from 1; 0 is the margin. Without an end the rest of the line is
    /// marked.
    from: usize,
    to: Option<usize>,
    style: Style,
    /// Whether it shows a match that was expected.
    good: bool,
}

#[derive(Clone)]
struct Style {
    head: char,
    middle: char,
    tail: char,
    color: Color,
    note: String,
    error: bool,
}

/// How the input is shown.
pub struct Dump<'r, 'a> {
    pub texts: &'r Texts<'a>,
    /// The numbers of the check file and of the first pattern of `-implicit-check-not`.
    pub check_file: usize,
    pub first_implicit: usize,
    pub filter: Filter,
    /// How many lines to show around the interesting ones.
    pub context: usize,
    /// The least width of the labels.
    pub label_width: usize,
    /// Whether to mark what no pattern matched.
    pub verbose: bool,
}

impl State {
    fn is_error(self) -> bool {
        !matches!(self, Self::Good | Self::Discarded)
    }
}

impl Outcome {
    fn style(&self) -> Style {
        let error = self.state.is_error();
        let mut style = Style::new(error, self.found.is_some());
        let note = match (self.state, self.found) {
            (State::Good, _) => "",
            (State::Excluded, _) => "no match expected",
            (State::WrongLine, _) => "match on wrong line",
            (State::Discarded, _) => "discard: overlaps earlier match",
            (State::Missing, _) => "no match found in search range",
            (State::InvalidPattern, _) => "match failed for invalid pattern",
        };
        if self.state == State::Discarded {
            style.head = '!';
            style.color = Color::Cyan;
        }
        style.note = format!("{}{note}", if error { "error: " } else { "" });
        style
    }
    /// Whether the range that was searched is shown.
    fn shows_search(&self) -> bool {
        self.found.is_none() || self.state.is_error()
    }
    /// Whether the outcome needs marks of its own, besides those for the searched range.
    fn shows_itself(&self) -> bool {
        !self.shows_search() || self.state != State::Good
    }
    fn kind_name(&self) -> &'static str {
        match self.kind {
            Kind::Plain if self.count > 1 => "count",
            Kind::Plain => "check",
            Kind::Next => "next",
            Kind::Same => "same",
            Kind::Not => "not",
            Kind::Dag => "dag",
            Kind::Label => "label",
            Kind::Empty => "empty",
            Kind::End => "eof",
        }
    }
}

impl Style {
    fn new(error: bool, marked: bool) -> Self {
        let head = if error { '!' } else { '^' };
        let (head, middle) = if marked { (head, '~') } else { (' ', ' ') };
        let color = if error { Color::Red } else { Color::Green };
        Self { head, middle, tail: middle, color, note: String::new(), error }
    }
    fn of_note(note: &Note, error: bool) -> Self {
        let mut style = Self::new(error, note.range.is_some());
        if note.guess {
            style.head = '?';
            style.color = Color::Magenta;
        }
        style.note.clone_from(&note.text);
        style
    }
    fn of_search(error: bool, head: char, tail: char, note: &str) -> Self {
        Self { head, middle: ' ', tail, note: note.to_owned(), ..Self::new(error, false) }
    }
}

/// Makes the marks for all outcomes.
struct Marker<'r, 'a> {
    dump: &'r Dump<'r, 'a>,
    marks: Vec<Mark>,
    /// The number of the next annotation.
    next: usize,
    /// How many labels each pattern needs, and how many it has.
    labels: HashMap<At, (usize, usize)>,
}

impl Marker<'_, '_> {
    /// The first and the last place of a searched range, which lie just outside it.
    fn around(&self, (start, end): (At, At)) -> ((usize, usize), (usize, usize)) {
        let (line, column) = self.dump.texts.line_and_column(start);
        let last = if start == end {
            self.dump.texts.line_and_column(end)
        } else {
            let before = At { offset: end.offset - 1, ..end };
            let (line, column) = self.dump.texts.line_and_column(before);
            (line, column + 1)
        };
        ((line, column - 1), last)
    }
    fn count_labels(&mut self, outcome: &Outcome) {
        let mut count = outcome.notes.len() + usize::from(outcome.shows_itself());
        if outcome.shows_search() {
            let (first, last) = self.around(outcome.searched);
            count += if first.0 == last.0 { 1 } else { 2 };
        }
        self.labels.entry(outcome.pattern).or_default().0 += count;
    }
    fn label(&mut self, outcome: &Outcome) -> String {
        let place = if outcome.pattern.text == self.dump.check_file {
            self.dump.texts.line_and_column(outcome.pattern).0.to_string()
        } else {
            format!("imp{}", outcome.pattern.text - self.dump.first_implicit + 1)
        };
        let mut label = format!("{}:{place}", outcome.kind_name());
        let (needed, made) = self.labels.entry(outcome.pattern).or_default();
        if *needed > 1 {
            label += &format!("'{made}");
            *made += 1;
        }
        label
    }
    /// Adds the marks of one annotation, one for each line that it covers.
    fn add(&mut self, outcome: &Outcome, style: Style, range: ((usize, usize), (usize, usize))) {
        let ((first, from), (last, to)) = range;
        let good = outcome.state == State::Good && outcome.found.is_some();
        let label = self.label(outcome);
        for line in first..=last {
            let mut style = style.clone();
            if line != first {
                style.head = style.middle;
                style.note.clear();
            }
            if line != last {
                style.tail = style.middle;
            }
            self.marks.push(Mark {
                number: self.next,
                label: label.clone(),
                first: line == first,
                line,
                from: if line == first { from } else { 1 },
                to: (line == last).then_some(to),
                style,
                good,
            });
        }
        self.next += 1;
    }
    /// The places that the marks of a range cover, or its start if nothing was found there.
    fn covered(&self, range: Option<(At, At)>, start: At) -> ((usize, usize), (usize, usize)) {
        let (from, to) = range.unwrap_or((start, start));
        let first = self.dump.texts.line_and_column(from);
        if from == to {
            return (first, first);
        }
        (first, self.dump.texts.line_and_column(At { offset: to.offset - 1, ..to }))
    }
    fn outcome(&mut self, outcome: &Outcome) {
        let error = outcome.state.is_error();
        let (first, last) = self.around(outcome.searched);
        let whole = first.0 == last.0;
        if outcome.shows_search() {
            let (tail, note, end) = match whole {
                true => ('}', "search range (exclusive bounds)", last),
                false => (' ', "search range start (exclusive)", first),
            };
            self.add(outcome, Style::of_search(error, '{', tail, note), (first, end));
        }
        let start = outcome.found.map_or(outcome.searched.0, |found| found.0);
        if outcome.shows_itself() {
            self.add(outcome, outcome.style(), self.covered(outcome.found, start));
        }
        for note in &outcome.notes {
            self.add(outcome, Style::of_note(note, error), self.covered(note.range, start));
        }
        if outcome.shows_search() && !whole {
            let style = Style::of_search(error, '}', ' ', "search range end (exclusive)");
            self.add(outcome, style, (last, last));
        }
    }
}

/// The lines of the input that aren't shown, unless dots would take more room.
fn show_hidden(out: &mut Output, hidden: &mut Output, width: usize) {
    const DOTS: usize = 3;
    if hidden.bytes.iter().filter(|byte| **byte == b'\n').count() <= DOTS {
        out.bytes.append(&mut hidden.bytes);
        return;
    }
    for _ in 0..DOTS {
        out.colored(Color::Gray, format!("{:>width$}", '.'));
        out.print("\n");
    }
    hidden.bytes.clear();
}

impl Dump<'_, '_> {
    /// Shows a text with all outcomes.
    pub fn show(&self, out: &mut Output, input: &[u8], outcomes: &[Outcome]) {
        let mut marker = Marker { dump: self, marks: Vec::new(), next: 0, labels: HashMap::new() };
        outcomes.iter().for_each(|outcome| marker.count_labels(outcome));
        outcomes.iter().for_each(|outcome| marker.outcome(outcome));
        let mut marks = marker.marks;
        marks.sort_by_key(|mark| (mark.line, mark.number));
        out.print("Input was:\n<<<<<<\n");
        // LLVM asks here whether there are colours, which leaves these codes.
        out.colored(Color::Bold, "");
        self.show_lines(out, input, &marks);
        out.print(">>>>>>\n");
    }
    fn show_lines(&self, out: &mut Output, input: &[u8], mut marks: &[Mark]) {
        let lines: Vec<_> = input.split_inclusive(|byte| *byte == b'\n').collect();
        let width = self.width(lines.len(), marks);
        let mut hidden = Output { color: out.color, ..Output::default() };
        let mut last_shown = None;
        for line in 1..=lines.len().max(marks.last().map_or(0, |mark| mark.line)) {
            let next = self.next_wanted(line, marks);
            last_shown = next.filter(|next| *next == line).or(last_shown);
            let near = last_shown.is_some_and(|last| last + self.context >= line)
                || next.is_some_and(|next| line + self.context >= next);
            let out = if near {
                show_hidden(out, &mut hidden, width);
                &mut *out
            } else {
                &mut hidden
            };
            let (here, after) = marks.split_at(marks.partition_point(|mark| mark.line == line));
            marks = after;
            let content = lines.get(line - 1).copied().unwrap_or_default();
            out.colored(Color::Gray, format!("{line:>width$}: "));
            self.show_line(out, content, here);
            here.iter().for_each(|mark| mark.show(out, width, content.len()));
        }
        show_hidden(out, &mut hidden, width);
    }
    /// The width of the labels and the numbers of the lines.
    fn width(&self, lines: usize, marks: &[Mark]) -> usize {
        let label = marks.iter().map(|mark| mark.label.len()).max().unwrap_or(0);
        let digits = lines.max(1).to_string().len();
        (label.max(digits) + 3).max(self.label_width)
    }
    /// The next line that the filter lets through.
    fn next_wanted(&self, line: usize, marks: &[Mark]) -> Option<usize> {
        let wanted = |mark: &&Mark| match self.filter {
            Filter::All | Filter::AnnotationFull => true,
            Filter::Annotation => mark.first,
            Filter::Error => mark.first && mark.style.error,
        };
        if self.filter == Filter::All {
            return Some(line);
        }
        marks.iter().find(wanted).map(|mark| mark.line)
    }
    /// Shows a line of the input. With colours, what no pattern matched has a background.
    fn show_line(&self, out: &mut Output, content: &[u8], marks: &[Mark]) {
        out.start(Color::Bold);
        if self.verbose {
            out.start(Color::OnCyan)
        } else {
            out.reset()
        }
        let mut was_matched = false;
        for (column, byte) in (1..).zip(content) {
            let covers = |mark: &Mark| {
                mark.good && mark.from <= column && mark.to.is_none_or(|to| column <= to)
            };
            let matched = self.verbose && out.color && marks.iter().any(covers);
            match (was_matched, matched) {
                (false, true) => out.reset(),
                (true, false) => out.start(Color::OnCyan),
                _ => {}
            }
            was_matched = matched;
            // The space stands for the newline.
            out.bytes.push(if *byte == b'\n' { b' ' } else { *byte });
        }
        out.reset();
        out.print("\n");
    }
}

impl Mark {
    fn show(&self, out: &mut Output, width: usize, length: usize) {
        let mut text =
            format!("{:<width$} {}{}", self.label, " ".repeat(self.from), self.style.head);
        let mut column = self.from + 1;
        while self.to.is_none_or(|to| column < to) && column <= length {
            text.push(self.style.middle);
            column += 1;
        }
        if self.to.is_some_and(|to| column <= to) {
            text.push(self.style.tail);
            column += 1;
        }
        if !self.style.note.is_empty() {
            text += &" ".repeat((length + 2).saturating_sub(column));
            text.push(' ');
            text += &self.style.note;
        }
        text.push('\n');
        out.colored(self.style.color, text);
    }
}
