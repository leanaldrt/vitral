# Changes in this copy

This is fxtranslate 0.5.1 from crates.io (MPL-2.0) without its tests and examples.
Vitral changes four files:

- `src/gemmology_shim.cpp`: allocates with `_aligned_malloc` on Windows. MinGW has no
  `std::aligned_alloc`, so the original builds its slow kernel there.
- `build.rs` and `src/gemm.rs`: build an AVX2 and an SSSE3 kernel on x86_64 and pick one
  when the program runs. The original always needs AVX2.
- `src/cache.rs` and `Cargo.toml`: use ruzstd 0.9.1, because 0.7 has RUSTSEC-2026-0344
  (a small file can use up the memory).

`Cargo.toml` no longer lists the tests, the examples and the `cdylib`.
