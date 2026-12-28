//! The passes that a command line asks for: as options, such as `--cse --canonicalize=top-down=0`, or
//! in one text, `--pass-pipeline='builtin.module(cse)'`.

use clap::{Arg, ArgAction, ArgMatches, Args, Command, FromArgMatches};
use forklift_ir::Context;
use forklift_ir::body::{Body, OpId};
use forklift_ir::location::{Diagnostic, Loc};
use forklift_passes::pipeline::{Nesting, Pipeline, Registry};
use forklift_passes::run::{Ready, Settings};

const PIPELINE: &str = "pass-pipeline";
const DUMP: &str = "dump-pass-pipeline";

/// What the command line says about passes.
#[derive(Default)]
pub struct PassArgs {
    pipeline: Option<String>,
    /// Passes and their options, in the order of the command line.
    list: Vec<(String, String)>,
    /// Whether the pipeline is shown before it runs.
    dump: bool,
}

/// The names of all passes, and what they do.
fn names() -> Vec<(String, String)> {
    let registry = crate::opt::passes();
    let passes = registry.passes.iter().map(|pass| (pass.name.clone(), pass.summary.clone()));
    let shorthands = registry.shorthands.iter().map(|one| (one.name.into(), one.summary.into()));
    let mut names: Vec<_> = passes.chain(shorthands).collect();
    names.sort();
    names
}

impl Args for PassArgs {
    fn augment_args(command: Command) -> Command {
        let pipeline = Arg::new(PIPELINE).long(PIPELINE).short('p').value_name("PIPELINE");
        let dump = Arg::new(DUMP).long(DUMP).action(ArgAction::SetTrue);
        let passes = names().into_iter().map(|(name, summary)| {
            Arg::new(name.clone())
                .long(name)
                .help(summary)
                .action(ArgAction::Append)
                .num_args(0..=1)
                .require_equals(true)
                .default_missing_value("")
                .value_name("OPTIONS")
                .help_heading("Passes, which run in the order in which they are given")
        });
        command
            .arg(pipeline.help("The passes to run, such as 'builtin.module(func.func(cse))'"))
            .arg(dump.help("Show the passes before they run"))
            .args(passes)
    }
    fn augment_args_for_update(command: Command) -> Command {
        Self::augment_args(command)
    }
}

impl FromArgMatches for PassArgs {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let mut found = Vec::new();
        for (name, _) in names() {
            let places = matches.indices_of(&name).into_iter().flatten();
            let options = matches.get_many::<String>(&name).into_iter().flatten();
            found.extend(places.zip(options).map(|(at, one)| (at, name.clone(), one.clone())));
        }
        found.sort();
        Ok(Self {
            pipeline: matches.get_one::<String>(PIPELINE).cloned(),
            list: found.into_iter().map(|(_, name, options)| (name, options)).collect(),
            dump: matches.get_flag(DUMP),
        })
    }
    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl PassArgs {
    fn pipeline(&self, registry: &Registry, on: &str) -> Result<Pipeline, String> {
        let mut pipeline = Pipeline::on(on);
        match &self.pipeline {
            Some(_) if !self.list.is_empty() => {
                let message = "option can't be used with individual pass options";
                return Err(format!("'-{PIPELINE}' {message}"));
            }
            Some(text) => pipeline = registry.parse(text)?,
            None => {
                for (name, options) in &self.list {
                    registry.add(&mut pipeline, name, options, Nesting::Implicit)?;
                }
            }
        }
        Ok(pipeline)
    }
    /// Runs the passes on an operation. A mistake in the command line is a message without a place.
    pub fn run(
        &self,
        cx: &Context,
        registry: &Registry,
        settings: &Settings<'_>,
        body: &mut Body,
        op: OpId,
    ) -> Result<(), Vec<Diagnostic>> {
        let tell = |message: String| vec![*Diagnostic::error(Loc::UNKNOWN, message)];
        let pipeline = self.pipeline(registry, cx.op_name(body.name(op))).map_err(tell)?;
        if self.dump {
            eprintln!("Pass Manager with {} passes:\n{}", pipeline.len(), pipeline.pretty());
        }
        if pipeline.is_empty() && self.pipeline.is_none() {
            return Ok(());
        }
        let ready = Ready::new(cx, registry, pipeline).map_err(tell)?;
        let said = match body.child_mut(op) {
            Some(child) => ready.run(cx, child, child.root(), settings),
            None => ready.run(cx, body, op, settings),
        };
        said.map(|said| said.into_iter().for_each(|message| cx.remark(message)))
    }
}
