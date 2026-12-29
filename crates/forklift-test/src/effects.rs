//! Operations of the `test` dialect that say in an attribute what they do to memory.

use forklift_ir::Context;
use forklift_ir::body::OpRef;
use forklift_ir::data::Attr;
use forklift_ir::declare::Effect;
use forklift_ir::dialect::Dialect;
use forklift_ir::effects::{Early, MEMORY, Resource, Touch};

static TEST: Resource = Resource { name: "<Test>", ..under(&MEMORY, true) };
static OTHER: Resource = Resource { name: "<TestNonAddressable>", ..under(&MEMORY, false) };
static OTHER_A: Resource = Resource { name: "<TestNonAddressableA>", ..under(&GROUP_A, false) };
static OTHER_B: Resource = Resource { name: "<TestNonAddressableB>", ..under(&GROUP_B, false) };
static GROUP_A: Resource =
    Resource { name: "TestNonAddressableSubResourceA", ..under(&MEMORY, false) };
static GROUP_B: Resource =
    Resource { name: "TestNonAddressableSubResourceB", ..under(&MEMORY, false) };

const fn under(parent: &'static Resource, is_addressable: bool) -> Resource {
    Resource { name: "", parent: Some(parent), is_addressable }
}

/// Adds what the operations do to memory, and which can be done early.
pub fn add(dialect: &mut Dialect) {
    for name in ["side_effect_op", "side_effect_with_region_op"] {
        dialect.op_mut(name).interfaces.effects = Some(listed);
    }
    dialect.op_mut("conditional_side_effect_op").interfaces.effects = Some(|cx, op| {
        if op.attr(cx, "has_effects").and_then(|attr| cx.as_i64(attr)).unwrap_or(0) == 0 {
            return Vec::new();
        }
        [Effect::Read, Effect::Write, Effect::Free, Effect::Allocate].map(Touch::new).into()
    });
    dialect.op_mut("conditionally_speculatable_op").interfaces.early = Some(|cx, op| {
        let maker = op.operands().next().and_then(|value| op.body.maker(value));
        let is_constant = |maker| cx.op_name(op.body.name(maker)) == "arith.constant";
        if maker.is_some_and(is_constant) { Early::Yes } else { Early::No }
    });
}

/// Reads the attribute `effects`: a list of dictionaries.
fn listed(cx: &Context, op: OpRef<'_>) -> Vec<Touch> {
    let list = op.attr(cx, "effects").and_then(|list| cx.as_array(list)).unwrap_or_default();
    list.iter().filter_map(|&entry| touch(cx, op, entry)).collect()
}

fn touch(cx: &Context, op: OpRef<'_>, entry: Attr) -> Option<Touch> {
    let has = |name| cx.entry(entry, name).is_some();
    let effect = match cx.as_str(cx.entry(entry, "effect")?)? {
        "allocate" => Effect::Allocate,
        "free" => Effect::Free,
        "read" => Effect::Read,
        "write" => Effect::Write,
        _ => return None,
    };
    let resources = [
        ("test_resource", &TEST),
        ("test_nonaddressable_resource", &OTHER),
        ("test_nonaddressable_resource_a", &OTHER_A),
        ("test_nonaddressable_resource_b", &OTHER_B),
    ];
    let resource = resources.into_iter().find(|(name, _)| has(name));
    let value = if has("on_result") {
        op.results().next()
    } else if has("on_operand") {
        op.operands().next()
    } else if has("on_argument") {
        op.regions()
            .first()
            .and_then(|&region| op.body.entry(region))
            .and_then(|entry| op.body.args(entry).first().copied())
    } else {
        None
    };
    Some(Touch {
        effect,
        value,
        symbol: cx.entry(entry, "on_reference"),
        resource: resource.map_or(&MEMORY, |(_, resource)| resource),
    })
}
