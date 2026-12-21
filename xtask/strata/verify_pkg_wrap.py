"""Run Strata's verify_pkg.py with a licence-notice rule added for LLVM's libomp.

Strata's verify_pkg.py refuses a bundled library with no rule in
tools/packaging/lib_notices.py. Under the LTO setting the TheRock clang links strata-nemochonk to
libomp.so, which has none. libomp is LLVM (Apache-2.0 with LLVM exceptions), the text
rocm-comgr-llvm.txt carries. The rule is added here, without editing Strata's files; verify_pkg.py
imports lib_notices from its own sys.path, so it gets this same patched module.
Usage: python3 verify_pkg_wrap.py <strata_dir> <verify_pkg.py args...>
"""

import runpy
import sys
from pathlib import Path

packaging = Path(sys.argv[1]) / "tools" / "packaging"
sys.path.insert(0, str(packaging))
import lib_notices

lib_notices.RULES.append((("libomp*",), ("rocm-comgr-llvm.txt",)))
script = str(packaging / "nemochonk" / "verify_pkg.py")
sys.argv = [script, *sys.argv[2:]]
runpy.run_path(script, run_name="__main__")