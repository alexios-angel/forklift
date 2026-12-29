//! Operations that are functions: a name, a type, attributes of arguments and results, and a body.
//!
//! Syntax and checks follow `mlir/lib/Interfaces/FunctionImplementation.cpp`, `CallInterfaces.cpp`
//! and `FunctionInterfaces.h` of LLVM 23.1.4.

use crate::body::{Body, OpId, OpRef, RegionId};
use crate::context::Context;
use crate::data::{Attr, Signature, Str, Type};
use crate::dialect::AttrPlace;
use crate::location::{Checked, Loc};
use crate::text::{Argument, Brackets, OpReader, ParsedOp, Printer};
use crate::verify::check_named;

/// Attributes of arguments or results, one list for each.
type AttrLists = Vec<Vec<(Str, Attr)>>;

/// Whether a function has no body here.
#[must_use]
pub fn is_external(op: OpRef<'_>) -> bool {
    op.regions().first().is_none_or(|&region| op.body.entry(region).is_none())
}

/// An argument or a result that a function will have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// The one that has this number now.
    Kept(usize),
    /// A new one. For a result the place isn't used.
    New {
        /// Its type.
        ty: Type,
        /// Its attributes, as a dictionary.
        attrs: Attr,
        /// Where it comes from.
        loc: Loc,
    },
}

/// Gives a function other arguments. Those that go may not be used. `None` if it isn't a function.
///
/// Calls aren't changed.
pub fn set_arguments(cx: &Context, body: &mut Body, op: OpId, parts: &[Part]) -> Option<()> {
    let (body, op) = body.where_it_is(op);
    let (inputs, results) = body.op(op).signature(cx)?;
    set_lists(cx, body, op, "arg_attrs", parts);
    let inputs = types(&inputs, parts);
    set_type(cx, body, op, (inputs, results));
    let Some(entry) = body.op(op).regions().first().and_then(|&region| body.entry(region)) else {
        return Some(());
    };
    let is_kept = |at: usize| parts.contains(&Part::Kept(at));
    for at in (0..body.args(entry).len()).rev().filter(|&at| !is_kept(at)) {
        body.erase_arg(entry, at);
    }
    for (at, part) in parts.iter().enumerate() {
        if let Part::New { ty, loc, .. } = *part {
            body.insert_arg(entry, at, ty, loc);
        }
    }
    Some(())
}

/// Gives a function other results. `None` if it isn't a function.
///
/// Neither calls nor the ends of its body are changed.
pub fn set_results(cx: &Context, body: &mut Body, op: OpId, parts: &[Part]) -> Option<()> {
    let (inputs, results) = body.op(op).signature(cx)?;
    set_lists(cx, body, op, "res_attrs", parts);
    set_type(cx, body, op, (inputs, types(&results, parts)));
    Some(())
}

fn types(old: &[Type], parts: &[Part]) -> Vec<Type> {
    let ty = |part: &Part| match *part {
        Part::Kept(at) => old[at],
        Part::New { ty, .. } => ty,
    };
    parts.iter().map(ty).collect()
}

fn set_type(cx: &Context, body: &mut Body, op: OpId, (inputs, results): Signature) {
    let ty = cx.function_type(&inputs, &results);
    body.set_attr(cx, op, "function_type", cx.type_attr(ty));
}

/// Changes the attributes of arguments or results in the same way.
fn set_lists(cx: &Context, body: &mut Body, op: OpId, name: &str, parts: &[Part]) {
    let old = body.op(op).attr(cx, name);
    let old = old.and_then(|lists| cx.as_array(lists)).unwrap_or_default();
    let list = |part: &Part| match *part {
        Part::Kept(at) => old.get(at).copied().unwrap_or(Attr::EMPTY),
        Part::New { attrs, .. } => attrs,
    };
    let new: Vec<_> = parts.iter().map(list).collect();
    if new.iter().all(|&attrs| attrs == Attr::EMPTY) {
        body.remove_attr(cx, op, name);
    } else {
        body.set_attr(cx, op, name, cx.array(&new));
    }
}

