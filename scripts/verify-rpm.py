#!/usr/bin/env python3
"""Verify a Squirminal RPM: headers + payload contents (no rpm toolchain needed)."""
import sys

if len(sys.argv) != 2:
    print("usage: verify-rpm.py <file.rpm>", file=sys.stderr)
    sys.exit(2)

import rpmfile  # noqa: E402  (pip --user rpmfile)

path = sys.argv[1]
with open(path, "rb") as f:
    _span, h = rpmfile.get_headers(f)
print("NAME    :", h.get("name"))
print("VERSION :", h.get("version"), "-", h.get("release"))
print("ARCH    :", h.get("arch"))
print("LICENSE :", h.get("license"))
print("SUMMARY :", h.get("summary"))
print("PAYLOAD :")
with rpmfile.open(path) as rpm:
    for m in rpm.getmembers():
        print(f"    {m.name}  {m.size/1e6:.2f} MB  mode={oct(m.mode)}")
