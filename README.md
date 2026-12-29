<p align="center">
  <img src="docs/banner.svg" width="100%" alt="Forklift: MLIR in pure Rust, with Python on top. A yellow forklift lifts a crate marked my.op from one level of a shelf to the next. The levels hold scf.for, cf.br and llvm.br.">
</p>

<p align="center">
  <a href="https://github.com/alexios-angel/forklift/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/alexios-angel/forklift/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <img alt="Rust 1.88 or later" src="https://img.shields.io/badge/Rust-1.88%2B-b7410e?logo=rust">
  <img alt="Python 3.11 or later" src="https://img.shields.io/badge/Python-3.11%2B-3776ab?logo=python&logoColor=white">
  <img alt="Follows LLVM 23.1.4" src="https://img.shields.io/badge/follows-LLVM%2023.1.4-ffb020">
  <img alt="No LLVM, C or C++ to build" src="https://img.shields.io/badge/LLVM%20to%20build-none-2ea043">
  <a href="LICENSE"><img alt="Licence: Apache-2.0 WITH LLVM-exception" src="https://img.shields.io/badge/licence-Apache--2.0%20WITH%20LLVM--exception-555"></a>
</p>

<p align="center">
  <a href="#-spot-the-difference">Spot the difference</a> ·
  <a href="#-compiler-code-in-five-minutes">Learn</a> ·
  <a href="#-try-it">Try it</a> ·
  <a href="#-from-python">Python</a> ·
  <a href="#-from-rust">Rust</a> ·
  <a href="#-what-works-today">What works</a> ·
  <a href="#-under-the-hood">Insides</a> ·
  <a href="#-why-believe-it">Why believe it?</a>
</p>

**A forklift picks up a load and sets it down at another level, which is what this does with code.** 😎

