# Changes in this copy

This is fxtranslate 0.5.1 from crates.io (MPL-2.0) without its tests and examples.
Vitral changes three files:

- `src/gemmology_shim.cpp`: allocates with `_aligned_malloc` on Windows. MinGW has no
  `std::aligned_alloc`, so the original builds its slow kernel there.
- `build.rs` and `src/gemm.rs`: build an AVX2 and an SSSE3 kernel on x86_64 and pick one
  when the program runs. The original always needs AVX2.

`Cargo.toml` no longer lists the tests, the examples and the `cdylib`.
