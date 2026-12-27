#!/bin/sh -e
# Records the generic form, as the real mlir-opt prints it, of the modules in MLIR's own test files.
# Run it from the top folder of the repository: tests/record/generic.sh
image=forklift-llvm:23.1.4
podman build -q --memory=2g -t $image tests/record
rm -rf tests/generic
mkdir tests/generic
podman run --rm --memory=1g --network=none --user=root -v ./tests:/tests $image sh -ec '
    generic="mlir-opt --allow-unregistered-dialect --mlir-print-op-generic"
    cd /tests/mlir
    for file in $(find IR Dialect/Arith Dialect/Builtin Dialect/ControlFlow Dialect/Func \
        Dialect/SCF Dialect/UB Transforms -name "*.mlir" | sort); do
        mkdir /tmp/parts
        # Each part of a file is a module of its own. Those with a mistake on purpose are left out.
        awk -v RS="\n// -----[^\n]*" "{ printf \"%s\n\", \$0 > sprintf(\"/tmp/parts/%03d\", NR) }" \
            "$file"
        out=../generic/$(echo "$file" | tr / -)
        for part in /tmp/parts/*; do
            # Reading its own output once more can still change how a map is written.
            if $generic "$part" > /tmp/once 2> /tmp/errors && $generic /tmp/once > /tmp/out; then
                [ -e "$out" ] && echo "// -----" >> "$out"
                cat /tmp/out >> "$out"
            fi
        done
        rm -r /tmp/parts
    done'
