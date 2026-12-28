//! `canonicalize`: brings every operation into its usual form.
//!
//! The options follow `mlir/lib/Transforms/Canonicalizer.cpp` of LLVM 23.1.4.

use forklift_ir::Context;
use forklift_ir::rewrite::Pattern;
use forklift_rewrite::greedy::{self, Config, Tidy};
use forklift_rewrite::patterns::Patterns;

use crate::options::{Kind, OptionDef, Options};
use crate::pass::{Failed, Pass, Setup};

/// The pass.
pub fn pass() -> Pass {
    let start = |setup: &Setup<'_>| -> Result<crate::pass::Run, String> {
        let patterns = Patterns::new(setup.cx, chosen(setup.cx, setup.options)?);
        let options = setup.options.clone();
        Ok(Box::new(move |job| {
            let config = Config { stop: job.stop, ..config(&options) };
            let done = greedy::run(job.cx, job.body, job.op, &patterns, &config);
            // It is no failure to stop before all is in its usual form, except in tests.
            let must_finish = options.flag("test-convergence");
            if must_finish && !done.finished { Err(Failed) } else { Ok(()) }
        }))
    };
    Pass::with_options("canonicalize", "Canonicalize operations", options(), start)
        .titled("CanonicalizerPass")
}

fn options() -> Vec<OptionDef> {
    let levels = Kind::Choice(&["disabled", "normal", "aggressive"]);
    vec![
        OptionDef::new("top-down", Kind::Flag, true, "Look at the first operations first"),
        OptionDef::new("region-simplify", levels, "normal", "How much to do to the blocks"),
        OptionDef::new("max-iterations", Kind::Int, 10, "The most rounds, or -1 for no limit"),
        OptionDef::new("max-num-rewrites", Kind::Int, -1, "The most rewrites in one round"),
        OptionDef::new(
            "test-convergence",
            Kind::Flag,
            false,
            "Fail if there is still something to do after the last round",
        ),
        OptionDef::new(
            "cse-between-iterations",
            Kind::Flag,
            false,
            "Remove operations that do the same after each round",
        ),
        OptionDef::list("filter-dialects", Kind::Text, "Use the patterns of these dialects only"),
        OptionDef::list("disable-patterns", Kind::Text, "Don't use the patterns with these names"),
        OptionDef::list("enable-patterns", Kind::Text, "Use the patterns with these names only"),
    ]
}

fn config(options: &Options) -> Config<'static> {
    let tidy = match options.text("region-simplify") {
        "disabled" => Tidy::Nothing,
        "normal" => Tidy::Unused,
        _ => Tidy::AndMerge,
    };
    Config {
        top_down: options.flag("top-down"),
        tidy,
        max_rounds: options.limit("max-iterations"),
        max_rewrites: options.limit("max-num-rewrites"),
        cse: options.flag("cse-between-iterations"),
        ..Config::default()
    }
}

/// The patterns that the options leave.
fn chosen(cx: &Context, options: &Options) -> Result<Vec<Pattern>, String> {
    let dialects = options.texts("filter-dialects");
    if let Some(name) = dialects.iter().find(|name| cx.dialect(name).is_none()) {
        return Err(format!("there is no dialect '{name}'"));
    }
    let mut all =
        Patterns::canonical(cx, |dialect| dialects.is_empty() || dialects.contains(&dialect.name));
    let (off, on) = (options.texts("disable-patterns"), options.texts("enable-patterns"));
    all.retain(|pattern| {
        !off.contains(&pattern.name) && (on.is_empty() || on.contains(&pattern.name))
    });
    Ok(all)
}
