#!/bin/sh -e
# Records what the real mlir-opt prints and says about the files in tests/messages, in both forms.
# Run it from the top folder of the repository: tests/record/messages.sh
image=forklift-llvm:23.1.4
podman build -q --memory=2g -t $image tests/record
podman run --rm --memory=1g --network=none --user=root -v ./tests/messages:/messages $image sh -ec '
    cd /messages
    options="--split-input-file --allow-unregistered-dialect"
    for file in *.mlir; do
        name=${file%.mlir}
        mlir-opt $options "$file" > /tmp/out 2> "$name.errors" || true
        mv /tmp/out "$name.custom"
        mlir-opt $options --mlir-print-op-generic "$file" > /tmp/out 2> /dev/null || true
        mv /tmp/out "$name.generic"
    done'
