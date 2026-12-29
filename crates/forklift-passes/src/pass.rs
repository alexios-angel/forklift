//! What a pass is, and what it can use while it runs.

use std::fmt::{self, Debug, Formatter};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId, OpRef};
use forklift_ir::data::OpName;
use forklift_ir::dialect::Trait;
use forklift_ir::location::{Diagnostic, Loc, Severity};
use forklift_ir::symbol::is_symbol;

use crate::options::{OptionDef, Options};
use crate::pipeline::Registry;

/// A pass has failed, and none of those after it may run. It has said why with [`Job::say`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Failed;

/// What a pass does to each operation that it runs on. Other threads may run it at the same time.
pub type Run = Box<dyn Fn(&mut Job<'_>) -> Result<(), Failed> + Send + Sync>;

/// Gets a pass ready with its options, once for a whole module.
type Start = Arc<dyn Fn(&Setup<'_>) -> Result<Run, String> + Send + Sync>;

/// A pass: something that changes a module, or looks at it.
#[derive(Clone)]
pub struct Pass {
    /// Its name in a pipeline.
    pub name: String,
    /// Its name in reports.
    pub title: String,
    /// What it does, in one line.
    pub summary: String,
    /// What it runs on.
    pub on: On,
    /// Its options.
    pub options: Arc<[OptionDef]>,
    /// What it counts: names, and what they mean.
    pub counts: &'static [(&'static str, &'static str)],
    pub(crate) start: Start,
}

impl Debug for Pass {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "Pass({})", self.name)
    }
}

/// The operations that a pass can run on. All have to be isolated from above.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum On {
    /// All.
    Any,
    /// Those with a name.
    Op(String),
    /// Functions.
    Function,
    /// Those that others can refer to by name.
    Symbol,
}

impl On {
    pub(crate) fn fits(&self, cx: &Context, name: OpName) -> bool {
        match self {
            Self::Any => true,
            Self::Op(wanted) => cx.op_name(name) == wanted,
            Self::Function => cx.op_def(name).is_some_and(|def| def.interfaces.function.is_some()),
            Self::Symbol => cx.op_def(name).is_some_and(|def| def.has(Trait::Symbol)),
        }
    }
    /// Whether it fits an operation, whose name fits already.
    pub(crate) fn fits_op(&self, cx: &Context, op: OpRef<'_>) -> bool {
        // A module without a name isn't a symbol.
        self.fits(cx, op.name()) && (*self != Self::Symbol || is_symbol(cx, op))
    }
}

/// What there is when a pass gets ready.
pub struct Setup<'a> {
    /// The context of the module.
    pub cx: &'a Context,
    /// The options of the pass.
    pub options: &'a Options,
    /// All passes, for those that run others.
    pub registry: &'a Registry,
}

impl Pass {
    /// A pass without options.
    pub fn new(
        name: &str,
        summary: &str,
        run: impl Fn(&mut Job<'_>) -> Result<(), Failed> + Send + Sync + 'static,
    ) -> Self {
        let run = Arc::new(run);
        Self::with_options(name, summary, [], move |_| {
            let run = run.clone();
            Ok(Box::new(move |job| run(job)))
        })
    }
    /// A pass with options. `start` gets it ready, and gives what to do to each operation.
    pub fn with_options(
        name: &str,
        summary: &str,
        options: impl Into<Arc<[OptionDef]>>,
        start: impl Fn(&Setup<'_>) -> Result<Run, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.to_owned(),
            title: name.to_owned(),
            summary: summary.to_owned(),
            on: On::Any,
            options: options.into(),
            counts: &[],
            start: Arc::new(start),
        }
    }
    /// Gives it another name in reports.
    #[must_use]
    pub fn titled(mut self, title: &str) -> Self {
        title.clone_into(&mut self.title);
        self
    }
    /// Has it run on operations with this name only.
    #[must_use]
    pub fn only_on(mut self, name: &str) -> Self {
        self.on = On::Op(name.to_owned());
        self
    }
    /// Has it run on functions only, of whatever dialect.
    #[must_use]
    pub fn only_on_functions(mut self) -> Self {
        self.on = On::Function;
        self
    }
    /// Has it run only on operations that others can refer to by name.
    #[must_use]
    pub fn only_on_symbols(mut self) -> Self {
        self.on = On::Symbol;
        self
    }
    /// Says what it counts.
    #[must_use]
    pub fn counting(mut self, counts: &'static [(&'static str, &'static str)]) -> Self {
        self.counts = counts;
        self
    }
}

/// A place in an outer body: the stub that stands for the body inside.
#[derive(Clone, Copy)]
pub(crate) struct Around<'a> {
    pub body: &'a Body,
    pub stub: OpId,
}

/// One run of a pass, on one operation.
pub struct Job<'a> {
    /// The context of the module.
    pub cx: &'a Context,
    /// The body that the operation is in, or whose root it is.
    pub body: &'a mut Body,
    /// The operation. The pass may change what is in it and its attributes, and nothing else.
    pub op: OpId,
    /// Whether there is an operation around it.
    pub is_inside: bool,
    /// Set if somebody wants the pass to end early. Then it doesn't matter what is left behind.
    pub stop: Option<&'a AtomicBool>,
    pub(crate) said: &'a mut Vec<Diagnostic>,
    pub(crate) counts: &'a [AtomicU64],
}

impl Job<'_> {
    /// The operation, to read it.
    #[must_use]
    pub fn target(&self) -> OpRef<'_> {
        self.body.op(self.op)
    }
    /// Tells the user something. An error doesn't stop the pass: return [`Failed`] for that.
    #[allow(clippy::boxed_local)] // That is how messages are made.
    pub fn say(&mut self, message: Box<Diagnostic>) {
        self.said.push(*message);
    }
    /// Shows lines of text to the user, which aren't about a place in the module.
    pub fn show(&mut self, text: String) {
        self.say(Diagnostic::new(Severity::Plain, Loc::UNKNOWN, text));
    }
    /// Shows lines of text as part of the output.
    pub fn print(&mut self, text: String) {
        self.say(Diagnostic::new(Severity::Output, Loc::UNKNOWN, text));
    }
    /// Tells the user what is wrong, and gives what the pass has to return then.
    pub fn fail(&mut self, message: Box<Diagnostic>) -> Failed {
        self.say(message);
        Failed
    }
    /// Adds to the count with this number in [`Pass::counts`].
    pub fn count(&self, number: usize, more: usize) {
        self.counts[number].fetch_add(more as u64, Ordering::Relaxed);
    }
}
