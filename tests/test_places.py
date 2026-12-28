"""The names in a class for its operands, results, regions, blocks and attributes."""

from types import MappingProxyType
from typing import Any

import pytest
from forklift import ErasedError
from forklift._native import AttributeField, PartField, Places
from forklift.dialects.builtin import DenseArrayBase, StringAttr, UnitAttr, i32, i64
from forklift.dialects.test import TestOp
from forklift.ir import Block, Region, SSAValues
from forklift.irdl import (
    AttrSizedOperandSegments,
    AttrSizedRegionSegments,
    AttrSizedSuccessorSegments,
    IRDLOperation,
    SameVariadicOperandSize,
    irdl_op_definition,
    operand_def,
    opt_attr_def,
    opt_operand_def,
    opt_prop_def,
    opt_region_def,
    opt_successor_def,
    prop_def,
    result_def,
    var_operand_def,
    var_region_def,
    var_result_def,
    var_successor_def,
)


@irdl_op_definition
class Sized(IRDLOperation):
    """It says how many operands, regions and blocks each of its places has."""

    name = "shop.sized"

    first = operand_def()
    some = var_operand_def()
    maybe = opt_operand_def()
    one = result_def()
    more = var_result_def()
    parts = var_region_def()
    extra = opt_region_def()
    ways = var_successor_def()
    way_out = opt_successor_def()
    note = opt_prop_def(StringAttr)
    hint = opt_attr_def(StringAttr, attr_name="a hint")

    irdl_options = (
        AttrSizedOperandSegments(as_property=True),
        AttrSizedRegionSegments(),
        AttrSizedSuccessorSegments(),
    )


@irdl_op_definition
class Pairs(IRDLOperation):
    """All its places that can have many operands have the same number of them."""

    name = "shop.pairs"

    keys = var_operand_def()
    middle = operand_def()
    values = var_operand_def()
    maybe = result_def()
    kept = prop_def(StringAttr)

    irdl_options = (SameVariadicOperandSize(),)


def sized(**given):
    values = TestOp(result_types=[i32] * 3).results
    parts: dict[str, Any] = {
        "operands": [values[0], values[1:], None],
        "result_types": [i32, [i64, i64]],
        "regions": [[Region(), Region()], []],
        "successors": [[Block(), Block()], None],
    }
    return Sized(**(parts | given))


def test_sizes_say_what_belongs_where():
    op = sized()
    assert op.first is op.operands[0]
    assert type(op.some) is SSAValues and op.some == tuple(op.operands)[1:]
    assert op.one is op.results[0]
    assert type(op.more) is SSAValues and op.more == op.results[1:]
    assert op.parts == op.regions and len(op.parts) == 2
    assert op.ways == tuple(op.successors) and len(op.ways) == 2
    assert op.maybe is None and op.extra is None and op.way_out is None
    sizes = {**op.properties, **op.attributes}
    assert {name: value.get_values() for name, value in sizes.items()} == {
        "operandSegmentSizes": (1, 2, 0),
        "regionSegmentSizes": (2, 0),
        "successorSegmentSizes": (2, 0),
    }


def test_the_last_place_can_have_one():
    region, block = Region(), Block()
    value = TestOp(result_types=[i32]).results[0]
    op = sized(operands=[value, [], value], regions=[[], region], successors=[[], [block]])
    assert op.some == () and op.maybe is value
    assert op.parts == () and op.extra is region
    assert op.ways == () and op.way_out is block


@pytest.mark.parametrize(
    "sizes",
    [
        None,
        StringAttr("two"),
        DenseArrayBase.from_list(i32, [1]),
        DenseArrayBase.from_list(i32, [-1, 2, 0]),
        DenseArrayBase.from_list(i64, [2**63 - 1] * 3),
    ],
)
def test_sizes_that_make_no_sense(sizes):
    op = sized()
    op.properties = {"operandSegmentSizes": sizes} if sizes else {}
    with pytest.raises(KeyError, match="operandSegmentSizes"):
        _ = op.maybe


def test_sizes_that_say_too_much():
    op = sized()
    op.properties["operandSegmentSizes"] = DenseArrayBase.from_list(i32, [1, 9, 1])
    assert op.some == tuple(op.operands)[1:]
    with pytest.raises(IndexError, match="nothing in this place"):
        _ = op.maybe


def test_places_of_the_same_size():
    x, y, z = TestOp(result_types=[i32] * 3).results
    pairs = Pairs(
        operands=[[x, y], z, [z, x]], result_types=[i32], properties={"kept": StringAttr("k")}
    )
    assert pairs.keys == (x, y) and pairs.middle is z and pairs.values == (z, x)
    with pytest.raises(ValueError, match=r"Variadic operands have different sizes: \[2, 1\]"):
        Pairs(operands=[[x, y], z, [z]], result_types=[i32])
    alone = Pairs(operands=[[], z, []], result_types=[i32])
    assert alone.keys == () and alone.middle is z and alone.values == ()
    with pytest.raises(KeyError, match="kept"):
        _ = alone.kept


def test_what_a_constructor_can_be_given():
    op = sized()
    inside = [Block([TestOp()]), Block()]
    other = sized(
        operands=(op.first, op.operands, None),
        regions=[[inside], None],
        attributes=MappingProxyType({"a hint": StringAttr("h"), "gone": None}),
        properties={"note": None},
    )
    assert other.some == tuple(op.operands)
    assert list(other.parts[0].blocks) == inside
    assert other.hint == StringAttr("h") and "gone" not in other.attributes
    assert other.note is None and "note" not in other.properties


def test_a_constructor_refuses_what_was_erased():
    maker = TestOp(result_types=[i32])
    value = maker.results[0]
    maker.erase()
    with pytest.raises(ErasedError):
        sized(operands=[value, [], None])


def test_a_region_belongs_to_one_operation():
    region = sized().parts[0]
    with pytest.raises(ValueError, match="attached"):
        sized(regions=[[region], None])


def test_attributes_by_their_names():
    op = sized()
    op.note, op.hint = StringAttr("n"), StringAttr("h")
    assert op.properties["note"] == op.note == StringAttr("n")
    assert op.attributes["a hint"] == op.hint == StringAttr("h")
    op.note, op.hint = None, None
    assert "note" not in op.properties and "a hint" not in op.attributes
    op.note = None
    with pytest.raises(TypeError):
        op.note = "text"
    pairs = Pairs(operands=[[], op.first, []], result_types=[i32])
    with pytest.raises(TypeError):
        pairs.kept = None


def test_names_of_the_class():
    op = sized()
    assert type(Sized.first) is PartField and type(Sized.note) is AttributeField
    with pytest.raises(NotImplementedError, match="Cannot write to named operands"):
        op.first = op.some[0]
    with pytest.raises(TypeError):
        Sized.first.__get__("something else")


def test_places_have_to_be_right():
    with pytest.raises(ValueError, match="no thing"):
        Places("thing", [], None)
    with pytest.raises(ValueError, match="takes two"):
        Places("operand", ["two"], None)
    with pytest.raises(IndexError):
        PartField(Places("operand", ["one"], None), 1)


def test_each_new_operation_is_seen():
    seen = []

    @irdl_op_definition
    class Watched(IRDLOperation):
        name = "shop.watched"

        def __post_init__(self):
            seen.append(self)

    first = Watched(attributes={"on": UnitAttr()})
    second = Watched.create()
    assert seen == [first, second] and "on" in first.attributes
