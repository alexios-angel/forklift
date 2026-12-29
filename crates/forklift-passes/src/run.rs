//! Runs a pipeline over a module.
//!
//! The order of what happens follows `mlir/lib/Pass/Pass.cpp` of LLVM 23.1.4. Operations with a body
//! of their own are worked on by many threads at once. What they say comes in the order of the
//! module, however the threads were scheduled.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use forklift_ir::Context;
use forklift_ir::body::{Body, OpId};
use forklift_ir::location::Diagnostic;
use forklift_ir::verify::{verify_in, verify_level};

use crate::pass::{Around, Failed, Job, On, Run, Setup};
use crate::pipeline::{Pipeline, Registry, Step};

/// How to run a pipeline.
#[derive(Clone, Copy)]
pub struct Settings<'a> {
    /// Whether the module is checked after each pass.
    pub check: bool,
    /// The number of threads. The result is the same with any.
    pub threads: usize,
    /// Another thread sets it to end the run early, for example after Ctrl-C.
    pub stop: Option<&'a AtomicBool>,
}

impl Default for Settings<'_> {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        Self { check: true, threads, stop: None }
    }
}

/// A pipeline that is ready to run.
pub struct Ready {
    pipeline: Pipeline,
    acts: Vec<Act>,
}

enum Act {
    Pass { title: String, on: On, run: Run, counts: Vec<AtomicU64> },
    Inside(Vec<Ready>),
}

impl Ready {
    /// Gets a pipeline ready.
    ///
    /// # Errors
    /// If a pass can't run where it is, or doesn't like its options.
    pub fn new(cx: &Context, registry: &Registry, mut pipeline: Pipeline) -> Result<Self, String> {
        pipeline.join(cx)?;
        Self::start(cx, registry, pipeline)
    }
    fn start(cx: &Context, registry: &Registry, pipeline: Pipeline) -> Result<Self, String> {
        let start = |step: &Step| match step {
            Step::Pass(one) => {
                let run = (one.pass.start)(&Setup { cx, options: &one.options, registry })?;
                let counts = one.pass.counts.iter().map(|_| AtomicU64::new(0)).collect();
                let (title, on) = (one.pass.title.clone(), one.pass.on.clone());
                Ok(Act::Pass { title, on, run, counts })
            }
            Step::Inside(all) => {
                let all = all.iter().map(|one| Self::start(cx, registry, one.clone()));
                Ok(Act::Inside(all.collect::<Result<_, String>>()?))
            }
        };
        let acts = pipeline.steps.iter().map(start).collect::<Result<_, String>>()?;
        Ok(Self { pipeline, acts })
    }
    /// Runs it on an operation of a body. The result is what the passes and the checks had to say.
    ///
    /// # Errors
    /// The same, if a pass failed or left something wrong behind.
    pub fn run(
        &self,
        cx: &Context,
        body: &mut Body,
        op: OpId,
        settings: &Settings<'_>,
    ) -> Result<Vec<Diagnostic>, Vec<Diagnostic>> {
        let name = body.name(op);
        let anchor = self.pipeline.anchor();
        if anchor != "any" && cx.op_name(name) != anchor {
            let message = format!("can't run '{anchor}' pass manager on '{}' op", cx.op_name(name));
            return Err(vec![*Diagnostic::error(body.loc(op), message)]);
        }
        let mut said = Vec::new();
        let runner = Runner { cx, settings: *settings, around: Vec::new() };
        match runner.pipeline(self, body, op, &mut said) {
            Ok(()) => Ok(said),
            Err(Failed) => Err(said),
        }
    }
}

/// Runs pipelines in one body.
struct Runner<'a> {
    cx: &'a Context,
    settings: Settings<'a>,
    /// The places of the bodies around this one, from the inside out.
    around: Vec<Around<'a>>,
}

/// Work on the operations inside another one, each of which has a body of its own.
struct Task<'r> {
    stub: OpId,
    pipeline: &'r Ready,
    child: Option<Arc<Body>>,
    said: Vec<Diagnostic>,
    result: Result<(), Failed>,
}

