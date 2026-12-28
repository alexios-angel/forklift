"""What a dialect can say about all its operations, as in `xdsl.dialect_interfaces`."""


class DialectInterface:
    """What a dialect has to say for one purpose. Each purpose has a subclass.

    A dialect is given objects of these classes, and `Dialect.get_interface` finds one by its class.
    See https://mlir.llvm.org/docs/Interfaces/#dialect-interfaces.
    """
