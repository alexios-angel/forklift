"""Operations, blocks, regions and values are handles into Rust.

These tests are about what is special to that: one handle for each thing, handles of erased things,
and things that move together.
"""

import ast
import gc
import inspect
import threading
import weakref
from pathlib import Path

import forklift
import pytest
from forklift import ErasedError, Module, VerifyException, _native
from forklift.dialects.builtin import (
    IntegerAttr,
    IntegerType,
    ModuleOp,
    StringAttr,
    UnitAttr,
    UnregisteredOp,
    i1,
    i32,
    i64,
)
from forklift.dialects.test import TestOp, TestTermOp
from forklift.ir import Block, Operation, Region
from forklift.rewriter import InsertPoint, Rewriter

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


def names(ops) -> list[str]:
    return [op.op_name.data if isinstance(op, UnregisteredOp) else op.name for op in ops]


@pytest.fixture
def module():
    return Module.from_text(TEXT, name="t.mlir", allow_unregistered=True)


# ---- Reading -------------------------------------------------------------------------------------


def test_what_a_module_holds(module):
    const, add, loop, inner = module.ops
    assert names(module.ops) == ["my.const", "my.add", "my.loop", "builtin.module"]
    assert list(add.operands) == [const.results[0], const.results[0]]
    assert add.operands[0].owner is const
    uses = [(*names([use.operation]), use.index) for use in const.results[0].uses]
    assert uses == [("my.add", 1), ("my.add", 1), ("my.add", 0)]
    block = loop.regions[0].block
    assert block.args[0].owner is block
    assert str(block.args[0].type) == "index"
    assert block.first_op.next_op is block.last_op
    assert block.parent_op() is loop
    assert loop.parent_op() is module
    assert const.attributes == {"value": IntegerAttr(1, i32)}
    assert str(const.location) == 'loc("t.mlir":2:6)'
    assert inner.properties["sym_name"] == StringAttr("inner")
    assert module.parent_op() is None


def test_one_handle_for_each_thing(module):
    loop, inner = list(module.ops)[2:]
    assert module.ops.first.next_op.next_op is loop
    leaf = inner.regions[0].block.first_op
    assert leaf.parent_op() is inner
    assert leaf.parent is inner.regions[0].block
    assert inner.regions[0].parent is inner
    assert loop.operands[0] is module.ops.first.next_op.results[0]
    assert {inner: 1}[leaf.parent_op()] == 1


def test_walking(module):
    order = ["my.const", "my.add", "my.loop", "my.add", "my.use", "builtin.module", "my.leaf"]
    assert names(module.walk()) == ["builtin.module", *order]
    backwards = names(module.walk(reverse=True, region_first=True))
    assert backwards == [*reversed(order), "builtin.module"]
    inside_first = names(module.walk(region_first=True))
    assert inside_first[2:5] == ["my.add", "my.use", "my.loop"]
    assert inside_first[-3:] == ["my.leaf", "builtin.module", "builtin.module"]


def test_of_equal_types_the_one_used_last_is_given_back():
    first, second = IntegerType(77), IntegerType(77)
    one = TestOp(result_types=[first])
    assert one.results[0].type is first
    two = TestOp(result_types=[second], operands=[one.results[0]])
    assert two.results[0].type is second
    Rewriter.replace_value_with_new_type(one.results[0], first)
    assert one.results[0].type is first
    assert two.operand_uses == tuple(one.results[0].uses)
    assert two.successor_uses == ()


# ---- Changing while walking ----------------------------------------------------------------------


def test_a_walk_goes_on_after_the_operation_it_gave_is_gone(module):
    seen = []
    for op in module.walk():
        seen += names([op])
        if seen[-1] == "my.loop":
            Rewriter.insert_op(TestOp(), InsertPoint.before(op))
            Rewriter.erase_op(op)
        elif seen[-1] == "builtin.module" and op is not module:
            Rewriter.replace_op(op, TestOp())
    assert seen == ["builtin.module", "my.const", "my.add", "my.loop", "builtin.module"]
    assert names(module.ops) == ["my.const", "my.add", "test.op", "test.op"]


