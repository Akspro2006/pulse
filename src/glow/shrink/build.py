"""Builds shrink.hlsl into vs.bin and ps.bin with Windows' own compiler. Run after changing it."""
import ctypes as c, pathlib

here = pathlib.Path(__file__).parent
src = (here / "shrink.hlsl").read_bytes()
d = c.WinDLL("d3dcompiler_47")


def blob(p):
    vt = c.cast(c.cast(p, c.POINTER(c.c_void_p))[0], c.POINTER(c.c_void_p))
    ptr = c.WINFUNCTYPE(c.c_void_p, c.c_void_p)(vt[3])(p)
    return c.string_at(ptr, c.WINFUNCTYPE(c.c_size_t, c.c_void_p)(vt[4])(p))


for name in ("vs", "ps"):
    out, err, small = c.c_void_p(), c.c_void_p(), c.c_void_p()
    # 1 << 15: the best optimisation
    hr = d.D3DCompile(src, c.c_size_t(len(src)), None, None, None, name.encode(), f"{name}_4_0".encode(), 1 << 15, 0, c.byref(out), c.byref(err))
    if hr:
        raise SystemExit(blob(err).decode())
    code = blob(out)
    # without the names and notes for debugging
    if d.D3DStripShader(code, c.c_size_t(len(code)), 7, c.byref(small)) == 0:
        code = blob(small)
    (here / f"{name}.bin").write_bytes(code)
    print(name, len(code), "bytes")
