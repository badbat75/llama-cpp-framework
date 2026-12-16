# Included by the first project() through -DCMAKE_PROJECT_TOP_LEVEL_INCLUDES (02-build.sh / 02-build.ps1,
# the HIP engine), with -DSTRATA_FW_OFFLOAD_JOBS=<N> from CFG_OFFLOAD_JOBS / OffloadJobs.
# Each HIP translation unit carries the device code of every arch in the list, and clang's offload driver
# (the only one the TheRock clang has) builds and links those images one arch after the other, on one core:
# a heavy unit at the end of the build keeps most cores idle for a long time.  --offload-jobs=N runs N of
# them at a time (clang --help-hidden: "the number of threads to use for device offloading tasks during
# compilation").  The output is the same; the threads multiply with ninja's jobs, so N is a config knob.
add_compile_options($<$<COMPILE_LANGUAGE:HIP>:--offload-jobs=${STRATA_FW_OFFLOAD_JOBS}>)