impl Runner<'_> {
    fn pipeline(
        &self,
        ready: &Ready,
        body: &mut Body,
        op: OpId,
        said: &mut Vec<Diagnostic>,
    ) -> Result<(), Failed> {
        for act in &ready.acts {
            if self.settings.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
                return Err(Failed);
            }
            match act {
                Act::Inside(all) => self.inside(all, body, op, said)?,
                Act::Pass { title, on, run, counts } => {
                    self.can_run((title, on), body, op, said)?;
                    let is_inside = body.parent(op).is_some() || !self.around.is_empty();
                    let stop = self.settings.stop;
                    run(&mut Job { cx: self.cx, body, op, is_inside, stop, said, counts })?;
                }
            }
            if self.settings.check {
                self.check(body, op, matches!(act, Act::Pass { .. }), said)?;
            }
        }
        Ok(())
    }
    fn can_run(
        &self,
        (title, on): (&str, &On),
        body: &Body,
        op: OpId,
        said: &mut Vec<Diagnostic>,
    ) -> Result<(), Failed> {
        let here = body.op(op);
        let problem = match here.def(self.cx) {
            None => "trying to schedule a pass on an unregistered operation".to_owned(),
            Some(def) if !def.has(forklift_ir::dialect::Trait::IsolatedFromAbove) => {
                "trying to schedule a pass on an operation not marked as 'IsolatedFromAbove'"
                    .to_owned()
            }
            Some(_) if !on.fits_op(self.cx, here) => {
                format!("trying to schedule pass '{title}' on an unsupported operation")
            }
            Some(_) => return Ok(()),
        };
        said.push(*here.op_error(self.cx, &problem));
        Err(Failed)
    }
    /// Checks an operation after a pass, or only what isn't in isolated operations inside, since those
    /// were checked after their own passes.
    fn check(
        &self,
        body: &Body,
        op: OpId,
        all: bool,
        said: &mut Vec<Diagnostic>,
    ) -> Result<(), Failed> {
        let here = body.op(op);
        let outer = self.around.iter().map(|place| place.body.op(place.stub).parent());
        let around: Vec<_> = std::iter::once(here.parent()).chain(outer).flatten().collect();
        let check = if all { verify_in } else { verify_level };
        check(self.cx, here, &around).map_err(|error| {
            said.push(*error);
            Failed
        })
    }
    /// Runs pipelines on the operations directly inside another one. If it fails for one of them, the
    /// others still get their turn.
    fn inside(
        &self,
        pipelines: &[Ready],
        body: &mut Body,
        op: OpId,
        said: &mut Vec<Diagnostic>,
    ) -> Result<(), Failed> {
        let blocks = body.regions(op).iter().flat_map(|&region| body.region_blocks(region));
        let ops = blocks.flat_map(|block| body.block_ops(block));
        let fitting = |op| {
            let name = body.name(op);
            pipelines.iter().find(|one| one.pipeline.fits(self.cx, name))
        };
        let found: Vec<_> = ops.filter_map(|op| Some((op, fitting(op)?))).collect();
        let mut tasks: Vec<_> = found
            .into_iter()
            .map(|(stub, pipeline)| {
                let child = body.take_child(stub);
                Task { stub, pipeline, child, said: Vec::new(), result: Ok(()) }
            })
            .collect();
        self.at_once(&mut tasks, body);
        for task in &mut tasks {
            // An isolated operation that uses values from outside has no body of its own.
            match task.child.take() {
                Some(child) => body.put_child(task.stub, child),
                None => {
                    task.result = self.pipeline(task.pipeline, body, task.stub, &mut task.said);
                }
            }
        }
        let mut result = Ok(());
        for task in tasks {
            said.extend(task.said);
            result = result.and(task.result);
        }
        result
    }
    /// Works on the bodies of several operations with as many threads as there may be.
    fn at_once(&self, tasks: &mut [Task<'_>], body: &Body) {
        let threads = self.settings.threads.min(tasks.len());
        if threads <= 1 {
            tasks.iter_mut().for_each(|task| self.task(task, body, self.settings.threads));
            return;
        }
        let next = AtomicUsize::new(0);
        let tasks: Vec<_> = tasks.iter_mut().map(Mutex::new).collect();
        let work = || {
            while let Some(task) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) {
                let mut task = task.lock().unwrap_or_else(PoisonError::into_inner);
                self.task(&mut task, body, 1);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..threads {
                scope.spawn(work);
            }
            work();
        });
    }
    fn task(&self, task: &mut Task<'_>, body: &Body, threads: usize) {
        let Some(child) = task.child.as_mut().map(Arc::make_mut) else { return };
        let mut around = vec![Around { body, stub: task.stub }];
        around.extend(&self.around);
        let settings = Settings { threads, ..self.settings };
        let runner = Runner { cx: self.cx, settings, around };
        task.result = runner.pipeline(task.pipeline, child, child.root(), &mut task.said);
    }
}
