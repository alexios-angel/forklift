//! Pipelines: which passes run, in which order, and on which operations. Their text form is MLIR's,
//! as in `builtin.module(func.func(canonicalize,cse{...}))`.
//!
//! The rules and messages follow `mlir/lib/Pass/PassRegistry.cpp` and `mlir/lib/Pass/Pass.cpp` of
//! LLVM 23.1.4.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use forklift_ir::Context;
use forklift_ir::data::OpName;
use forklift_ir::dialect::Trait;

use crate::options::{OptionDef, Options};
use crate::pass::{On, Pass};

/// The anchor of a pipeline that runs on any operation that is isolated from above.
const ANY: &str = "any";

/// Passes to run one after the other on operations of one kind, or on any that they fit.
#[derive(Clone, Debug, PartialEq)]
pub struct Pipeline {
    /// The name of the kind of operation. Without one, all that are isolated will do.
    anchor: Option<String>,
    pub(crate) steps: Vec<Step>,
}

/// One thing that a pipeline does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Pass(Use),
    /// Runs pipelines on the operations directly inside, on each the first that fits.
    Inside(Vec<Pipeline>),
}

/// A pass and what its options are set to.
#[derive(Clone, Debug)]
pub struct Use {
    /// The pass.
    pub pass: Arc<Pass>,
    /// Its options.
    pub options: Options,
}

impl PartialEq for Use {
    fn eq(&self, other: &Self) -> bool {
        self.pass.name == other.pass.name && self.options == other.options
    }
}

impl From<Pass> for Use {
    fn from(pass: Pass) -> Self {
        Arc::new(pass).into()
    }
}
impl From<Arc<Pass>> for Use {
    fn from(pass: Arc<Pass>) -> Self {
        let options = Options::new(&pass.options);
        Self { pass, options }
    }
}

/// What to do with a pass for another kind of operation than the pipeline's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nesting {
    /// Run it on those inside.
    Implicit,
    /// Refuse it.
    Explicit,
}

impl Pipeline {
    /// A pipeline for the operations with a name.
    #[must_use]
    pub fn on(name: &str) -> Self {
        Self { anchor: (name != ANY).then(|| name.to_owned()), steps: Vec::new() }
    }
    /// The name of the operations that it is for, or `any`.
    #[must_use]
    pub fn anchor(&self) -> &str {
        self.anchor.as_deref().unwrap_or(ANY)
    }
    /// How many things it does one after the other.
    #[must_use]
    pub fn len(&self) -> usize {
        self.steps.len()
    }
    /// Whether it does nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
    /// Adds a pass at the end.
    ///
    /// # Errors
    /// If the pass is for another kind of operation, and may not be put into a pipeline inside.
    pub fn add(&mut self, new: impl Into<Use>, nesting: Nesting) -> Result<(), String> {
        let new = new.into();
        if let (On::Op(wanted), Some(anchor)) = (&new.pass.on, &self.anchor)
            && wanted != anchor
        {
            if nesting == Nesting::Explicit {
                return Err(format!(
                    "Can't add pass '{}' restricted to '{wanted}' on a PassManager intended to run \
                     on '{anchor}', did you intend to nest?",
                    new.pass.title
                ));
            }
            let mut inside = Self::on(wanted);
            inside.steps.push(Step::Pass(new));
            self.add_inside(inside);
        } else {
            self.steps.push(Step::Pass(new));
        }
        Ok(())
    }
    /// Adds a pipeline to run on the operations directly inside.
    pub fn add_inside(&mut self, pipeline: Pipeline) {
        self.steps.push(Step::Inside(vec![pipeline]));
    }
    /// Whether it can run on operations with a name.
    pub(crate) fn fits(&self, cx: &Context, name: OpName) -> bool {
        if let Some(anchor) = &self.anchor {
            return cx.op_name(name) == anchor;
        }
        let is_isolated = cx.op_def(name).is_some_and(|def| def.has(Trait::IsolatedFromAbove));
        is_isolated
            && self.steps.iter().all(|step| match step {
                Step::Pass(one) => one.pass.on.fits(cx, name),
                Step::Inside(_) => true,
            })
    }
    /// Joins pipelines that follow each other, so that each operation inside is done with before the
    /// next one is begun.
    ///
    /// # Errors
    /// If a pass can't run on the operations that its pipeline is for.
    pub(crate) fn join(&mut self, cx: &Context) -> Result<(), String> {
        let mut steps = Vec::<Step>::new();
        for step in std::mem::take(&mut self.steps) {
            let Step::Inside(new) = step else {
                steps.push(step);
                continue;
            };
            if let Some(Step::Inside(all)) = steps.last_mut()
                && !collide(cx, all, &new)
            {
                merge(all, new);
            } else {
                steps.push(Step::Inside(new));
            }
        }
        for step in &mut steps {
            match step {
                Step::Inside(all) => all.iter_mut().try_for_each(|one| one.join(cx))?,
                Step::Pass(one) => self.check(cx, one)?,
            }
        }
        self.steps = steps;
        Ok(())
    }
    fn check(&self, cx: &Context, one: &Use) -> Result<(), String> {
        let Some(anchor) = &self.anchor else { return Ok(()) };
        let name = cx.name(anchor);
        if cx.op_def(name).is_none() || one.pass.on.fits(cx, name) {
            return Ok(());
        }
        Err(format!(
            "unable to schedule pass '{}' on a PassManager intended to run on '{anchor}'!",
            one.pass.title
        ))
    }
    /// Writes it over several lines, as `--dump-pass-pipeline` does.
    #[must_use]
    pub fn pretty(&self) -> String {
        self.show(Some(0))
    }
    /// Its text in one line, or over several, so far to the right.
    fn show(&self, indent: Option<usize>) -> String {
        let new_line = |indent: Option<usize>| {
            indent.map_or(String::new(), |indent| format!("\n{:indent$}", ""))
        };
        let inner = indent.map(|indent| indent + 2);
        let parts = self.steps.iter().flat_map(|step| match step {
            Step::Pass(one) => vec![one.pass.name.clone() + &one.options.show()],
            Step::Inside(all) => all.iter().map(|one| one.show(inner)).collect(),
        });
        let parts: Vec<_> = parts.map(|part| new_line(inner) + &part).collect();
        format!("{}({}{})", self.anchor(), parts.join(","), new_line(indent))
    }
}

