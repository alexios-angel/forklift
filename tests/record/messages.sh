#!/bin/sh -e
# Records what the real mlir-opt prints and says about the files in tests/messages.
# Run it from the top folder of the repository: tests/record/messages.sh
image=forklift-llvm:23.1.4
podman build -q --memory=2g -t $image tests/record
podman run --rm --memory=1g --network=none --user=root -v ./tests/messages:/messages $image sh -ec '
    cd /messages
    for file in *.mlir; do
        mlir-opt --split-input-file --allow-unregistered-dialect --mlir-print-op-generic "$file" \
            > /tmp/out 2> "${file%.mlir}.errors" || true
        mv /tmp/out "${file%.mlir}.printed"
    done'
