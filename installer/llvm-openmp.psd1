# LLVM's OpenMP runtime, libomp.dll, which the Windows engines link and carry in
# place of Visual Studio's libomp140.x86_64.dll, a file that may not be shipped
# (ARCHITECTURE.md, "The Windows packages carry every library they need").
# Installed by scripts\00-install-prerequisites.ps1 as
# <DistRoot>\LLVM-OpenMP\<Version>\windows, read by xtask build and xtask package.
# Unlike the GPU dists (dist-sources.psd1, never pinned), this IS pinned: a new
# version is a deliberate edit of the five values, then a build and a speed test.
@{
    # The release tag without its llvmorg-.
    Version = '23.1.7'

    # The whole LLVM of that release for x64 (about 900 MB), which three files are taken
    # out of. The .tar.xz, not the smaller .tar.zst, which Windows' own tar refused.
    Url = 'https://github.com/llvm/llvm-project/releases/download/llvmorg-23.1.7/clang%2Bllvm-23.1.7-x86_64-pc-windows-msvc.tar.xz'

    # Of the archive, as GitHub's API gives it for the release's asset (`digest`).
    Sha256 = '3e54d03209f260e806a303304766ce1c8451b931f846fbfb94938416c632eac0'

    # Of bin\libomp.dll and lib\libomp.lib in that archive, taken once its own hash
    # had matched: the copies laid in the dist root are compared with these.
    DllSha256 = 'f5fb8dc7cc01ab4db47e864ba6834508babbf883779ced5bcd313b4b96934d23'
    LibSha256 = '39711f232472efeccd58db07afe0b3060154d57be56968071d6c0e9f8b7b710f'
}
