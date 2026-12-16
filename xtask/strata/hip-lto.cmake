# Included by project() through -DCMAKE_PROJECT_INCLUDE (xtask build strata, the LTO setting of the [strata]
# part of config-build.toml): the LTO flags CMake cannot add by itself, appended to what Strata's own configure
# line carries (this file replaces nothing). See docs/build-compiling.md, "Strata engine build".
# - CMake's IPO property covers C, CXX, CUDA and Fortran only (CMakeHIPInformation.cmake has no IPO flags for
#   the HIP language), so the host half of the .cu translation units needs -flto=thin by hand.
# - ThinLTO, not -flto: GCC's LTO IL is opaque to clang's linker plugin, while ThinLTO objects keep an ELF
#   symbol table, which is what lets llvm-ar index the archives and lld resolve the members
#   (docs/build-compiling.md, "Strata engine build").
# - the link is driven by clang++, so it needs the LLVM linker: GNU ld cannot read the bitcode.
# The LTO setting pairs this with one LLVM toolchain: CMAKE_C/CXX_COMPILER at the dist's clang, CMAKE_AR and
# CMAKE_RANLIB at its llvm-ar/llvm-ranlib, CMAKE_INTERPROCEDURAL_OPTIMIZATION=ON.
add_compile_options(-flto=thin)
add_link_options(-fuse-ld=lld)
