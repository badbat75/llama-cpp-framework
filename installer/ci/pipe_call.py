"""One request on the manager's named pipe, as whoever runs this: `python pipe_call.py <base64 of
the request's JSON>` prints the reply's JSON. For the verbs `pai` has no command for.

The pipe is opened with the rights the product's client asks (`pai_core::client::pipe`):
a plain `open` asks more than the pipe gives a user who is no administrator. The frame is the
body's length as a u32, little-endian, then the body."""
import base64
import ctypes
import msvcrt
import os
import struct
import sys
from ctypes import wintypes

PIPE = r"\\.\pipe\private-ai-manager"
ACCESS = 0x0012008B          # FILE_GENERIC_READ | FILE_WRITE_DATA
FLAGS = 0x00110000           # SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION
OPEN_EXISTING, BUSY = 3, 231


def connect():
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.restype = wintypes.HANDLE
    kernel.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID,
                                   wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
    for _ in range(10):
        handle = kernel.CreateFileW(PIPE, ACCESS, 0, None, OPEN_EXISTING, FLAGS, None)
        if handle != wintypes.HANDLE(-1).value:
            return msvcrt.open_osfhandle(handle, os.O_BINARY)
        error = ctypes.get_last_error()
        if error != BUSY:
            sys.exit(f"the manager's pipe did not open: error {error}")
        kernel.WaitNamedPipeW(PIPE, 2000)
    sys.exit("the manager's pipe stayed busy")


def read(pipe, length):
    data = b""
    while len(data) < length:
        more = os.read(pipe, length - len(data))
        if not more:
            sys.exit("the manager closed the pipe")
        data += more
    return data


def main():
    body = base64.b64decode(sys.argv[1])
    pipe = connect()
    os.write(pipe, struct.pack("<I", len(body)) + body)
    reply = read(pipe, struct.unpack("<I", read(pipe, 4))[0])
    sys.stdout.buffer.write(reply)


if __name__ == "__main__":
    main()
