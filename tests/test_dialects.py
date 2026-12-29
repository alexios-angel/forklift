"""The classes of the dialects say the same as the declarations that Rust checks with."""

import importlib
import tomllib
from pathlib import Path

import pytest
from forklift import traits
from forklift.context import Context
from forklift.dialects import arith, func, get_all_dialects, scf, ub
from forklift.dialects.builtin import (
    DenseArrayBase,
    FunctionType,
    SymbolRefAttr,
    bf16,
    f16,
    f32,
    i1,
    i64,
)
from forklift.dialects.test import TestOp
from forklift.ir import Block, Region
from forklift.irdl import (
    AttrSizedOperandSegments,
    AttrSizedResultSegments,
    OptionalDef,
    OptRegionDef,
    SingleBlockRegionDef,
    VariadicDef,
    VarSingleBlockRegionDef,
)
from forklift.parser import Parser

CRATES = Path(__file__).parent.parent / "crates"
DIALECTS = {"arith": "Arith", "cf": "Cf", "func": "Func", "scf": "Scf", "ub": "UB"}

TRAITS = {
    "Commutative": traits.Commutative,
    "ConstantLike": traits.ConstantLike,
    "HasParent": traits.HasParent,
    "IsolatedFromAbove": traits.IsolatedFromAbove,
    "NoMemoryEffect": traits.NoMemoryEffect,
    "NoTerminator": traits.NoTerminator,
    "Pure": traits.Pure,
    "RecursiveMemoryEffects": traits.RecursiveMemoryEffect,
    "RecursivelySpeculatable": traits.RecursivelySpeculatable,
    "ReturnLike": traits.ReturnLike,
    "SameOperandsAndResultType": traits.SameOperandsAndResultType,
    "SingleBlockImplicitTerminator": traits.SingleBlockImplicitTerminator,
    "Terminator": traits.IsTerminator,
}
"""The traits that have a class in Python, by their name in a declaration."""


def classes(dialect):
    """The classes of a dialect by the name of their operation, without the dialect's."""
    module = importlib.import_module(f"forklift.dialects.{dialect}")
    operations = getattr(module, DIALECTS[dialect]).operations
    return {op.name.removeprefix(f"{dialect}."): op for op in operations}


def declarations(dialect):
    """What Rust knows about the operations of a dialect."""
    text = (CRATES / f"forklift-{dialect}" / "src" / f"{dialect}.toml").read_text(encoding="utf-8")
    return tomllib.loads(text)["op"]


EACH_OP = [(dialect, name) for dialect in DIALECTS for name in declarations(dialect)]


def how_many(text):
    """How many values, regions or blocks a declaration allows in one place."""
    if text == "at most 1" or text.endswith("?"):
        return "optional"
    return "many" if text.endswith(("*", ")")) else "one"


def how_many_in_class(definition):
    if isinstance(definition, OptionalDef):
        return "optional"
    return "many" if isinstance(definition, VariadicDef) else "one"


@pytest.fixture(name="pair")
def class_and_declaration(request):
    """The definition of a class, and the declaration of the same operation."""
    dialect, name = request.param
    return classes(dialect)[name].get_irdl_definition(), declarations(dialect)[name]


@pytest.mark.parametrize("dialect", DIALECTS)
def test_each_operation_has_a_class(dialect):
    assert sorted(classes(dialect)) == sorted(declarations(dialect))


@pytest.mark.parametrize("pair", EACH_OP, ids=".".join, indirect=True)
def test_places(pair):
    """Operands, results, regions and successors stand in the same order."""
    ours, declared = pair
    for kind in ("operands", "results", "successors"):
        wanted = [how_many(text) for text in declared.get(kind, {}).values()]
        assert [how_many_in_class(each) for _, each in getattr(ours, kind)] == wanted, kind


@pytest.mark.parametrize("pair", EACH_OP, ids=".".join, indirect=True)
def test_regions(pair):
    """A region that has to have one block says so. One that may be empty can't."""
    ours, declared = pair
    wanted = list(declared.get("regions", {}).values())
    kinds = (SingleBlockRegionDef, VarSingleBlockRegionDef)
    single = [isinstance(each, kinds) for _, each in ours.regions]
    assert single == [text in ("1", "1*") for text in wanted]
    many = [isinstance(each, VariadicDef) for _, each in ours.regions]
    assert many == [text.endswith("*") for text in wanted]
    assert not any(isinstance(each, OptRegionDef) for _, each in ours.regions)


@pytest.mark.parametrize("pair", EACH_OP, ids=".".join, indirect=True)
def test_properties(pair):
    ours, declared = pair
    wanted = declared.get("attributes", {})
    sizes = {option.attribute_name for option in ours.options}
    assert set(ours.properties) - sizes == set(wanted)
    assert ours.attributes == {}
    optional = {name for name, each in ours.properties.items() if isinstance(each, OptionalDef)}
    assert optional == {name for name, text in wanted.items() if text.endswith("?")}


@pytest.mark.parametrize("pair", EACH_OP, ids=".".join, indirect=True)
def test_options(pair):
    """Rust keeps the sizes of groups of operands in a property."""
    ours, declared = pair
    names = {"AttrSizedOperandSegments", "AttrSizedResultSegments"}
    wanted = names.intersection(declared.get("traits", []))
    assert {type(option).__name__ for option in ours.options} == wanted
    kinds = (AttrSizedOperandSegments, AttrSizedResultSegments)
    assert all(each.as_property for each in ours.options if isinstance(each, kinds))


def names_in(text):
    """The names in the round brackets of a trait."""
    return sorted(text.partition("(")[2].rstrip(")").split(", "))