/// What the name and the type of a function were read as.
pub struct Header<'a> {
    /// The arguments.
    pub args: Vec<Argument<'a>>,
    /// Whether `...` stands after them.
    pub is_variadic: bool,
    /// The types of the results.
    pub results: Vec<Type>,
}

impl Header<'_> {
    /// The types of the arguments.
    #[must_use]
    pub fn inputs(&self) -> Vec<Type> {
        self.args.iter().map(|arg| arg.ty).collect()
    }
}

impl<'a> OpReader<'a> {
    /// Reads all of a function. `make` makes its type from what was read, or says what is wrong.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn function(
        &mut self,
        op: &mut ParsedOp,
        may_be_variadic: bool,
        make: impl Fn(&Context, &Header<'a>) -> Result<Type, String>,
    ) -> Checked {
        let cx = self.text.context();
        self.visibility(op);
        self.symbol(op)?;
        let at = self.text.place();
        let (header, arg_attrs, result_attrs) = self.function_header(may_be_variadic)?;
        let ty = make(cx, &header).or_else(|problem| {
            let colon = if problem.is_empty() { "" } else { ": " };
            self.text.refuse_at(at, format!("failed to construct function type{colon}{problem}"))
        })?;
        op.attrs.push((cx.str("function_type"), cx.type_attr(ty)));
        self.function_attrs(op)?;
        add_lists(cx, op, "arg_attrs", arg_attrs);
        add_lists(cx, op, "res_attrs", result_attrs);
        self.function_body(op, &header.args)
    }
    fn function_body(&mut self, op: &mut ParsedOp, args: &[Argument<'a>]) -> Checked {
        if !self.text.sees("{") {
            op.regions.push(self.body().new_region());
            return Ok(());
        }
        let at = self.text.place();
        let region = self.region_with(args, false)?;
        if self.body().entry(region).is_none() {
            return self.text.refuse_at(at, "expected non-empty function body");
        }
        op.regions.push(region);
        Ok(())
    }
    /// Reads `public`, `private` or `nested`, if it is there.
    pub fn visibility(&mut self, op: &mut ParsedOp) {
        let cx = self.text.context();
        for word in ["public", "private", "nested"] {
            if self.text.accept(word) {
                op.attrs.push((cx.str("sym_visibility"), cx.string(word)));
                return;
            }
        }
    }
    /// Reads `@name` into `sym_name`.
    ///
    /// # Errors
    /// If there is no name.
    pub fn symbol(&mut self, op: &mut ParsedOp) -> Checked {
        let cx = self.text.context();
        let Some(name) = self.optional_symbol_name() else {
            return self.text.refuse("expected valid '@'-identifier for symbol name");
        };
        op.attrs.push((cx.str("sym_name"), cx.string(cx.text(name))));
        Ok(())
    }
    fn function_header(
        &mut self,
        may_be_variadic: bool,
    ) -> Checked<(Header<'a>, AttrLists, AttrLists)> {
        let (args, is_variadic) = self.function_args(may_be_variadic)?;
        let (mut results, mut result_attrs) = (Vec::new(), Vec::new());
        if self.text.accept("->") {
            self.function_result_list(&mut results, &mut result_attrs)?;
        }
        let arg_attrs = args.iter().map(|arg| arg.attrs.clone()).collect();
        Ok((Header { args, is_variadic, results }, arg_attrs, result_attrs))
    }
    /// Reads `(%a: i32 {x.y}, %b: i32)` or `(i32, i32)`, perhaps with `...` at the end.
    fn function_args(&mut self, may_be_variadic: bool) -> Checked<(Vec<Argument<'a>>, bool)> {
        let (mut args, mut is_variadic) = (Vec::<Argument<'a>>::new(), false);
        self.text.literal("(")?;
        while !self.text.sees(")") || !args.is_empty() || is_variadic {
            if is_variadic {
                let message = "variadic arguments must be in the end of the argument list";
                return self.text.refuse(message);
            }
            if may_be_variadic && self.text.accept("...") {
                is_variadic = true;
            } else {
                let arg = self.function_arg(args.last())?;
                args.push(arg);
            }
            if !self.text.accept(",") {
                break;
            }
        }
        self.text.literal(")")?;
        Ok((args, is_variadic))
    }
    /// Reads one argument. Either all have a name or none has.
    fn function_arg(&mut self, last: Option<&Argument<'a>>) -> Checked<Argument<'a>> {
        let at = self.text.place();
        let named = self.sees_value();
        if last.is_some_and(|last| last.name.is_some() != named) {
            let message = if named {
                "expected type instead of SSA identifier"
            } else {
                "expected SSA identifier"
            };
            // A name is read with all that belongs to it before it is refused.
            if named {
                self.argument(true)?;
            }
            return self.text.refuse_at(at, message);
        }
        if named { self.argument(true) } else { self.argument_without_name() }
    }
    /// Reads `i32`, or `(i32 {x.y}, i32)`.
    ///
    /// # Errors
    /// What is wrong with the text.
    pub fn function_result_list(
        &mut self,
        types: &mut Vec<Type>,
        attrs: &mut AttrLists,
    ) -> Checked {
        if !self.text.sees("(") {
            types.push(self.text.non_function_type()?);
            attrs.push(Vec::new());
            return Ok(());
        }
        self.text.list_in(Brackets::Round, "", |r| {
            types.push(r.ty()?);
            attrs.push(if r.sees("{") { r.dict()? } else { Vec::new() });
            Ok(())
        })
    }
    fn function_attrs(&mut self, op: &mut ParsedOp) -> Checked {
        let cx = self.text.context();
        let at = self.text.place();
        let before = op.attrs.len();
        self.optional_dict(true, op)?;
        for inferred in ["sym_visibility", "sym_name", "function_type"] {
            if op.attrs[before..].iter().any(|attr| cx.text(attr.0) == inferred) {
                let message = format!(
                    "'{inferred}' is an inferred attribute and should not be specified in the \
                     explicit attribute dictionary"
                );
                return self.text.refuse_at(at, message);
            }
        }
        Ok(())
    }
}

/// Keeps lists of attributes under a name, unless all are empty.
fn add_lists(cx: &Context, op: &mut ParsedOp, name: &str, lists: AttrLists) {
    if lists.iter().any(|attrs| !attrs.is_empty()) {
        let dicts: Vec<_> = lists.into_iter().map(|attrs| cx.dict(attrs)).collect();
        op.attrs.push((cx.str(name), cx.array(&dicts)));
    }
}

impl<'a> Printer<'a> {
    /// Writes all of a function, as [`OpReader::function`] reads it.
    pub fn function(&mut self, op: OpRef<'a>, is_variadic: bool) {
        let cx = self.context();
        self.text(" ");
        if let Some(visibility) = op.attr(cx, "sym_visibility").and_then(|text| cx.as_str(text)) {
            self.text(visibility);
            self.text(" ");
        }
        if let Some(name) = op.attr(cx, "sym_name").and_then(|name| cx.as_str(name)) {
            self.symbol(name);
        }
        let (inputs, results) = op.signature(cx).unwrap_or_default();
        self.signature(op, &inputs, is_variadic, &results);
        let hidden = ["sym_name", "sym_visibility", "function_type", "arg_attrs", "res_attrs"];
        self.optional_dict(&op.all_attrs(cx), true, &hidden);
        if let Some(&region) = op.regions().first().filter(|_| !is_external(op)) {
            self.text(" ");
            self.region(region, false, true, false);
        }
    }
    /// Writes the arguments and results of a function.
    pub fn signature(
        &mut self,
        op: OpRef<'a>,
        inputs: &[Type],
        is_variadic: bool,
        results: &[Type],
    ) {
        let cx = self.context();
        let lists = |name| op.attr(cx, name).and_then(|lists| cx.as_array(lists));
        let (arg_attrs, result_attrs) = (lists("arg_attrs"), lists("res_attrs"));
        let entry = op.regions().first().and_then(|&region: &RegionId| op.body.entry(region));
        self.text("(");
        self.list(inputs.iter().enumerate(), |p, (index, &ty)| {
            let attrs = arg_attrs.and_then(|lists| lists.get(index));
            let attrs = attrs.map_or(&[][..], |&attrs| cx.entries(attrs));
            match entry.map(|entry| op.body.args(entry)).and_then(|args| args.get(index)) {
                Some(&arg) => p.argument(arg, attrs),
                None => {
                    p.ty(ty);
                    p.optional_dict(attrs, false, &[]);
                }
            }
        });
        if is_variadic {
            self.text(if inputs.is_empty() { "..." } else { ", ..." });
        }
        self.text(")");
        if !results.is_empty() {
            self.text(" -> ");
            self.result_list(results, result_attrs);
        }
    }
    fn result_list(&mut self, types: &[Type], attrs: Option<&[Attr]>) {
        let cx = self.context();
        let attrs_of = |index: usize| {
            attrs.and_then(|lists| lists.get(index)).map_or(&[][..], |&attrs| cx.entries(attrs))
        };
        let is_function = matches!(cx.type_data(types[0]), crate::data::TypeData::Function { .. });
        let in_parens = types.len() > 1 || is_function || !attrs_of(0).is_empty();
        self.text(if in_parens { "(" } else { "" });
        self.list(types.iter().enumerate(), |p, (index, &ty)| {
            p.ty(ty);
            p.optional_dict(attrs_of(index), false, &[]);
        });
        self.text(if in_parens { ")" } else { "" });
    }
}

/// Checks that a function's attributes and its body fit its type.
pub(crate) fn check(cx: &Context, op: OpRef<'_>) -> Checked {
    let Some((inputs, results)) = op.signature(cx) else { return Ok(()) };
    check_attrs(cx, op, ("arg_attrs", "argument"), inputs.len(), AttrPlace::Argument)?;
    check_attrs(cx, op, ("res_attrs", "result"), results.len(), AttrPlace::Result)?;
    let &[region] = op.regions() else {
        return Err(op.op_error(cx, "expects one region"));
    };
    let Some(entry) = op.body.entry(region) else { return Ok(()) };
    let args = op.body.args(entry);
    if args.len() != inputs.len() {
        let message =
            format!("entry block must have {} arguments to match function signature", inputs.len());
        return Err(op.op_error(cx, &message));
    }
    for (index, (&arg, &ty)) in args.iter().zip(&inputs).enumerate() {
        let got = op.body.type_of(arg);
        if got != ty {
            let message = format!(
                "type of entry block argument #{index}({}) must match the type of the corresponding \
                 argument in function signature({})",
                cx.quoted(got),
                cx.quoted(ty)
            );
            return Err(op.op_error(cx, &message));
        }
    }
    Ok(())
}

/// Checks the attributes of arguments or of results. `words` are the attribute's name and what it is
/// about.
fn check_attrs(
    cx: &Context,
    op: OpRef<'_>,
    words: (&str, &str),
    count: usize,
    place: fn(usize) -> AttrPlace,
) -> Checked {
    let (name, what) = words;
    let Some(lists) = op.attr(cx, name).and_then(|lists| cx.as_array(lists)) else {
        return Ok(());
    };
    if lists.len() != count {
        let message = format!(
            "expects {what} attribute array to have the same number of elements as the number of \
             function {what}s, got {}, but expected {count}",
            lists.len()
        );
        return Err(op.op_error(cx, &message));
    }
    for (number, &list) in lists.iter().enumerate() {
        if !matches!(cx.attr_data(list), crate::data::AttrData::Dict(_)) {
            let message = format!(
                "expects {what} attribute dictionary to be a DictionaryAttr, but got `{}`",
                cx.show_attr(list)
            );
            return Err(op.op_error(cx, &message));
        }
        if cx.entries(list).iter().any(|attr| !cx.text(attr.0).contains('.')) {
            return Err(op.op_error(cx, &format!("{what}s may only have dialect attributes")));
        }
        for &attr in cx.entries(list) {
            check_named(cx, op, place(number), attr)?;
        }
    }
    Ok(())
}
