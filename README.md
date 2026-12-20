# cairo-cuda

## Overview

Compiler to convert Cairo's intermediate representation "Sierra" code to NVVM IR.

## Build

```sh
docker build -t cairo-cuda-ubuntu24-cuda12-llvm19:latest -f container/ubuntu24-cuda12-llvm19/Dockerfile .
./container/scripts/dcr
./container/scripts/dex cargo build --locked --workspace
```

Use `./container/scripts/dex cargo test --locked --workspace` to run the tests.
