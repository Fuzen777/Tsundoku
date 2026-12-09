# vcpkg's own x64-windows-static-md triplet (static libraries, the dynamic CRT, as Rust's MSVC builds link), with two
# settings of Tsundoku's. Scripts\Setup-Libtorrent.ps1 gives it to vcpkg with --overlay-triplets.
set(VCPKG_TARGET_ARCHITECTURE x64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE static)
set(VCPKG_PROVIDED_FORTRAN ON)

# A Visual Studio update changes the compiler's hash, which vcpkg otherwise folds into every library's ABI hash: every
# library would then miss the binary cache and be built again, about 36 minutes. Their sources and options still count.
set(VCPKG_DISABLE_COMPILER_TRACKING ON)

# Rust links the release CRT in its debug builds too, and vcpkg-rs only links the release libraries: the debug ones
# would double the build for nothing.
set(VCPKG_BUILD_TYPE release)