impl Display for Pipeline {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.show(None))
    }
}

/// Whether an operation could fit pipelines of both lists. One for any operation may only join
/// others if it doesn't fit theirs, or it would run too early.
fn collide(cx: &Context, some: &[Pipeline], others: &[Pipeline]) -> bool {
    let fits = |any: &Pipeline, other: &Pipeline| {
        other.anchor.as_ref().is_none_or(|anchor| any.fits(cx, cx.name(anchor)))
    };
    let any_fits = |some: &[Pipeline], others: &[Pipeline]| {
        let any = some.iter().find(|one| one.anchor.is_none());
        any.is_some_and(|any| others.iter().any(|other| fits(any, other)))
    };
    any_fits(some, others) || any_fits(others, some)
}

fn merge(all: &mut Vec<Pipeline>, new: Vec<Pipeline>) {
    for one in new {
        match all.iter_mut().find(|old| old.anchor == one.anchor) {
            Some(old) => old.steps.extend(one.steps),
            None => all.push(one),
        }
    }
    // The one for any operation comes last.
    all.sort_by(|a, b| (a.anchor.is_none(), &a.anchor).cmp(&(b.anchor.is_none(), &b.anchor)));
}

/// Several passes under one name.
#[derive(Clone, Debug)]
pub struct Shorthand {
    /// The name.
    pub name: &'static str,
    /// What it does, in one line.
    pub summary: &'static str,
    /// Its options.
    pub options: Arc<[OptionDef]>,
    /// Adds the passes to a pipeline.
    pub build: fn(&Registry, &Options, &mut Pipeline) -> Result<(), String>,
}

/// The passes that a text can name.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    /// The passes.
    pub passes: Vec<Arc<Pass>>,
    /// Names for several passes at once.
    pub shorthands: Vec<Shorthand>,
}

impl Registry {
    /// The pass with a name.
    #[must_use]
    pub fn pass(&self, name: &str) -> Option<&Arc<Pass>> {
        self.passes.iter().find(|pass| pass.name == name)
    }
    /// Adds a pass, or the passes that a name stands for, with options as in a text.
    ///
    /// # Errors
    /// If there is no such name, an option is wrong, or the pass doesn't fit.
    pub fn add(
        &self,
        to: &mut Pipeline,
        name: &str,
        options: &str,
        nesting: Nesting,
    ) -> Result<(), String> {
        let explain = |error| format!("{error}\nfailed to add `{name}` with options `{options}`");
        if let Some(shorthand) = self.shorthands.iter().find(|one| one.name == name) {
            let mut values = Options::new(&shorthand.options);
            values.parse(options, self).map_err(explain)?;
            return (shorthand.build)(self, &values, to).map_err(explain);
        }
        let mut new = Use::from(self.pass(name).ok_or_else(|| unknown(name))?.clone());
        new.options.parse(options, self).map_err(explain)?;
        to.add(new, nesting)
    }
    /// Reads a pipeline with the kind of operation around it, such as `builtin.module(cse)`.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn parse(&self, text: &str) -> Result<Pipeline, String> {
        let text = text.trim();
        let parts = text.strip_suffix(')').and_then(|text| text.split_once('('));
        let Some((anchor, inside)) = parts.filter(|(anchor, _)| !anchor.is_empty()) else {
            return Err(
                "expected pass pipeline to be wrapped with the anchor operation type, e.g. \
                        'builtin.module(...)'"
                    .to_owned(),
            );
        };
        let mut pipeline = Pipeline::on(anchor.trim_end());
        self.parse_into(inside, &mut pipeline)?;
        Ok(pipeline)
    }
    /// Reads passes with commas between them, and adds them to a pipeline.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn parse_into(&self, text: &str, pipeline: &mut Pipeline) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }
        let elements = elements(text).map_err(|(at, message)| point_at(text, at, &message))?;
        self.check_names(text, &elements)?;
        self.build(&elements, pipeline)
    }
    fn check_names(&self, text: &str, elements: &[Element<'_>]) -> Result<(), String> {
        for one in elements {
            if !one.inside.is_empty() {
                self.check_names(text, &one.inside)?;
            } else if self.pass(one.name).is_none()
                && !self.shorthands.iter().any(|known| known.name == one.name)
            {
                return Err(point_at(text, one.at, &unknown(one.name)));
            }
        }
        Ok(())
    }
    fn build(&self, elements: &[Element<'_>], to: &mut Pipeline) -> Result<(), String> {
        for one in elements {
            if one.inside.is_empty() {
                self.add(to, one.name, one.options, Nesting::Explicit)?;
                continue;
            }
            let mut inside = Pipeline::on(one.name);
            self.build(&one.inside, &mut inside).map_err(|error| {
                format!("{error}\nfailed to add `{}` with options `` to inner pipeline", one.name)
            })?;
            to.add_inside(inside);
        }
        Ok(())
    }
}

fn unknown(name: &str) -> String {
    format!("'{name}' does not refer to a registered pass or pass pipeline")
}

/// Shows a place in the text of a pipeline.
fn point_at(text: &str, at: usize, message: &str) -> String {
    let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let line = text[start..].lines().next().unwrap_or_default();
    let number = text[..at].matches('\n').count() + 1;
    let column = text[start..at].chars().count() + 1;
    format!(
        "MLIR Textual PassPipeline Parser:{number}:{column}: error: {message}\n{line}\n{:>column$}",
        "^"
    )
}

/// A name in the text of a pipeline: a pass, or a kind of operation with a pipeline inside.
struct Element<'a> {
    name: &'a str,
    /// Where the name is in the text.
    at: usize,
    options: &'a str,
    inside: Vec<Element<'a>>,
}

