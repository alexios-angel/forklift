//! What the declarations of a dialect leave to code, and whether the code is there.

use super::ByHand;
use super::format::Element;
use super::property::Property;
use crate::dialect::{Dialect, OpDef, ParamDef, Trait};

impl Dialect {
    /// What the declarations leave to code that isn't there, such as `toy.add: verify`. A dialect's
    /// tests compare this with what they know to be left out.
    #[must_use]
    pub fn missing(&self) -> Vec<String> {
        let ops = self.ops.iter().flat_map(|op| self.op_left_out(op));
        let params = self.types.iter().chain(&self.attrs);
        ops.chain(params.flat_map(|def| self.params_left_out(def))).collect()
    }
    fn op_left_out(&self, op: &OpDef) -> Vec<String> {
        let customs = customs(op.format.iter().flat_map(|format| &format.elements));
        let customs = customs.into_iter().filter(|name| {
            let found = self.directive(name);
            found.is_none_or(|found| found.read.is_none() || found.print.is_none())
        });
        let slots = op.shape.iter().flat_map(|shape| &shape.attrs);
        let conversions = slots.filter_map(|slot| match &slot.constraint.property {
            Some(Property::ByHand(name)) => Some(name.as_str()),
            _ => None,
        });
        let conversions =
            conversions.filter(|name| !self.conversions.iter().any(|own| own.0 == *name));
        let left = parts_left_out(op).chain(customs).chain(conversions);
        left.map(|what| format!("{}: {what}", op.name)).collect()
    }
    fn params_left_out(&self, def: &ParamDef) -> Vec<String> {
        let parts = def.by_hand.iter().filter_map(|what| match what {
            ByHand::Verify if def.verify.is_none() => Some("verify"),
            ByHand::Syntax if def.parse.is_none() || def.print.is_none() => Some("syntax"),
            _ => None,
        });
        let customs = customs(def.format.iter().flatten()).into_iter().filter(|name| {
            let found = self.directive(name);
            found.is_none_or(|found| found.read_params.is_none() || found.print_params.is_none())
        });
        parts.chain(customs).map(|what| format!("{}.{}: {what}", self.name, def.name)).collect()
    }
}

/// The functions that an operation lacks. Folding and patterns aren't counted, because nothing asks
/// for them yet.
fn parts_left_out(op: &OpDef) -> impl Iterator<Item = &str> {
    let shape = op.shape.iter();
    let parts = shape.clone().flat_map(|shape| &shape.by_hand).filter_map(|what| match what {
        ByHand::Verify if op.verify.is_none() => Some("verify"),
        ByHand::VerifyRegions if op.verify_regions.is_none() => Some("verify_regions"),
        ByHand::Syntax if op.parse.is_none() || op.print.is_none() => Some("syntax"),
        _ => None,
    });
    let interfaces = shape.flat_map(|shape| &shape.interfaces).map(String::as_str);
    parts.chain(interfaces.filter(|name| !answers(name, op)))
}

/// Whether an operation answers an interface, if it is one that this crate asks.
fn answers(name: &str, op: &OpDef) -> bool {
    let given = &op.interfaces;
    match name {
        "BranchOpInterface" => given.branch.is_some(),
        "RegionBranchOpInterface" => given.region_branch.is_some(),
        "RegionBranchTerminatorOpInterface" => {
            given.region_end.is_some() || op.has(Trait::ReturnLike)
        }
        "LoopLikeOpInterface" => given.looping.is_some(),
        "DestinationStyleOpInterface" => given.destinations.is_some(),
        "FunctionOpInterface" => given.function.is_some(),
        "CastOpInterface" => given.cast.is_some(),
        "SymbolUserOpInterface" => given.symbol_uses.is_some(),
        "OpAsmOpInterface" => {
            let names_blocks = given.argument_names.is_some() || given.block_name.is_some();
            names_blocks || given.result_names.is_some() || op.has(Trait::DefaultDialect)
        }
        _ => true,
    }
}

/// The names in `custom<Name>(...)`.
fn customs<'a>(elements: impl IntoIterator<Item = &'a Element>) -> Vec<&'a str> {
    let inside = |element: &'a Element| match element {
        Element::Custom(name, _) => vec![name.as_str()],
        Element::Group(group) => {
            let mut names = customs(&group.then);
            names.extend(customs(&group.otherwise));
            names
        }
        Element::Struct(parts) => customs(parts),
        Element::Clauses(clauses) => clauses.iter().flat_map(|clause| customs(&clause.1)).collect(),
        _ => Vec::new(),
    };
    elements.into_iter().flat_map(inside).collect()
}
