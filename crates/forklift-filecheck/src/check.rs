//! Checking a text against the directives of a check file.
//!
//! Follows `llvm/lib/FileCheck/FileCheck.cpp` of LLVM 23.1.4.

use std::ops::Range;
use std::rc::Rc;

use crate::Request;
use crate::directives::{Check, Directive};
use crate::number::Variables;
use crate::pattern::{Found, Kind, Miss, Pattern};
use crate::text::{At, Output, Piece, Severity, Texts};

/// What became of one search for a pattern.
pub struct Outcome {
    pub kind: Kind,
    pub count: usize,
    /// Where the pattern is.
    pub pattern: At,
    pub state: State,
    pub found: Option<(At, At)>,
    pub searched: (At, At),
    pub notes: Vec<Note>,
}

/// More about an outcome.
pub struct Note {
    pub text: String,
    pub range: Option<(At, At)>,
    /// Whether it is a guess at the place that was meant.
    pub guess: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Good,
    /// Found, though it shouldn't be there.
    Excluded,
    WrongLine,
    /// Found where another `-DAG` was found before.
    Discarded,
    /// Not found, though it should be there.
    Missing,
    InvalidPattern,
}

/// A problem was found and told.
pub struct Failed;

type Result<T> = std::result::Result<T, Failed>;

pub struct Checker<'r, 'a> {
    pub request: &'r Request,
    pub texts: &'r Texts<'a>,
    pub variables: Variables<'a>,
    pub out: &'r mut Output,
    /// All outcomes, if they will be shown in the input.
    pub outcomes: Option<Vec<Outcome>>,
}

fn range(text: Piece<'_>, found: Found) -> (At, At) {
    let found = text.skip(found.start).first(found.length);
    (found.at, found.end())
}

/// How many lines end in a text, and where the first one after that begins.
fn newlines(text: &[u8]) -> (usize, Option<usize>) {
    let mut count = 0;
    let mut first = None;
    let mut at = 0;
    while let Some(next) = text[at..].iter().position(|byte| b"\n\r".contains(byte)) {
        at += next;
        // `\r\n` is one newline.
        let pair = matches!(text[at..], [b'\r', b'\n', ..] | [b'\n', b'\r', ..]);
        at += 1 + usize::from(pair);
        count += 1;
        first = first.or(Some(at));
    }
    (count, first)
}