def test_a_walk_stops_with_an_error_if_what_comes_next_is_gone(module):
    walk = module.walk()
    next(walk)
    assert names([next(walk)]) == ["my.const"]
    loop = module.ops.first.next_op.next_op
    walk = module.ops.first.next_op.walk()
    assert names(walk) == ["my.add"]
    walk = loop.walk()
    assert next(walk) is loop
    inside = loop.regions[0].block
    assert next(walk) is inside.first_op
    inside.erase_op(inside.last_op)
    with pytest.raises(ErasedError, match="comes next in a loop was erased"):
        next(walk)


# ---- Handles of erased things --------------------------------------------------------------------


def test_handles_of_erased_things_say_so(module):
    loop, inner = list(module.ops)[2:]
    block = loop.regions[0].block
    region, use, arg = block.parent, block.last_op, block.args[0]
    leaf = inner.regions[0].block.first_op
    leaf_block = leaf.parent
    module.body.block.erase_op(loop)
    module.body.block.erase_op(inner)
    for use_it in (
        lambda: loop.attributes["a"],
        lambda: len(use.operands),
        lambda: loop.attributes.update(a=UnitAttr()),
        lambda: loop.parent,
        lambda: arg.type,
        lambda: list(block.ops),
        lambda: list(region.blocks),
        lambda: leaf.next_op,
        lambda: leaf_block.add_op(TestOp()),
        lambda: module.body.block.add_op(leaf),
        lambda: TestOp(operands=[arg]),
        lambda: str(loop),
    ):
        with pytest.raises(ErasedError, match="was erased"):
            use_it()
    assert loop.is_erased and leaf.is_erased and not module.is_erased


def test_what_was_taken_out_of_an_erased_operation_lives_on(module):
    inner = list(module.ops)[3]
    leaf = inner.regions[0].block.first_op
    leaf.detach()
    kept = inner.regions[0].block
    inner.regions[0].detach_block(kept)
    module.body.block.erase_op(inner)
    assert not leaf.is_erased
    kept.add_op(leaf)
    assert kept.first_op is leaf


# ---- Changing ------------------------------------------------------------------------------------


def test_changing_operations(module):
    const, add, loop, _ = module.ops
    block = module.body.block
    two = TestOp(result_types=[i32], attributes={"value": IntegerAttr(2, i32), "on": UnitAttr()})
    block.insert_op_after(two, const)
    add.operands[1] = two.results[0]
    assert list(add.operands) == [const.results[0], two.results[0]]
    assert list(reversed(add.operands)) == [two.results[0], const.results[0]]
    add.results[0].replace_all_uses_with(two.results[0])
    assert not add.results[0].uses
    block.erase_op(add)
    two.attributes["value"] = StringAttr("x")
    del two.attributes["on"]
    assert two.attributes == {"value": StringAttr("x")}
    assert str(two) == '%b = "test.op"() {value = "x"} : () -> i32', "it took over the name"

    body = loop.regions[0].block
    body.last_op.set_operands([two.results[0]])
    body.erase_op(body.first_op)
    body.erase_arg(body.args[0])
    new = Block(arg_types=[i32, i1])
    loop.regions[0].add_block(new)
    new.add_op(TestTermOp(successors=[new]))
    assert list(new.last_op.successors) == [new]
    body.add_op(TestOp())
    with pytest.raises(VerifyException, match="block with no terminator"):
        module.verify()
    body.erase_op(body.last_op)
    body.add_op(TestTermOp(successors=[new]))
    assert [use.operation.parent for use in new.uses] == [body, new]
    module.verify()
    body.last_op.successors[0] = body
    with pytest.raises(VerifyException, match="entry block of region may not have predecessors"):
        module.verify()


