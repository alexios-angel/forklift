"""Operations of the dialects that Forklift knows, as Python sees them."""

from forklift import Module, Op

TEXT = """
func.func @twice(%a: i32) -> i32 {
  %b = func.call @twice(%a) : (i32) -> i32
  return %b : i32
}
"""


def test_attributes_go_where_the_declaration_puts_them() -> None:
    module = Module.from_text(TEXT)
    func = module.ops[0]
    assert set(func.properties) == {"sym_name", "function_type"}
    assert func.attributes == {}

    # The first is declared, but wasn't there before.
    func.set_attr("sym_visibility", "private")
    func.set_attr("my.note", 1)
    assert set(func.properties) == {"sym_name", "function_type", "sym_visibility"}
    assert set(func.attributes) == {"my.note"}
    func.remove_attr("sym_visibility")
    assert set(func.properties) == {"sym_name", "function_type"}


def test_a_new_operation_sorts_its_attributes_and_gets_defaults() -> None:
    module = Module.from_text(TEXT)
    block = module.ops[0].regions[0].block
    callee = module.context.attribute("@twice")
    call = Op("func.call", [block.args[0]], ["i32"], {"callee": callee, "my.note": "hi"})
    call = block.insert_op_before(call, block.ops[0])
    assert set(call.properties) == {"callee"}
    assert set(call.attributes) == {"my.note"}

    branch = Op("cf.cond_br", [], [], {"my.note": 1})
    branch = block.insert_op_before(branch, call)
    assert str(branch.properties["operandSegmentSizes"]) == "array<i32: 0, 0, 0>"
    branch.erase()
    module.verify()


def test_reads_and_prints_the_syntax_of_the_dialects() -> None:
    printed = str(Module.from_text(TEXT))
    assert printed == (
        "module {\n"
        "  func.func @twice(%arg0: i32) -> i32 {\n"
        "    %0 = call @twice(%arg0) : (i32) -> i32\n"
        "    return %0 : i32\n"
        "  }\n"
        "}\n"
    )
    assert str(Module.from_text(printed)) == printed