@pytest.mark.parametrize("pair", EACH_OP, ids=".".join, indirect=True)
def test_traits(pair):
    ours, declared = pair
    wanted = {text.partition("(")[0]: text for text in declared.get("traits", [])}
    kinds = {type(trait): trait for trait in ours.traits.traits}
    assert {name for name, kind in TRAITS.items() if kind in kinds} == wanted.keys() & TRAITS.keys()
    if parent := kinds.get(traits.HasParent):
        assert sorted(op.name for op in parent.op_types) == names_in(wanted["HasParent"])
    if end := kinds.get(traits.SingleBlockImplicitTerminator):
        assert [end.op_type.name] == names_in(wanted["SingleBlockImplicitTerminator"])


def parse(text):
    context = Context()
    for name, dialect in get_all_dialects().items():
        context.register_dialect(name, dialect)
    return Parser(context, text).parse_module()


VALUES = """
module {
  func.func private @f()
  %half, %small, %scale, %number, %tensor = "test.op"() :
      () -> (f16, f4E2M1FN, f8E8M0FNU, i32, tensor<8xf32>)
}
"""


def loop_with(tensor):
    """Make a loop from 0 to 8 that several threads can run, and that hands on a tensor."""
    names = ("static_lower_bound", "static_upper_bound", "static_step")
    bounds = {
        name: DenseArrayBase.from_list(i64, [at]) for name, at in zip(names, (0, 8, 1), strict=True)
    }
    body = Region(Block(arg_types=[scf.IndexType(), tensor.type]))
    return scf.ForallOp([], [], [], [tensor], [tensor.type], body, **bounds)


def test_constructors_from_declarations():
    """The classes that forklift-declare wrote have constructors, which fill in what they can."""
    module = parse(VALUES)
    half, small, scale, number, tensor = module.body.block.last_op.results
    call = func.ConstantOp(FunctionType.from_lists([], []), value=SymbolRefAttr("f"))
    module.body.block.add_ops(
        [
            arith.ConvertFOp(half, bf16),
            arith.FlushDenormalsOp(half),
            arith.IndexCastUIOp(number, scf.IndexType()),
            arith.RemFOp(half, half, fastmath=arith.FastMathFlagsAttr("fast")),
            arith.ScalingExtFOp(small, scale, f32),
            arith.ScalingTruncFOp(half, scale, small.type),
            arith.SubUIExtendedOp(number, number, i1),
            call,
            func.CallIndirectOp(call, [], []),
            loop_with(tensor),
        ]
    )
    module.verify()
    added = str(module).split("tensor<8xf32>)\n", 1)[1]
    assert (
        added
        == """\
  %0 = arith.convertf %half : f16 to bf16
  %1 = arith.flush_denormals %half : f16
  %2 = arith.index_castui %number : i32 to index
  %3 = arith.remf %half, %half fastmath<fast> : f16
  %4 = arith.scaling_extf %small, %scale : f4E2M1FN, f8E8M0FNU to f32
  %5 = arith.scaling_truncf %half, %scale : f16, f8E8M0FNU to f4E2M1FN
  %diff, %borrow = arith.subui_extended %number, %number : i32, i1
  %f = func.constant @f : () -> ()
  func.call_indirect %f() : () -> ()
  %6 = scf.forall (%arg0) in (8) shared_outs(%arg1 = %tensor) -> (tensor<8xf32>) {
    scf.forall.in_parallel {
    }
  }
}"""
    )


def test_defaults():
    """What Rust declares a default for is there, however the operation was made."""
    half = TestOp(result_types=[f16]).results[0]
    nothing = arith.FastMathFlagsAttr("none")
    made = arith.AddfOp.create(operands=[half, half], result_types=[f16])
    assert made.fastmath == nothing
    assert arith.FlushDenormalsOp(half).fastmath == nothing
    assert arith.ConvertFOp(half, bf16).fastmath is None


NO_NANS_OR_INFS = [arith.FastMathFlag.NO_NANS, arith.FastMathFlag.NO_INFS]


@pytest.mark.parametrize(
    "text, attr",
    [
        ("#arith.fastmath<nnan,ninf>", arith.FastMathFlagsAttr(NO_NANS_OR_INFS)),
        ("#arith.fastmath<fast>", arith.FastMathFlagsAttr("fast")),
        ("#arith.overflow<nsw>", arith.IntegerOverflowAttr([arith.IntegerOverflowFlag.NSW])),
        ("#arith.overflow<none>", arith.IntegerOverflowAttr("none")),
        ("#ub.poison", ub.PoisonAttr()),
    ],
)
def test_attributes_from_declarations(text, attr):
    """An attribute that Rust reads has the class from its dialect's module."""
    given = parse(f'"test.op"() {{ it = {text} }} : () -> ()').body.block.first_op.attributes["it"]
    assert type(given) is type(attr)
    assert str(given) == text
    assert given == attr


def test_fields():
    """A field gives what the operation has under the name that the declaration uses."""
    module = parse("""
    %a, %b = "test.op"() : () -> (i32, i32)
    %c = arith.divsi %a, %b exact : i32
    %d = arith.addi %a, %c overflow<nsw> : i32
    """)
    source, quotient, total = module.body.block.ops
    assert isinstance(quotient, arith.DivSIOp)
    assert (quotient.lhs, quotient.rhs) == tuple(source.results)
    assert quotient.is_exact is quotient.properties["isExact"]
    assert total.overflow_flags == arith.IntegerOverflowAttr([arith.IntegerOverflowFlag.NSW])
    quotient.is_exact = None
    assert "isExact" not in quotient.properties
    assert str(quotient) == "%c = arith.divsi %a, %b : i32"