def test_wrong_changes_are_refused_and_change_nothing(module):
    const, add, loop, inner = module.ops
    block, before = loop.regions[0].block, str(module)
    for wrong, error, message in (
        (lambda: module.body.block.erase_op(const), Exception, "still has uses"),
        (lambda: block.add_op(add), ValueError, "already attached"),
        (lambda: block.erase_arg(block.args[0]), Exception, "still has uses"),
        (lambda: loop.add_region(inner.regions[0]), ValueError, "already"),
        (lambda: add.operands.__setitem__(2, const.results[0]), IndexError, None),
        (lambda: TestOp(operands=[1]), TypeError, None),
        (lambda: TestOp(result_types=[StringAttr("a")]), TypeError, "isn't a type"),
        (lambda: add.attributes.__setitem__("a", 1), TypeError, None),
        (lambda: module.body.block.insert_op_before(TestOp(), block.first_op), ValueError, None),
    ):
        with pytest.raises(error, match=message):
            wrong()
    assert str(module) == before


# ---- Things on their own, and joining them -------------------------------------------------------


def test_things_exist_before_they_are_in_anything():
    maker = TestOp(result_types=[i32, i64])
    user = TestOp(operands=[maker.results[1], maker.results[0]])
    assert [use.index for use in maker.results[1].uses] == [0]
    block = Block([maker, user])
    assert maker.parent is block and block.parent is None
    outer = TestOp(regions=[Region(block)])
    assert outer.regions[0].block is block and user.parent_op() is outer
    assert user.operands[0] is maker.results[1]
    later = TestOp(operands=[user.operands[0]])
    assert [use.operation for use in maker.results[1].uses] == [later, user]


def test_operations_move_between_modules():
    text = 'module @f {\n  %a = "test.op"() : () -> i32\n  "test.op"(%a) : (i32) -> ()\n}'
    source, target = Module.from_text(text), Module.from_text('"test.op"() : () -> ()')
    if source.sym_name is not None:
        source = Module([source])
    function = source.ops.first
    maker = function.regions[0].block.first_op
    value = maker.results[0]
    function.detach()
    target.body.block.add_op(function)
    assert not list(source.ops)
    assert function.parent_op() is target
    assert value.owner is maker and maker.parent_op() is function
    assert maker.next_op.operands[0] is value
    source.body.block.add_op(target)
    assert target.parent_op() is source
    # Out of the function that it was in, to the module that is now around all.
    user = maker.next_op
    user.detach()
    user.set_operands([])
    source.body.block.add_op(user)
    assert user.parent_op() is source
    assert [op.name for op in source.walk()].count("test.op") == 3
    source.verify()


def test_functions_follow_the_module_that_they_are_in():
    text = 'module @f {\n  "test.op"() : () -> ()\n}\nmodule @g {\n  "test.op"() : () -> ()\n}'
    source = Module.from_text(text)
    f, g = source.ops
    inside = g.regions[0].block.first_op
    moved = f.regions[0].block.first_op
    moved.detach()
    source.body.block.add_op(moved)
    assert inside.parent_op() is g and g.parent_op() is source
    target = Module.from_text('"test.op"() {x = "a longer text"} : () -> ()\n' * 50)
    target.body.block.add_op(source)
    assert inside.parent_op() is g and g.parent_op() is source and source.parent_op() is target
    inside.attributes["seen"] = UnitAttr()
    assert str(target).count("seen") == 1
    target.verify()


def test_an_attribute_has_a_text_as_its_name(module):
    attributes = module.ops.first.attributes
    assert "value" in attributes and "x" not in attributes
    assert 1 not in attributes and None not in attributes


# ---- Copies --------------------------------------------------------------------------------------


def test_a_copy_is_apart_from_what_it_was_made_from(module):
    text = str(module)
    copy = module.clone()
    assert str(copy) == text and copy.is_structurally_equivalent(module)
    leaf = list(copy.ops)[3].regions[0].block.first_op
    leaf.attributes["new"] = UnitAttr()
    copy.body.block.erase_op(list(copy.ops)[2])
    assert str(module) == text
    module.ops.first.attributes["old"] = UnitAttr()
    assert "old" not in str(copy) and "new" in str(copy)