/// Takes the text of a pipeline apart, without a look at what the names mean.
struct Scanner<'a> {
    text: &'a str,
    at: usize,
    /// The lists that are open, the innermost last. Each is what its owner has inside.
    open: Vec<Vec<Element<'a>>>,
}

/// The elements of a text. An error comes with its place.
fn elements(text: &str) -> Result<Vec<Element<'_>>, (usize, String)> {
    let mut scanner = Scanner { text, at: 0, open: vec![Vec::new()] };
    loop {
        if scanner.element()? {
            continue;
        }
        scanner.close_lists()?;
        if scanner.at == text.len() {
            break;
        }
        if !scanner.skip(',') {
            return scanner.fail("expected ',' after parsing pipeline");
        }
    }
    if scanner.open.len() > 1 {
        return scanner.fail("encountered unbalanced parentheses while parsing pipeline");
    }
    Ok(scanner.open.pop().unwrap_or_default())
}

impl<'a> Scanner<'a> {
    fn fail<T>(&self, message: &str) -> Result<T, (usize, String)> {
        Err((self.at, message.to_owned()))
    }
    fn skip(&mut self, sign: char) -> bool {
        let found = self.text[self.at..].starts_with(sign);
        self.at += if found { sign.len_utf8() } else { 0 };
        found
    }
    fn skip_blanks(&mut self) {
        self.at = self.text.len() - self.text[self.at..].trim_start().len();
    }
    fn list(&mut self) -> &mut Vec<Element<'a>> {
        self.open.last_mut().expect("the outer list stays")
    }
    /// Reads a name with its options. Tells whether a list begins after it.
    fn element(&mut self) -> Result<bool, (usize, String)> {
        let (text, start) = (self.text, self.at);
        self.skip_blanks();
        let end = text[start..].find([',', '(', ')', '{']).map_or(text.len(), |size| start + size);
        let mut new = Element {
            name: text[start..end].trim(),
            at: self.at.min(end),
            options: "",
            inside: Vec::new(),
        };
        self.at = end;
        if self.skip('(') {
            self.list().push(new);
            self.open.push(Vec::new());
            return Ok(true);
        }
        if text[end..].starts_with('{') {
            let Some(close) = closing_brace(text, end) else {
                return self.fail("missing closing '}' while processing pass options");
            };
            new.options = &text[end + 1..close];
            self.at = close + 1;
            self.skip_blanks();
        }
        self.list().push(new);
        Ok(false)
    }
    /// Reads the signs that end lists.
    fn close_lists(&mut self) -> Result<(), (usize, String)> {
        while self.text[self.at..].starts_with(')') {
            let done = self.open.pop().expect("the outer list stays");
            let Some(owner) = self.open.last_mut().and_then(|around| around.last_mut()) else {
                return self.fail(
                    "encountered extra closing ')' creating unbalanced parentheses while parsing \
                     pipeline",
                );
            };
            owner.inside = done;
            self.at += 1;
            self.skip_blanks();
        }
        Ok(())
    }
}

/// The brace that closes the one at a place.
fn closing_brace(text: &str, at: usize) -> Option<usize> {
    let mut depth = 0;
    text[at..].bytes().enumerate().find_map(|(size, letter)| {
        match letter {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(at + size)
    })
}
