//! Gives the reader broken texts. It may refuse them, but it may never panic, and what it accepts has
//! to come back when it is printed.
//!
//! A normal test run takes a moment for this. For a longer one:
//! `FUZZ_SECONDS=600 cargo test --release -p forklift-all --test fuzz -- --nocapture`

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};

use forklift_all::dialects;
use forklift_ir::Context;
use forklift_ir::body::Body;
use forklift_ir::text::{PrintOptions, bytes_to_text, parse, print_op};
use forklift_ir::verify::verify;

/// Random numbers, the same in every run with the same start (xorshift64*).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, limit: usize) -> usize {
        let limit = u64::try_from(limit.max(1)).unwrap();
        usize::try_from((self.next() >> 8) % limit).unwrap()
    }
    fn part<'a>(&mut self, text: &'a [u8], longest: usize) -> &'a [u8] {
        let start = self.below(text.len());
        let end = (start + 1 + self.below(longest)).min(text.len());
        text.get(start..end).unwrap_or(&[])
    }
}

/// The parts between the marks of MLIR's own test files.
fn samples(folder: &Path, found: &mut Vec<Vec<u8>>) {
    let mut paths: Vec<_> =
        std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            samples(&path, found);
        } else if path.extension().is_some_and(|end| end == "mlir") {
            let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
            found.extend(text.split("// -----").map(|part| part.as_bytes().to_vec()));
        }
    }
}

const PIECES: [&str; 24] = [
    "<",
    ">",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "\"",
    "%0",
    "^bb0",
    "#a = ",
    "!a = ",
    ": ",
    "->",
    "loc(",
    "dense<",
    "x",
    "0x",
    "-",
    "99999999999999999999",
    "affine_map<",
    "i16777216",
    "\\FF",
];

fn mutate(random: &mut Random, samples: &[Vec<u8>]) -> Vec<u8> {
    let mut text = samples[random.below(samples.len())].clone();
    for _ in 0..=random.below(6) {
        let at = random.below(text.len() + 1);
        let end = (at + random.below(12)).min(text.len());
        let new = match random.below(6) {
            0 => Vec::new(),
            1 => vec![random.next().to_le_bytes()[0]],
            2 => PIECES[random.below(PIECES.len())].as_bytes().to_vec(),
            3 => random.part(&text, 60).to_vec(),
            4 => {
                let other = random.below(samples.len());
                random.part(&samples[other], 200).to_vec()
            }
            _ => random.part(&text, 8).repeat(1 + random.below(40)),
        };
        let end = if random.below(2) == 0 { at } else { end };
        text.splice(at..end, new);
    }
    text
}

fn read(cx: &Context, text: &str) -> Result<Body, String> {
    let source = cx.add_source("t", text);
    let body = parse(cx, source, 0..text.len()).map_err(|errors| errors[0].render(cx))?;
    verify(cx, body.op(body.root())).map_err(|error| error.render(cx))?;
    Ok(body)
}

/// Reads a text, and if it is right prints it and reads that. The result says if it was right.
fn check(cx: &Context, bytes: &[u8]) -> bool {
    let Ok(body) = read(cx, &bytes_to_text(bytes)) else { return false };
    for (generic, locations) in [(false, true), (true, false)] {
        let print = |body: &Body, local_scope| {
            let options =
                PrintOptions { generic, locations, local_scope, ..PrintOptions::default() };
            print_op(cx, body.op(body.root()), &options)
        };
        let text = print(&body, false);
        let again = read(cx, &text).unwrap_or_else(|e| panic!("can't read again: {e}{text}"));
        // Two maps can be different and look the same, as in MLIR: `d0 + (d1 + 1)` has no
        // parentheses. They get two names at first, and one later. So names aren't compared.
        assert_eq!(print(&body, true), print(&again, true));
    }
    true
}

/// Checks texts until the time is over. Gives how many there were, and how many were right.
fn fuzz(samples: &[Vec<u8>], seed: u64, end: Instant) -> (u64, u64) {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (mut texts, mut right) = (0, 0);
    let context = || Context::new(dialects()).with_unregistered(true);
    let mut cx = context();
    while Instant::now() < end {
        // Making a context takes longer than most texts do.
        if texts % 100 == 0 {
            cx = context();
        }
        let text = mutate(&mut random, samples);
        let result = catch_unwind(AssertUnwindSafe(|| check(&cx, &text)));
        let Ok(good) = result else {
            panic!("from this text:\n{}", String::from_utf8_lossy(&text));
        };
        texts += 1;
        right += u64::from(good);
    }
    (texts, right)
}

#[test]
fn broken_texts() {
    let number = |name: &str| std::env::var(name).ok().and_then(|value| value.parse().ok());
    let start: u64 = number("FUZZ_START").unwrap_or(1);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let mut all = Vec::new();
    samples(&folder.join("mlir"), &mut all);
    samples(&folder.join("generic"), &mut all);
    let end = Instant::now() + Duration::from_secs(number("FUZZ_SECONDS").unwrap_or(2));
    let (all, mut texts, mut right) = (&all, 0, 0);
    std::thread::scope(|scope| {
        let start = |thread| scope.spawn(move || fuzz(all, start * 1000 + thread, end));
        for thread in [0, 1, 2, 3].map(start) {
            let counts = thread.join().expect("no panic");
            (texts, right) = (texts + counts.0, right + counts.1);
        }
    });
    println!("{texts} texts, {right} of them right");
    assert!(right > 0 && texts > right);
}