def test_a_copy_learns_what_stands_for_what(module):
    const, add, loop, _ = module.ops
    other = TestOp(result_types=[i32])
    values, blocks = {const.results[0]: other.results[0], add.results[0]: other.results[0]}, {}
    copy = loop.clone(values, blocks)
    block, new = loop.regions[0].block, copy.regions[0].block
    assert blocks == {block: new}
    assert values[block.args[0]] is new.args[0]
    assert values[block.first_op.results[0]] is new.first_op.results[0]
    assert list(new.first_op.operands) == [other.results[0]] * 2
    assert copy.parent is None and loop.parent is module.body.block


def test_a_copy_of_a_function_learns_it_too():
    """A function could share its body with its copy, but not if someone wants to know the parts."""
    text = '"test.op"() ({\n^bb0(%a: i32):\n  "test.op"(%a) : (i32) -> ()\n}) : () -> ()'
    module = Module.from_text(f"module @f {{\n{text}\n}}")
    values, blocks = {}, {}
    by_value, by_block = module.clone(values), module.clone(None, blocks)

    def block(module):
        return next(op for op in module.walk() if op.name == "test.op").regions[0].block

    assert values[block(module).args[0]] is block(by_value).args[0]
    assert blocks[block(module)] is block(by_block)


# ---- Memory and threads --------------------------------------------------------------------------


def test_a_module_that_is_no_longer_used_goes_away():
    module = Module.from_text(TEXT, allow_unregistered=True)
    kept, gone = list(module.walk())[-1], weakref.ref(module)
    del module
    gc.collect()
    assert gone() is not None and names([kept]) == ["my.leaf"], "a handle keeps all of it"
    del kept
    gc.collect()
    assert gone() is None


def test_a_thread_that_prints_sees_the_module_as_it_was():
    module = Module.from_text('"my.op"() : () -> ()\n' * 100_000, allow_unregistered=True)
    before, shown = str(module), []
    thread = threading.Thread(target=lambda: shown.append(str(module)))
    thread.start()
    changes = 0
    while thread.is_alive():
        module.ops.first.attributes["n"] = IntegerAttr(changes, i32)
        changes += 1
    thread.join()
    assert changes and shown[0].count("\n") == before.count("\n")
    assert str(module.ops.first) == f'"my.op"() {{n = {changes - 1} : i32}} : () -> ()'


# ---- The type stub -------------------------------------------------------------------------------

# What the stub has from the classes of `collections.abc` that the views stand for.
FROM_COLLECTIONS = {"index", "get", "pop", "setdefault", "update", "clear"}


def test_the_stub_lists_what_there_is():
    stub = ast.parse((Path(forklift.__file__).parent / "_native.pyi").read_text(encoding="utf-8"))
    classes = {node.name: node for node in stub.body if isinstance(node, ast.ClassDef)}
    functions = {node.name for node in stub.body if isinstance(node, ast.FunctionDef)}
    native = {name: value for name, value in vars(_native).items() if not name.startswith("__")}
    assert classes.keys() | functions == native.keys()
    for name, node in classes.items():
        assert inspect.isclass(native[name])
        listed = {item.name for item in node.body if isinstance(item, ast.FunctionDef)}
        there = {item for item in vars(native[name]) if not item.startswith("__")}
        assert there - listed <= FROM_COLLECTIONS, name
        # Some say again, with a narrower type, what the class above them has.
        assert all(hasattr(native[name], item) for item in listed), name


def test_deep_nesting_does_not_crash():
    op: Operation = TestOp()
    for _ in range(3000):
        op = TestOp(regions=[Region(Block([op]))])
    assert sum(1 for _ in op.walk()) == 3001
    copy = op.clone()
    with pytest.raises((VerifyException, RecursionError, ValueError)):
        op.verify()
    with pytest.raises(RecursionError, match="nested more than 256 levels deep"):
        str(op)
    del op, copy


def test_as_deep_as_a_file_can_be():
    op = ModuleOp([])
    for _ in range(256):
        op = ModuleOp([op])
    op.verify()
    text = str(op.clone())
    assert text.count("module") == 257
    with pytest.raises(RecursionError):
        str(ModuleOp([op]))
