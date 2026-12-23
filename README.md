# cairo-cuda

Custom codegen backend for Cairo, the first Turing-complete language for creating provable programs. Execute STARK-provable programs directly on NVIDIA GPUs!

## Overview

Compiler to convert Cairo's intermediate representation ``Sierra'' to NVVM IR. The repository consists of two crates:

* `cairo_codegen_nvvm`: custom codegen backend for Cairo, targeting libNVVM.
* `cairo_codegen_nvvm_macros`: procedural macros for the backend.

## Building

We require LLVM and MLIR 19. Refer to the [container](container/ubuntu24-cuda12-llvm19/Dockerfile) for the LLVM + CUDA build environment.

```sh
cargo build --locked --workspace
```

## Acknowledgments

* [cairo_native](https://github.com/starkware-libs/cairo_native)
* [rust-cuda](https://github.com/Rust-GPU/rust-cuda)

## LLM Usage
I used OpenAI's [Codex](https://openai.com/codex/) to help draft and revise parts of the implementation. This primarily involved exploring prior work (custom codegen backends for Rust compilers, for example) and writing boilerplate code (I did not handwrite certain Rust utilities, for example).
