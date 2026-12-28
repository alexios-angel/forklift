import ast
import gc
import inspect
import threading
from pathlib import Path

import forklift
import pytest
from forklift import Context, ForkliftError, Module, Op, RemovedError, _native

TEXT = """
%a = "my.const"() {value = 1 : i32} : () -> i32
%b = "my.add"(%a, %a) : (i32, i32) -> i32
"my.loop"(%b) ({
^bb0(%i: index):
  %c = "my.add"(%b, %a) : (i32, i32) -> i32
  "my.use"(%c, %i) : (i32, index) -> ()
}) : (i32) -> ()
module @inner {
  "my.leaf"() : () -> ()
}
"""


@pytest.fixture
def module():
    return Module.from_text(TEXT, name="t.mlir", allow_unregistered=True)


def test_reading(module):
    const, add, loop, inner = module.ops
    assert [op.name for op in module.ops] == ["my.const", "my.add", "my.loop", "builtin.module"]
    assert add.operands == (const.result, const.result)
    assert add.operands[0].op is const
    assert [(use.operation.name, use.index) for use in const.result.uses] == [
        ("my.add", 1),
        ("my.add", 1),
        ("my.add", 0),
    ]
    block = loop.regions[0].block
    assert block.args[0].owner == block
    assert str(block.args[0].type) == "index"
    assert block.first_op.next_op is block.last_op
    assert block.parent_op is loop
    assert loop.parent_op is module.op
    assert const.get_attr("value").value == 1
    assert const.attributes == {"value": module.context.attribute("1 : i32")}
    assert str(const.location) == 'loc("t.mlir":2:6)'
    assert inner.get_attr("sym_name").value == "inner"
    assert module.op.parent_op is None


def test_one_handle_for_each_operation(module):
    assert module.ops[0] is module.ops[0]
    leaf = next(module.walk("my.leaf"))
    inner = module.ops[3]
    assert leaf.parent_op is inner
    assert inner.regions[0].block.first_op is leaf
    assert inner.regions[0].parent_op is inner
    assert inner in {inner} and module.ops[0] not in {inner}


def test_walk_order(module):
    names = [op.name for op in module.walk()]
    assert names == [
        "builtin.module",
        "my.const",
        "my.add",
        "my.loop",
        "my.add",
        "my.use",
        "builtin.module",
        "my.leaf",
    ]
    assert [op.name for op in module.walk("builtin.module", "my.use")] == [
        "builtin.module",
        "my.use",
        "builtin.module",
    ]
    assert [op.name for op in module.ops[3].walk()] == ["builtin.module", "my.leaf"]
    assert module.count() == {
        "builtin.module": 2,
        "my.add": 2,
        "my.const": 1,
        "my.leaf": 1,
        "my.loop": 1,
        "my.use": 1,
    }


def test_a_walk_skips_what_was_erased_and_what_is_new(module):
    seen = []
    for op in module.walk():
        seen.append(op.name)
        if op.name == "my.loop":
            op.parent.insert_op_before(Op("my.new"), op)
            op.erase()
        elif op.name == "builtin.module" and op.parent is not None:
            op.erase()
    assert seen == ["builtin.module", "my.const", "my.add", "my.loop", "builtin.module"]
    assert [op.name for op in module.ops] == ["my.const", "my.add", "my.new"]


def test_removed_handles_say_so(module):
    loop, inner = module.ops[2:]
    block = loop.regions[0].block
    region, use, arg = block.parent, block.last_op, block.args[0]
    leaf = inner.regions[0].block.first_op
    leaf_block = leaf.parent
    loop.erase()
    inner.erase()
    for use_it in (
        lambda: loop.name,
        lambda: use.operands,
        lambda: loop.erase(),
        lambda: loop.set_attr("a", 1),
        lambda: arg.type,
        lambda: block.ops,
        lambda: region.blocks,
        lambda: leaf.name,
        lambda: leaf_block.add_op(Op("my.x")),
    ):
        with pytest.raises(RemovedError, match="was erased"):
            use_it()
    assert loop.is_removed and leaf.is_removed
    assert repr(loop) == "<Operation that was erased>"


def test_changing(module):
    const, add, loop, _ = module.ops
    two = module.body.block.insert_op_after(
        Op("my.const", result_types=["i32"], attributes={"value": 2, "on": True, "l": ["x", 1.5]}),
        const,
    )
    add.set_operand(1, two)
    add.result.replace_all_uses_with(two)
    assert not add.result.uses
    add.erase()
    two.set_attr("value", module.context.attribute("7 : i8"))
    two.remove_attr("on")
    assert (
        two.to_text() == '%0 = "my.const"() {l = ["x", 1.500000e+00], value = 7 : i8} : () -> i32'
    )
    body = loop.regions[0].block
    body.first_op.move_after(body.last_op.prev_op)
    body.last_op.operands = [two]
    body.first_op.detach()
    assert [op.name for op in body.ops] == ["my.use"]
    body.erase_arg(0)
    new = loop.regions[0].add_block(["i32", "f32"])
    assert [str(arg.type) for arg in new.args] == ["i32", "f32"]
    new.args[0].type = module.context.type("i64")
    assert new.args[0].type.width == 64
    with pytest.raises(ForkliftError, match="empty block"):
        module.verify()
    new.add_op(Op("my.end", successors=[new]))
    assert new.last_op.successors == [new]
    module.verify()
    body.last_op.erase()
    body.add_op(Op("my.go", successors=[new]))
    with pytest.raises(ForkliftError, match="still used outside"):
        new.erase()
    body.last_op.erase()
    new.erase()
    assert len(loop.regions[0].blocks) == 1


