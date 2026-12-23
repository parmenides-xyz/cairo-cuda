# Cairo CUDA

Cairo CUDA is a compiler backend for executing Cairo programs on NVIDIA GPUs.

## Overview

Cairo CUDA builds on [Cairo Native](https://github.com/starkware-libs/cairo_native) and [Rust CUDA](https://github.com/Rust-GPU/rust-cuda). It takes Cairo's intermediate representation, Sierra, and lowers it through MLIR and LLVM to NVVM IR. NVIDIA's libNVVM then compiles the resulting bitcode to PTX.

The backend adapts Cairo's integer representations, field arithmetic, and runtime functions for GPU execution.

The repository consists of two crates:

* `cairo_codegen_nvvm`: the code generation backend for Cairo, targeting libNVVM.
* `cairo_codegen_nvvm_macros`: procedural macros for the backend.

Cairo CUDA is experimental and supports a subset of Cairo programs.

## Building

The compiler requires LLVM and MLIR 19, the CUDA Toolkit with libNVVM, and the Rust toolchain specified in `rust-toolchain.toml`. The [container](container/ubuntu24-cuda12-llvm19/Dockerfile) provides the LLVM and CUDA build environment.

```sh
cargo build --locked --workspace
```

## Acknowledgments

* [Cairo Native](https://github.com/starkware-libs/cairo_native) for Sierra compilation through MLIR and LLVM.
* [Rust CUDA](https://github.com/Rust-GPU/rust-cuda) for the NVVM code generation backend. See also the [Rust CUDA Guide](https://rust-gpu.github.io/rust-cuda/nvvm/backends.html) and the [Rust CUDA project update](https://rust-gpu.github.io/blog/2025/03/18/rust-cuda-update/).

## License

Licensed under the [MIT License](LICENSE-MIT). The same file includes the license for the embedded LLVM runtime.