A compiler doesn't turn your program into machine code in one jump. It carries the program down, level
by level, and at each level the code looks a little more like what a processor does.
[MLIR](https://mlir.llvm.org), a part of LLVM, is one format for all of those levels, and many
compilers are built on it. Forklift is MLIR remade in pure Rust, and you can drive it from Python.

- **No LLVM to build.** No CMake and no C++ either. Rust is all that it needs.
- **The same text.** What Forklift covers, it prints as `mlir-opt` does, down to the byte. That goes for
  error messages too.
- **Strangers are welcome.** Code from a dialect that it has never heard of is read, kept and printed.
- **Python that you may know already.** The API is [xDSL](https://xdsl.dev)'s. The work is done in
  Rust, so reading a module is [about 90 times as fast](#-how-fast-is-it).

| You are | Start here |
|---|---|
| 👀 just looking | [Spot the difference](#-spot-the-difference) |
| 🌱 new to compilers | [Compiler code in five minutes](#-compiler-code-in-five-minutes) |
| 🐍 at home in Python, or in xDSL | [Run a café](#-from-python) |
| 🦀 building a compiler in Rust | [A café as data](#-from-rust) |
| 🔧 typing `mlir-opt` in your sleep | [The command](#-the-command), and [what works today](#-what-works-today) |
| 🧠 here for the insides | [Under the hood](#-under-the-hood) |

> [!NOTE]
> Forklift is young. It covers a part of MLIR and is no replacement for the whole. Today it reads,
> checks, changes and writes code, and has the first passes that make code simpler. The ones that
> carry it down a level come later.

## 👀 Spot the difference

This function should give back the bigger of two numbers, but there is a slip in it:

```mlir
func.func @bigger(%a: i32, %b: i32) -> i32 {
  %first = "my.greater"(%a, %b) : (i32, i32) -> i1
  cf.cond_br %first, ^done(%a : i32), ^done(%first : i1)
^done(%result: i32):
  return %result : i32
}
```

If `%a` is greater, it jumps to `^done` with `%a`. If not, it should jump there with `%b`, but it takes
along `%first`, which is only a yes or a no (`i1`, one bit). `^done` wants a number of 32 bits.

Two programs were asked. One is LLVM's own `mlir-opt`, in C++. The other is Forklift.

**A**

```text
bigger.mlir:3:3: error: type mismatch for bb argument #0 of successor #1
  cf.cond_br %first, ^done(%a : i32), ^done(%first : i1)
  ^
bigger.mlir:3:3: note: see current operation: "cf.cond_br"(%0, %arg0, %0)[^bb1, ^bb1] <{operandSegmentSizes = array<i32: 1, 1, 1>}> : (i1, i32, i1) -> ()
```

**B**

```text
bigger.mlir:3:3: error: type mismatch for bb argument #0 of successor #1
  cf.cond_br %first, ^done(%a : i32), ^done(%first : i1)
  ^
bigger.mlir:3:3: note: see current operation: "cf.cond_br"(%0, %arg0, %0)[^bb1, ^bb1] <{operandSegmentSizes = array<i32: 1, 1, 1>}> : (i1, i32, i1) -> ()
```

<details>
<summary><b>Which one is Forklift?</b></summary>

You can't tell, and that is the idea. 😄 The two are the same, byte for byte. So your editor, your
scripts and your tests that know `mlir-opt` know Forklift as well.

</details>

## 🌱 Compiler code in five minutes

**Levels.** Say you want something done ten times. The higher the level, the more the code says what
you mean. The lower the level, the closer it is to the machine:

| Level | What it knows | How it says "ten times" |
|---|---|---|
| `scf` | loops and ifs | `scf.for %i = %zero to %ten step %one { ... }` |
| `cf` | only jumps | `cf.cond_br %more, ^again, ^done` |
| `llvm` | what LLVM turns into machine code | `llvm.cond_br %more, ^again, ^done` |

Such a set of words is called a **dialect**. Going from one to the next is called **lowering**. Anyone
can add a dialect: machine learning has some, chips have some, and your café could have one.

**Operations.** Nearly every line is an operation, and all of them are built the same way:

```text
%c = "my.less"(%a, %b) {kind = 3 : i64} : (i32, i32) -> i1
──    ───────  ──────   ──────────────    ────────────────
│        │       │            │                 └ types: what goes in, and what comes out
│        │       │            └ attributes: what is known before the program runs
│        │       └ operands: the values that it uses
│        └ the operation: `less`, from the dialect `my`
└ the result: a new value, which never changes afterwards
```

That is the form that works for all of them. Many also have a shorter one, such as
`cf.cond_br %c, ^yes, ^no`. You can read MLIR now. The rest are words for how operations are stacked:

| Word | What it is |
|---|---|
| value, `%a` | the result of an operation, or an argument of a block |
| block, `^done` | operations that run one after the other. The last one says where to go next |
| region, `{ ... }` | blocks that belong to an operation, such as the body of a function |
| module | the operation around everything else. A file is one |
| verifier | what checks that the code makes sense, before anything is done with it |
| pass | a step that changes the code: makes it faster, smaller, or takes it down a level |
| IR | intermediate representation: what a compiler has in its hands between your program and machine code. All of the above is IR |

Now [try it](#-try-it), or go straight on and [run a café](#-run-a-café).

## 🚀 Try it

The [releases page](https://github.com/alexios-angel/forklift/releases) has it ready to run, for Linux
(x86-64 and ARM) and for Windows (x86-64):

- **The command** is in the archive for your platform: `forklift-…-x86_64-unknown-linux-gnu.tar.gz`,
  for example. Unpack it and put `forklift` where your other programs are.
- **The Python package** needs [Python](https://www.python.org) 3.11 or later. The page has the commands
  that install it, for [uv](https://docs.astral.sh/uv/) and for pip.

`SHA256SUMS` is there too, to check what you downloaded.

Windows may warn you, because the files aren't signed. On macOS you have to build it yourself. For
that, get [Rust](https://rustup.rs) and then:

```sh
git clone https://github.com/alexios-angel/forklift
cd forklift
cargo install --locked --path crates/forklift-cli   # the command `forklift`
pip install .   # the Python package, best in an environment of its own
```

Then save the function from above as `bigger.mlir` and ask for yourself:

```sh
forklift opt --allow-unregistered-dialect bigger.mlir
```

The option says that you know about `my.greater`, which is from no dialect that Forklift has. Put
`%b : i32` in place of `%first : i1`, and it prints the function.

## 🐍 From Python

Code that is written for xDSL moves over by writing `forklift` for `xdsl` in its imports. This finds
each operation that has an attribute `n`, changes it, and puts another operation behind it:

```python
from forklift import Module
from forklift.dialects.builtin import IntegerAttr, i64
from forklift.dialects.test import TestOp
from forklift.rewriter import InsertPoint, Rewriter

module = Module.from_text('%0 = "test.op"() {n = 1 : i64} : () -> i32')
for op in module.walk():
    if "n" in op.attributes:
        op.attributes["n"] = IntegerAttr(2, i64)
        Rewriter.insert_op(TestOp(operands=op.results), InsertPoint.after(op))
module.verify()
print(module)
```

```mlir
module {
  %0 = "test.op"() {n = 2 : i64} : () -> i32
  "test.op"(%0) : (i32) -> ()
}
```

### ☕ Run a café

A dialect of your own is a few classes. This one makes coffee, and its pot holds three cups. The
`assembly_format` of a class is how its operations are written:

```python
from forklift import VerifyException
from forklift.context import Context
from forklift.dialects.builtin import Builtin, IntegerAttr, i32
from forklift.ir import Dialect
from forklift.irdl import IRDLOperation, irdl_op_definition, operand_def, prop_def, result_def
from forklift.parser import Parser


@irdl_op_definition
class Brew(IRDLOperation):
    """Makes a pot of coffee."""

    name = "cafe.brew"
    cups = prop_def(IntegerAttr)
    pot = result_def(i32)
    assembly_format = "$cups attr-dict"

    def verify_(self):
        if self.cups.value.data > 3:
            raise VerifyException("this pot holds 3 cups")


@irdl_op_definition
class Drink(IRDLOperation):
    """Empties it."""

    name = "cafe.drink"
    pot = operand_def(i32)
    assembly_format = "$pot attr-dict"


cafe = Context()
cafe.load_dialect(Builtin)
cafe.load_dialect(Dialect("cafe", [Brew, Drink], []))

monday = """
%pot = cafe.brew 5 : i32
cafe.drink %pot
"""
module = Parser(cafe, monday, "monday.mlir").parse_module()
try:
    module.verify()
except VerifyException as problem:
    print(problem)

module.ops.first.cups = IntegerAttr(3, i32)
module.verify()
print(module)
```

The mistake is found, with its place in the text. After the repair, the module is fine:

```text
monday.mlir:2:8: error: Operation does not verify: this pot holds 3 cups
%pot = cafe.brew 5 : i32
       ^
monday.mlir:2:8: note: see current operation: %pot = "cafe.brew"() <{cups = 5 : i32}> : () -> i32

module {
  %pot = cafe.brew 3 : i32
  cafe.drink %pot
}
```

<details>
<summary><b>Coming from xDSL?</b> What is different</summary>

- The text is what `mlir-opt` prints, and errors use MLIR's words. They have a file, line and column.
- Python holds handles to what is in Rust. Using one after the thing was erased raises `ErasedError`.
- `Module.from_file` and `Module.from_text` read a module in one step.
- A module can change while it is walked: the operation that the loop has can be moved, replaced or
  erased. Erasing the one that comes next raises `ErasedError`.
- The dialects are `builtin`, `func`, `arith`, `cf`, `scf`, `ub` and `test` for now. Patterns and passes
  aren't there yet in Python.

</details>

## 🦀 From Rust

In Rust a dialect is data. MLIR's own dialects are files like this one, made from LLVM's by a tool, so
that nobody has to type them:

```rust
use forklift_ir::Context;
use forklift_ir::declare::load;
use forklift_ir::text::{PrintOptions, parse, print_op};
use forklift_ir::verify::verify;

let cafe = load(r#"
    name = "cafe"

    [type_constraint.Mug]
    summary = "a mug, measured in millilitres"
    is = "signless(32)"

    [op.pour]
    summary = "pours one mug into another"
    operands = { from = "Mug", into = "Mug" }
    results = { full = "Mug" }
    traits = ["SameOperandsAndResultType"]
    format = "$from `into` $into attr-dict `:` type($full)"
"#).unwrap();

let cx = Context::new(vec![cafe]).with_unregistered(true);
let text = r#"
    %tea = "kitchen.fill"() : () -> i32
    %milk = "kitchen.fill"() : () -> i32
    %cup = cafe.pour %tea into %milk : i32
    "kitchen.serve"(%cup) : (i32) -> ()
"#;
let source = cx.add_source("morning.mlir", text);
let mut module = parse(&cx, source, 0..text.len()).unwrap();
verify(&cx, module.op(module.root())).unwrap();

// Milk goes into the tea, and not the other way round.
let pour = cx.name("cafe.pour");
for op in module.ops_inside(module.regions(module.root())[0]) {
    if module.name(op) == pour {
        let (tea, milk) = (module.operand(op, 0), module.operand(op, 1));
        module.set_operands(op, &[milk, tea]);
    }
}
let after = print_op(&cx, module.op(module.root()), &PrintOptions::default());
assert!(after.contains("%2 = cafe.pour %1 into %0 : i32"));
```

`cafe.pour` got its reader, its printer and its checks from those few lines. What data can't say is
added as a function in Rust: [`forklift-cf`](crates/forklift-cf/src/lib.rs) is a short example.

## 🔧 The command

| Command | Does what this tool of LLVM does |
|---|---|
| `forklift opt FILE` | `mlir-opt`: reads, checks and prints a module |
| `forklift lit PATH...` | `lit`: runs the commands in test files. Its settings are in `lit.toml` files. Not on Windows yet |
| `forklift filecheck CHECKS` | `FileCheck`: compares a text with the patterns in a file |
| `forklift not COMMAND` | `not`: succeeds if a command fails |
| `forklift split-file FILE FOLDER` | `split-file`: writes the parts of a file to files |

### 🧹 Let it tidy up

Someone wrote this price list in a hurry:

```mlir
func.func @price(%cups: i32) -> i32 {
  %two = arith.constant 2 : i32
  %three = arith.constant 3 : i32
  %each = arith.addi %two, %three : i32
  %first = arith.muli %cups, %each : i32
  %again = arith.muli %cups, %each : i32
  %none = arith.subi %first, %again : i32
  %total = arith.addi %first, %none : i32
  %member = arith.constant true
  cf.cond_br %member, ^yes, ^no
^yes:
  return %total : i32
^no:
  return %cups : i32
}
```

`forklift opt --cse --canonicalize price.mlir` runs two passes over it. The first, `cse`, sees that the
price is worked out twice. The second, `canonicalize`, adds 2 and 3, drops what adds nothing, and
follows the only way that can be taken:

```mlir
module {
  func.func @price(%arg0: i32) -> i32 {
    %c5_i32 = arith.constant 5 : i32
    %0 = arith.muli %arg0, %c5_i32 : i32
    return %0 : i32
  }
}
```

`mlir-opt` gives the same text. Its way to write whole pipelines works too:
`--pass-pipeline='builtin.module(func.func(cse,canonicalize{max-iterations=5}))'`.

### Options

The options are LLVM's as well: `--mlir-print-op-generic`, `--split-input-file`, `--verify-diagnostics`
and so on. `forklift opt --help` lists them. An option that Forklift doesn't have is refused by name,
never ignored.

## 📦 What works today

| | |
|---|---|
| ✅ | MLIR's text, read and written: the general form for everything, and the short form of `builtin`, `func`, `arith`, `cf`, `scf` and `ub` |
| ✅ | the checks of those dialects, with MLIR's messages |
| ✅ | dialects of your own, in Rust and in Python, with a syntax of their own |
| ✅ | xDSL's API for reading and changing code |
| ✅ | the passes `canonicalize`, `cse`, `control-flow-sink`, `loop-invariant-code-motion`, `strip-debuginfo`, `symbol-dce`, `symbol-privatize`, `topological-sort` and `trivial-dce`, and two that print: `print-ir` and `print-op-stats` |
| ✅ | MLIR's text for pipelines, and patterns and passes of your own in Rust |
| 🚧 | what `canonicalize` knows: MLIR's rules for `arith`, `cf`, `func`, `scf` and `ub`, except four for `scf` that need the `tensor` dialect |
| ✅ | LLVM's test tools: `lit`, `FileCheck`, `not` and `split-file` |
| ⏳ | patterns and passes in Python, the other passes, `memref`, `llvm`, lowering, LLVM IR as text, C++ and Rust source as output, bytecode, a language server |
| ❌ | dialects for graphics cards and single chips, and plug-ins in C++ |

The measure is MLIR's own test files. They are here as LLVM has them, and a file counts only if all of
it passes. Most of those that fail need a pass or a dialect that isn't there yet.

<details>
<summary><b>The count for each folder</b>, as <code>./progress</code> prints it</summary>

```text
                                      passed  failed  not covered
IR                                        79      21           13
Pass                                       0      30            0
Transforms                                 8      62           22
Analysis                                   0      19            5
Interfaces                                 2       2           18
Rewrite                                    0       1            0
Bytecode                                   1      28            1
Conversion                                 0      63          332
Target/LLVMIR                              0     110          292
mlir-reduce                                1       7            0
mlir-lsp-server                            0      15            0
mlir-pdll                                  0      21            0
Dialect/Builtin                            4       3            0
Dialect/Func                               0       1            3
Dialect/ControlFlow                        3       1            3
Dialect/Arith                              2      14           12
Dialect/SCF                                2      13           30
Dialect/UB                                 2       1            0
Dialect/MemRef                             0      19           13
Dialect/LLVMIR                             0      45           29
total                                    104     476          773
```

For each file that isn't covered, [not-covered.txt](tests/mlir/not-covered.txt) gives the reason:
a dialect that comes later, such as `tensor` or OpenMP, or one that never will.

</details>

For Python the measure is xDSL's own tests, those for the modules that Forklift has as well. They are
unchanged too, and see `forklift` where they import `xdsl`:

| | |
|---:|---|
| 2,389 | pass |
| 0 | fail |
| 256 | want what is different here on purpose, such as the text of `mlir-opt` where xDSL writes its own |
| 213 | aren't covered: they look inside xDSL, or need what comes later |

[not-passing.txt](tests/xdsl/not-passing.txt) names each of the last two kinds with its reason.

## 🧠 Under the hood

```mermaid
flowchart LR
    text["text"] --> reader --> module
    subgraph core ["forklift-ir: the core"]
        reader --- store[("types and attributes, each stored once")]
        module["a module, with an arena for each function"] <--> checks
        printer
    end
    module --> printer --> same["the same text as mlir-opt"]
    dialects["dialects: func, arith, cf, scf, ub, yours"] -. "say what operations look like" .-> core
    python["Python handles"] <--> module
```

- **No web of pointers.** An operation is a row in a table, and what refers to it holds the number of
  the row. A function has tables of its own, so that threads can work on different ones without locks.
- **Numbers are never used twice.** Whoever still holds one of an operation that is gone is told so.
- **Types and attributes are stored once.** Comparing two of them, however large, compares two numbers.
- **Dialects are data.** They say what an operation takes, gives, checks and looks like. The core knows
  only `builtin`.
- **What is unknown is kept, not guessed.** Anything may be true of an operation from an unknown
  dialect, so no check is made up for it, and nothing is dropped.
- **Python holds handles, not copies.** An object is made when Python first touches it. Copying a
  module takes no time, because the copy shares everything until one of the two changes.
- **No unsafe code** outside the Python crate, and a test fails if a crate that builds C gets in.
- **No file may crash it.** Nesting has a limit, and random texts are thrown at the reader.

## ⚡ How fast is it?

A module with 250,001 operations, 16 MB of text, is read, checked and printed. The outputs are the same:

| | Time | Peak memory |
|---|---:|---:|
| `mlir-opt` | 0.97 s | 208 MB |
| `mlir-opt`, one thread | 1.08 s | 225 MB |
| `forklift opt`, one thread | 1.07 s | 180 MB |

Forklift uses one thread for now, and takes as long as `mlir-opt` does with one. With several,
`mlir-opt` is a little faster.

In Python the difference is larger. This is one program, written against xDSL's API, with either of the
two behind it:

| For each of 20,000 operations | xDSL 0.79.0 | Forklift | Times as good |
|---|---:|---:|---:|
| read | 165,996 ns | 1,845 ns | 90.0 |
| print | 17,976 ns | 1,004 ns | 17.9 |
| copy a module, and change the copy | 10,439 ns | 15 ns | 712.0 |
| walk, and look at each operand | 973 ns | 253 ns | 3.9 |
| check | 14,733 ns | 11,682 ns | 1.3 |
| walk | 181 ns | 48 ns | 3.8 |
| make an operation | 14,612 ns | 1,267 ns | 11.5 |
| ask for an operand by its name | 275 ns | 54 ns | 5.1 |
| memory | 1,717 bytes | 498 bytes | 3.4 |

Checking is work that is left: what a class in Python declares is still checked in Python.

Both tables are from one laptop, with the programs taking turns. Repeat them with
[bench/opt.py](bench/opt.py) and [bench/python.py](bench/python.py).

## ✅ Why believe it?

- **MLIR's own tests.** 1,353 test files from LLVM's repository are here unchanged, and their checksums
  are checked. No test is edited, skipped or weakened to make it pass: those that fail are
  [listed](tests/mlir/failing.txt).
- **xDSL's own tests.** 2,858 of them run against the Python package, unchanged. Each one that doesn't
  pass is [listed](tests/xdsl/not-passing.txt) with its reason, and has to go from there once it does.
- **What the real one said.** The output of the real `mlir-opt` for 263 files was recorded once. Forklift
  prints 258 of them the same, byte for byte. The other 5 are
  [named](crates/forklift-cli/tests/generic.rs), with the reason. What it says about mistakes was
  recorded too, and has to be the same.
- **What the real passes did.** 1,812 functions from MLIR's test files went once through five of the
  real passes. Of the 9,060 results Forklift gives 9,057 the same. For the other 3 MLIR
  changes what the function does, and Forklift doesn't: they are
  [named](crates/forklift-cli/tests/passes.rs) too.
- **The judge is judged.** `forklift filecheck` passes all 89 of FileCheck's own tests, and with the
  real `mlir-opt` it gives the same verdict as LLVM's on each of MLIR's test files that are covered.
- **Rubbish in.** Random and broken texts have to give an error, never a crash. Try it for a minute:
  `FUZZ_SECONDS=60 cargo test --release -p forklift-all --test fuzz -- --nocapture`.
- **Who tests the tests?** The code is broken on purpose, and a test should notice. Of 127
  mistakes in the last round, the tests noticed 96, and with those written since then 115.
- **This page is tested too.** Its examples run with the tests.

## 🏁 Which one to use

| If you want | Use |
|---|---|
| everything that MLIR has | [MLIR](https://mlir.llvm.org), in C++ |
| all of that from Rust | [melior](https://github.com/mlir-rs/melior), which needs LLVM |
| to stay in Python, with many dialects and passes | [xDSL](https://xdsl.dev) |
| MLIR's ideas in Rust, with a text format of its own | [pliron](https://github.com/vaivaswatha/pliron) |
| many dialects and passes in Rust today, but not MLIR's exact text | [mliruno](https://github.com/Jabberwocky238/mliruno) |
| MLIR's exact text in Rust, unknown dialects kept, and Python | **Forklift** |

## 🧭 Find your way around

| Where | What | Start reading at |
|---|---|---|
| `crates/forklift-ir` | the core: storage, text, checks, declarations | [body.rs](crates/forklift-ir/src/body.rs), how a module is stored |
| `crates/forklift-func`, `-arith`, `-cf`, `-scf`, `-ub` | the dialects | [cf.toml](crates/forklift-cf/src/cf.toml), then [lib.rs](crates/forklift-cf/src/lib.rs) |
| `crates/forklift-rewrite` | applies patterns until nothing changes, and removes repetitions | [greedy.rs](crates/forklift-rewrite/src/greedy.rs) |
| `crates/forklift-passes` | runs passes over a module | [pass.rs](crates/forklift-passes/src/pass.rs), then [cse.rs](crates/forklift-passes/src/cse.rs) |
| `crates/forklift-cli` | the command | [main.rs](crates/forklift-cli/src/main.rs) |
| `crates/forklift-lit`, `-filecheck` | the test tools | [lit's lib.rs](crates/forklift-lit/src/lib.rs) |
| `crates/forklift-test` | MLIR's `test` dialect, which its own test files use. Only a command built with `--features mlir-test` has it | [test.toml](crates/forklift-test/src/test.toml) |
| `crates/forklift-declare` | makes the dialects' files from LLVM's. Only needed for a new release of LLVM | [main.rs](crates/forklift-declare/src/main.rs) |
| `crates/forklift-python`, `python/forklift` | the Python package: handles in Rust, xDSL's API on top | [arena.rs](crates/forklift-python/src/arena.rs) |
| `tests` | MLIR's and xDSL's test files, recordings of the real tools, and Python's own tests | [test_module.py](tests/test_module.py) |

## 🔨 Hack on it

You need [uv](https://docs.astral.sh/uv/), [Rust](https://rustup.rs) and
[pre-commit](https://pre-commit.com). Then:

```sh
pre-commit install   # checks each commit
./check              # everything that has to pass
./progress           # MLIR's and xDSL's test files, counted
```

[Apache-2.0 with LLVM exceptions](LICENSE), like LLVM. [NOTICE](NOTICE) names what came from LLVM and
from xDSL. Forklift isn't a part of either project.