def test_wrong_changes_are_refused(module):
    const, add, loop, inner = module.ops
    block = loop.regions[0].block
    for wrong, message in (
        (lambda: const.erase(), "still used"),
        (lambda: add.set_operand(2, const), "no operand 2"),
        (lambda: block.erase_arg(0), "still used"),
        (lambda: block.erase_arg(5), "no argument 5"),
        (lambda: block.add_op(add), "detach it first"),
        (lambda: loop.move_before(block.first_op), "can't be moved"),
        (lambda: module.op.erase(), "module itself"),
        (lambda: add.move_after(inner.regions[0].block.first_op), "different functions"),
        (lambda: inner.regions[0].block.add_op(Op("my.x", [const])), "another function"),
        (lambda: block.add_op(Op("my.x", [], ["i32x"])), "expected"),
        (lambda: inner.regions[0].block.insert_copy(add), "isn't in `values`"),
        (lambda: loop.result, "0 results"),
    ):
        with pytest.raises(ForkliftError, match=message):
            wrong()
    before = str(module)
    loop.detach()
    with pytest.raises(ForkliftError, match="still in a block"):
        block.add_op(loop)
    module.body.block.insert_op_before(loop, inner)
    assert str(module) == before


def test_copying(module):
    const, add, loop, inner = module.ops
    inside = inner.regions[0].block
    value = inside.insert_copy(const)
    copy = inside.insert_copy(loop, {const.result: value, add.result: value})
    assert copy.operands == (value.result,)
    assert copy.regions[0].block.first_op.operands == (value.result, value.result)
    module.body.block.insert_copy(add)
    twin = module.body.block.insert_copy(inner)
    with pytest.raises(ForkliftError, match="redefinition of symbol named 'inner'"):
        module.verify()
    twin.set_attr("sym_name", "twin")
    module.verify()
    other = Module(context=module.context)
    other.body.block.insert_copy(module.op)
    assert str(module.op) in str(other).replace("\n  ", "\n")
    with pytest.raises(ForkliftError, match="different contexts"):
        Module().body.block.insert_copy(module.op)


def test_a_new_module():
    module = Module(context=Context(allow_unregistered=True))
    inner = module.body.block.add_op(Op("builtin.module", attributes={"sym_name": "m"}, regions=1))
    block = inner.regions[0].add_block()
    block.add_op(Op("my.op"))
    assert str(module) == 'module {\n  module @m {\n    "my.op"() : () -> ()\n  }\n}\n'
    module.verify()
    with pytest.raises(ForkliftError, match="unregistered"):
        Module.from_text('"my.op"() : () -> ()')


def test_types_and_attributes():
    one, two = Context(), Context()
    assert one.type("i32") == two.type("i32") != one.type("i64")
    assert hash(one.type("i32")) == hash(two.type("i32"))
    assert one.type("i32") != "i32"
    vector = one.type("vector<4x[2]xf32>")
    assert (vector.shape, str(vector.element_type)) == ([4, 2], "f32")
    assert one.type("tensor<?x3xi8>").shape == [None, 3]
    function = one.type("(i1, index) -> f64")
    assert [list(map(str, part or [])) for part in (function.inputs, function.results)] == [
        ["i1", "index"],
        ["f64"],
    ]
    for text, value in {
        "true": True,
        "-5 : i8": -5,
        "250 : ui8": 250,
        "1.5 : f16": 1.5,
        '"a\\0Ab"': "a\nb",
        "unit": None,
        "@name": "name",
        "array<i32: 1, -2>": [1, -2],
        "340282366920938463463374607431768211455 : ui128": 2**128 - 1,
    }.items():
        assert one.attribute(text).value == value
    with pytest.raises(ForkliftError, match="no Python value"):
        _ = one.attribute("affine_map<(d0) -> (d0)>").value
    with pytest.raises(ForkliftError, match="<string>:1:5: error: expected the end"):
        one.type("i32 i32")


def test_a_module_that_is_no_longer_used_goes_away():
    def modules():
        gc.collect()
        return sum(isinstance(one, Module) for one in gc.get_objects())

    before = modules()
    module = Module.from_text(TEXT, allow_unregistered=True)
    ops = list(module.walk())
    assert modules() == before + 1
    del module
    assert ops[-1].name == "my.leaf" and modules() == before + 1
    del ops
    assert modules() == before


def test_a_module_in_use_by_another_thread():
    module = Module.from_text('"my.op"() : () -> ()\n' * 200_000, allow_unregistered=True)
    op = module.ops[0]
    thread = threading.Thread(target=module.to_text)
    thread.start()
    with pytest.raises(RuntimeError, match="in use by another thread"):
        while thread.is_alive():
            op.set_attr("a", 1)
    thread.join()
    op.set_attr("a", 1)


def test_the_stub_lists_what_there_is():
    stub = ast.parse((Path(forklift.__file__).parent / "_native.pyi").read_text())
    classes = {node.name: node for node in stub.body if isinstance(node, ast.ClassDef)}
    native = {name: value for name, value in vars(_native).items() if inspect.isclass(value)}
    assert classes.keys() == native.keys()
    for name, node in classes.items():
        listed = {item.name for item in node.body if isinstance(item, ast.FunctionDef)}
        there = {item for item in vars(native[name]) if not item.startswith("__")}
        assert {item for item in listed if not item.startswith("__")} == there, name