impl<'a> Checker<'_, 'a> {
    /// Checks a whole text. The result says whether everything was as expected.
    pub fn check(&mut self, mut checks: &[Check<'a>], mut text: Piece<'a>) -> bool {
        let mut good = true;
        let mut first = true;
        loop {
            let label = checks.iter().position(|check| check.main.pattern.kind == Kind::Label);
            let (these, rest) = checks.split_at(label.map_or(checks.len(), |label| label + 1));
            let Ok(end) = self.region_end(label.map(|label| &these[label]), text) else {
                return false;
            };
            // What the command line defines is needed in the first region.
            if !first && self.request.enable_var_scope {
                self.variables.clear_local();
            }
            good &= self.region(these, text.first(end)).is_ok();
            if label.is_none() {
                return good;
            }
            (checks, text, first) = (rest, text.skip(end), false);
        }
    }
    /// Each label cuts the text, so that a problem before it doesn't hide those after it. The
    /// result is where the label ends, or the text if there is none.
    fn region_end(&mut self, label: Option<&Check<'a>>, text: Piece<'a>) -> Result<usize> {
        let Some(label) = label else { return Ok(text.bytes.len()) };
        let found = self.find_counted(&label.main, text)?;
        Ok(found.start + found.length)
    }
    fn region(&mut self, checks: &[Check<'a>], mut region: Piece<'a>) -> Result<()> {
        for check in checks {
            let found = self.one(check, region)?;
            region = region.skip(found.start + found.length);
        }
        Ok(())
    }
    /// Checks one directive, and those that stand before it.
    fn one(&mut self, check: &Check<'a>, text: Piece<'a>) -> Result<Found> {
        let mut nots = Vec::new();
        let start = self.dags(&check.before, text, &mut nots)?;
        let rest = text.skip(start);
        let found = self.find_counted(&check.main, rest)?;
        let skipped = rest.first(found.start);
        if !self.lines_fit(&check.main, skipped) {
            self.wrong_line(&check.main, rest, found);
            return Err(Failed);
        }
        self.nots(&nots, skipped)?;
        Ok(Found { start: start + found.start, ..found })
    }
    /// Finds a pattern as often as it must be found.
    fn find_counted(&mut self, directive: &Directive<'a>, text: Piece<'a>) -> Result<Found> {
        let mut first = None;
        let mut end = 0;
        for count in 1..=directive.pattern.count {
            let rest = text.skip(end);
            let found = self.find(directive, count, rest)?;
            self.report_found(true, directive, count, rest, found)?;
            first = first.or(Some(end + found.start));
            end += found.start + found.length;
        }
        let start = first.unwrap_or(0);
        Ok(Found { start, length: end - start })
    }
    /// Finds a pattern that must be there.
    fn find(&mut self, directive: &Directive<'a>, count: usize, text: Piece<'a>) -> Result<Found> {
        directive.pattern.find(text, &mut self.variables).map_err(|miss| {
            let _ = self.report_miss(true, directive, count, text, miss);
            Failed
        })
    }
    /// Whether the lines between the last match and this one are as the directive says.
    fn lines_fit(&mut self, directive: &Directive<'a>, skipped: Piece<'a>) -> bool {
        let (count, first) = newlines(skipped.bytes);
        let wrong = match (directive.pattern.kind, count) {
            (Kind::Next | Kind::Empty, 0) => "is on the same line as previous match",
            (Kind::Next | Kind::Empty, 2..) => "is not on the line after the previous match",
            (Kind::Same, 1..) => "is not on the same line as the previous match",
            _ => return true,
        };
        let suffix = match directive.pattern.kind {
            Kind::Next => "NEXT",
            Kind::Empty => "EMPTY",
            _ => "SAME",
        };
        let message = format!("{}-{suffix}: {wrong}", directive.prefix);
        self.show(directive.pattern.at, Severity::Error, &message, None);
        self.show(skipped.end(), Severity::Note, "'next' match was here", None);
        self.show(skipped.at, Severity::Note, "previous match ended here", None);
        if directive.pattern.kind != Kind::Same
            && let Some(first) = first
        {
            let message = "non-matching line after previous match is here";
            self.show(skipped.skip(first).at, Severity::Note, message, None);
        }
        false
    }
    fn wrong_line(&mut self, directive: &Directive<'a>, text: Piece<'a>, found: Found) {
        let Some(outcomes) = &mut self.outcomes else { return };
        match outcomes.last_mut().filter(|_| self.request.verbose) {
            Some(last) => last.state = State::WrongLine,
            None => outcomes.push(outcome(directive, State::WrongLine, text, Some(found))),
        }
    }
    /// Checks that no pattern of a `-NOT` is in a text.
    fn nots(&mut self, nots: &[&Directive<'a>], text: Piece<'a>) -> Result<()> {
        let mut result = Ok(());
        for directive in nots {
            let reported = match directive.pattern.find(text, &mut self.variables) {
                Ok(found) => self.report_found(false, directive, 1, text, found),
                Err(miss) => self.report_miss(false, directive, 1, text, miss),
            };
            result = result.and(reported);
        }
        result
    }
    /// Checks the `-DAG` directives, and the `-NOT` ones between them. The result is where the
    /// last group of `-DAG` ends; the `-NOT` ones after it are added to `nots`.
    fn dags<'d>(
        &mut self,
        before: &'d [Rc<Directive<'a>>],
        text: Piece<'a>,
        nots: &mut Vec<&'d Directive<'a>>,
    ) -> Result<usize> {
        let mut start = 0;
        // The matches of the group so far, in order.
        let mut group: Vec<Range<usize>> = Vec::new();
        for (number, directive) in before.iter().enumerate() {
            if directive.pattern.kind == Kind::Not {
                nots.push(directive);
                continue;
            }
            self.dag(directive, text, start, &mut group)?;
            let next = before.get(number + 1);
            if next.is_some_and(|next| next.pattern.kind == Kind::Dag) {
                continue;
            }
            let skipped = text.skip(start).first(group[0].start - start);
            self.nots(nots, skipped)?;
            nots.clear();
            start = group[group.len() - 1].end;
            group.clear();
        }
        Ok(start)
    }
    /// Finds the pattern of a `-DAG` where no other one of its group was found.
    fn dag(
        &mut self,
        directive: &Directive<'a>,
        text: Piece<'a>,
        start: usize,
        group: &mut Vec<Range<usize>>,
    ) -> Result<()> {
        let mut next = 0;
        let mut from = start;
        let found = loop {
            let rest = text.skip(from);
            let found = self.find(directive, 1, rest)?;
            if self.request.very_verbose {
                self.report_found(true, directive, 1, rest, found)?;
            }
            let place = from + found.start..from + found.start + found.length;
            if self.request.allow_dag_overlap {
                let all = group.pop().unwrap_or(place.clone());
                group.push(all.start.min(place.start)..all.end.max(place.end));
                break place;
            }
            while group.get(next).is_some_and(|old| old.end <= place.start) {
                next += 1;
            }
            let Some(old) = group.get(next).filter(|old| old.start < place.end).cloned() else {
                group.insert(next, place.clone());
                break place;
            };
            self.discard(text, &old);
            from = old.end;
            next += 1;
        };
        if self.request.very_verbose {
            return Ok(());
        }
        let found = Found { start: found.start, length: found.len() };
        self.report_found(true, directive, 1, text, found)
    }
    fn discard(&mut self, text: Piece<'a>, old: &Range<usize>) {
        if !self.request.very_verbose {
            return;
        }
        if let Some(outcomes) = &mut self.outcomes {
            if let Some(last) = outcomes.last_mut() {
                last.state = State::Discarded;
            }
            return;
        }
        let old = text.skip(old.start).first(old.len());
        let message = "match discarded, overlaps earlier DAG match here";
        self.show(old.at, Severity::Note, message, Some((old.at, old.end())));
    }

    fn show(&mut self, at: At, severity: Severity, message: &str, range: Option<(At, At)>) {
        self.texts.show(self.out, at, severity, message, range);
    }
    /// Tells that a pattern was found, if that is wrong or if everything is to be told.
    fn report_found(
        &mut self,
        expected: bool,
        directive: &Directive<'a>,
        count: usize,
        text: Piece<'a>,
        found: Found,
    ) -> Result<()> {
        let pattern = &directive.pattern;
        let hidden =
            !self.request.verbose || !self.request.very_verbose && pattern.kind == Kind::End;
        if expected && hidden {
            return Ok(());
        }
        let notes = self.found_notes(pattern);
        if !expected || self.outcomes.is_none() {
            let (severity, kind) = match expected {
                true => (Severity::Remark, "expected"),
                false => (Severity::Error, "excluded"),
            };
            let message = summary(directive, count, &format!("{kind} string found in input"));
            self.show(pattern.at, severity, &message, None);
            self.show_found(range(text, found), &notes);
        }
        if let Some(outcomes) = &mut self.outcomes {
            let state = if expected { State::Good } else { State::Excluded };
            outcomes.push(Outcome { notes, ..outcome(directive, state, text, Some(found)) });
        }
        if expected { Ok(()) } else { Err(Failed) }
    }
    /// What a match put into the pattern and into variables.
    fn found_notes(&self, pattern: &Pattern<'a>) -> Vec<Note> {
        let substitutions = pattern.substitution_notes(&self.variables).into_iter();
        let substitutions = substitutions.map(|text| Note { text, range: None, guess: false });
        let captures = pattern.captures(&self.variables).into_iter().map(|(name, value)| Note {
            text: format!("captured var \"{name}\""),
            range: Some((value.at, value.end())),
            guess: false,
        });
        substitutions.chain(captures).collect()
    }
    fn show_found(&mut self, place: (At, At), notes: &[Note]) {
        self.show(place.0, Severity::Note, "found here", Some(place));
        for note in notes {
            let at = note.range.map_or(place.0, |range| range.0);
            self.show(at, Severity::Note, &note.text, note.range);
        }
    }
    /// Tells that a pattern wasn't found, if that is wrong or if everything is to be told.
    fn report_miss(
        &mut self,
        expected: bool,
        directive: &Directive<'a>,
        count: usize,
        text: Piece<'a>,
        miss: Miss,
    ) -> Result<()> {
        let pattern = &directive.pattern;
        let mut notes = Vec::new();
        let mut state = if expected { State::Missing } else { State::Good };
        if let Miss::Invalid(problems) = miss {
            state = State::InvalidPattern;
            problems.iter().for_each(|problem| problem.show(self.texts, self.out));
            notes.extend(problems.into_iter().map(|problem| problem.message));
        }
        if state == State::Good && !self.request.very_verbose {
            return Ok(());
        }
        let own = notes.len();
        notes.extend(pattern.substitution_notes(&self.variables));
        notes.extend(pattern.attempt_note());
        if state != State::Good || self.outcomes.is_none() {
            if state != State::InvalidPattern {
                let (severity, kind) = match expected {
                    true => (Severity::Error, "expected"),
                    false => (Severity::Remark, "excluded"),
                };
                let what = format!("{kind} string not found in input");
                self.show(pattern.at, severity, &summary(directive, count, &what), None);
                self.show(text.at, Severity::Note, "scanning from here", None);
            }
            notes[own..].iter().for_each(|note| self.show(text.at, Severity::Note, note, None));
        }
        let mut notes: Vec<_> =
            notes.into_iter().map(|text| Note { text, range: None, guess: false }).collect();
        if expected && let Some(at) = pattern.likely_place(text) {
            self.show(at, Severity::Note, "possible intended match here", None);
            let text = "possible intended match".to_owned();
            notes.push(Note { text, range: Some((at, at)), guess: true });
        }
        if let Some(outcomes) = &mut self.outcomes {
            outcomes.push(Outcome { notes, ..outcome(directive, state, text, None) });
        }
        if state == State::Good { Ok(()) } else { Err(Failed) }
    }
}

fn outcome(
    directive: &Directive<'_>,
    state: State,
    text: Piece<'_>,
    found: Option<Found>,
) -> Outcome {
    Outcome {
        kind: directive.pattern.kind,
        count: directive.pattern.count,
        pattern: directive.pattern.at,
        state,
        found: found.map(|found| range(text, found)),
        searched: (text.at, text.end()),
        notes: Vec::new(),
    }
}

fn summary(directive: &Directive<'_>, count: usize, what: &str) -> String {
    let all = directive.pattern.count;
    let counted = if all > 1 { format!(" ({count} out of {all})") } else { String::new() };
    format!("{}: {what}{counted}", directive.name())
}
