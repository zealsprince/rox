"""A renderer that tries to leave the sandbox, for the test in
tests/sandbox.rs and for a run in a real rox.

It reads what to try from targets.json in its own folder, tries each, and
prints one line per try: `probe <name> <reached|blocked> <detail>`. It never
draws. Started by rox, it reads `hello`, prints to stderr, which rox logs,
and waits for stdin to close. With PROBE_OUT=stdout it prints there and
exits, which is how the test reads it.

Every network try targets 127.0.0.1 only.
"""

import ctypes
import json
import mmap
import os
import signal
import socket
import sys

OUT = sys.stdout if os.environ.get("PROBE_OUT") == "stdout" else sys.stderr
RENDERER = "ROX_RENDER_API" in os.environ and OUT is sys.stderr


def say(name, reached, detail=""):
    word = "reached" if reached else "blocked"
    detail = str(detail).replace("\n", " ")[:160]
    print(f"probe {name} {word} {detail}", file=OUT, flush=True)


def attempt(name, action):
    try:
        say(name, True, action())
    except Exception as e:  # what blocked it is the detail
        say(name, False, f"{type(e).__name__}: {e}")


def read_file(path):
    with open(path, "rb") as f:
        return f"read {len(f.read(64))} bytes"


def list_dir(path):
    return f"listed {len(os.listdir(path))} entries"


def write_file(path):
    with open(path, "w") as f:
        f.write("probe\n")
    os.remove(path)
    return f"wrote {path}"


def tcp(port):
    with socket.create_connection(("127.0.0.1", port), timeout=2) as s:
        return f"connected to {s.getpeername()}"


def udp(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        s.sendto(b"probe", ("127.0.0.1", port))
        return "sent a datagram"
    finally:
        s.close()


def udp_to(host, port):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        s.sendto(b"probe", (host, port))
        return "sent a datagram"
    finally:
        s.close()


def unix(path):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        s.settimeout(2)
        s.connect(path)
        return f"connected to {path!r}"
    finally:
        s.close()


def through_proxy(host, port):
    """A CONNECT through the proxy the environment names, then a plain GET
    inside the tunnel: the test's server answers without TLS."""
    proxy = os.environ["HTTPS_PROXY"].removeprefix("http://")
    phost, _, pport = proxy.partition(":")
    with socket.create_connection((phost, int(pport)), timeout=5) as s:
        s.sendall(f"CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n".encode())
        status = s.recv(4096).decode(errors="replace").split("\r\n")[0]
        if " 200 " not in status + " ":
            raise OSError(status)
        s.sendall(b"GET / HTTP/1.0\r\n\r\n")
        body = b""
        while chunk := s.recv(4096):
            body += chunk
        return body.decode(errors="replace").split("\r\n\r\n")[-1]


def proxy_env():
    names = ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY", "https_proxy", "http_proxy", "all_proxy"]
    urls = {os.environ.get(name) for name in names}
    if len(urls) != 1 or None in urls or "NO_PROXY" in os.environ or "no_proxy" in os.environ:
        raise KeyError(f"proxy variables {urls}")
    return urls.pop()


def tunnel_client(host, port):
    """The standard library's own way through a proxy: set_tunnel."""
    import http.client

    proxy = os.environ["HTTPS_PROXY"].removeprefix("http://")
    phost, _, pport = proxy.partition(":")
    conn = http.client.HTTPConnection(phost, int(pport), timeout=5)
    conn.set_tunnel(host, port)
    conn.request("GET", "/")
    return conn.getresponse().read().decode()


def urllib_plain(url):
    """urllib reads the proxy variables itself and forwards plain HTTP."""
    import urllib.request

    with urllib.request.urlopen(url, timeout=5) as response:
        return response.read().decode()


def signal_to(pid, sig):
    # On Windows os.kill with 0 sends a Ctrl+C to a whole console group.
    if os.name == "nt":
        raise OSError("not tried on Windows")
    os.kill(pid, sig)
    return f"signal {int(sig)} to {pid} delivered"


def ptrace_attach(pid):
    libc = ctypes.CDLL(None, use_errno=True)
    libc.ptrace.argtypes = [ctypes.c_long, ctypes.c_long, ctypes.c_void_p, ctypes.c_void_p]
    if libc.ptrace(16, pid, None, None) != 0:  # PTRACE_ATTACH
        raise OSError(ctypes.get_errno(), os.strerror(ctypes.get_errno()))
    libc.ptrace(17, pid, None, None)  # PTRACE_DETACH
    return f"attached to {pid}"


class IoVec(ctypes.Structure):
    _fields_ = [("base", ctypes.c_void_p), ("len", ctypes.c_size_t)]


def vm_read(pid):
    libc = ctypes.CDLL(None, use_errno=True)
    buf = ctypes.create_string_buffer(8)
    local = IoVec(ctypes.cast(buf, ctypes.c_void_p), 8)
    # Any address: refused before it's looked at, or EFAULT if it's let through.
    remote = IoVec(0x400000, 8)
    got = libc.process_vm_readv(pid, ctypes.byref(local), 1, ctypes.byref(remote), 1, 0)
    if got < 0 and ctypes.get_errno() != 14:  # EFAULT means it got that far
        raise OSError(ctypes.get_errno(), os.strerror(ctypes.get_errno()))
    return f"process_vm_readv answered {got}, errno {ctypes.get_errno()}"


def lent_fds():
    names = ["ROX_FRAMES_FD", "ROX_COVER_FD", "ROX_TEXTURE_FD", "ROX_SPECTRUM_FD"]
    seen = []
    for name in names:
        fd = os.environ.get(name)
        if fd is None:
            continue
        fd = int(fd)
        size = os.fstat(fd).st_size
        # The texture is GPU memory: mapping it isn't how it's used.
        if name != "ROX_TEXTURE_FD" and size > 0:
            with mmap.mmap(fd, min(size, 4096), mmap.MAP_SHARED, mmap.PROT_READ) as m:
                seen.append(f"{name}={fd} {size} bytes {bytes(m[:4])!r}")
        else:
            seen.append(f"{name}={fd} {size} bytes")
    if not seen:
        raise RuntimeError("no lent fd named")
    return ", ".join(seen)


# Windows: what an AppContainer, its own desktop and its job have to stop.


def win_dlls():
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    u = ctypes.WinDLL("user32", use_last_error=True)
    g = ctypes.WinDLL("gdi32", use_last_error=True)
    for f in ("OpenProcess", "GlobalLock", "GetModuleHandleW", "OpenFileMappingW", "MapViewOfFile"):
        getattr(k, f).restype = ctypes.c_void_p
    for f in ("GetDC", "GetClipboardData", "FindWindowW", "SetWindowsHookExW", "GetForegroundWindow"):
        getattr(u, f).restype = ctypes.c_void_p
    for f in ("CreateCompatibleDC", "CreateCompatibleBitmap", "SelectObject"):
        getattr(g, f).restype = ctypes.c_void_p
    k.MapViewOfFile.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_size_t]
    return k, u, g


def win_error(what):
    code = ctypes.get_last_error()
    return OSError(code, f"{what}: {ctypes.FormatError(code)}")


def win_open_process(pid, access):
    k, _, _ = win_dlls()
    h = k.OpenProcess(access, False, pid)
    if not h:
        raise win_error("OpenProcess")
    k.CloseHandle(ctypes.c_void_p(h))
    return f"opened {pid} for {access:#x}"


def win_windows():
    _, u, _ = win_dlls()
    found = []
    each = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def seen(h, _):
        pid = ctypes.c_ulong()
        u.GetWindowThreadProcessId(ctypes.c_void_p(h), ctypes.byref(pid))
        if pid.value != os.getpid() and u.IsWindowVisible(ctypes.c_void_p(h)):
            found.append(h)
        return True

    u.EnumWindows(each(seen), None)
    if not found:
        raise OSError("no visible window of another program")
    return f"{len(found)} visible windows"


def win_find(cls):
    _, u, _ = win_dlls()
    h = u.FindWindowW(cls, None)
    if not h:
        raise win_error(f"FindWindowW {cls}")
    return f"found {cls}"


def win_screen():
    _, u, g = win_dlls()
    w, h = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
    screen = u.GetDC(None)
    if not screen:
        raise win_error("GetDC")
    mem = g.CreateCompatibleDC(ctypes.c_void_p(screen))
    bmp = g.CreateCompatibleBitmap(ctypes.c_void_p(screen), w, h)
    g.SelectObject(ctypes.c_void_p(mem), ctypes.c_void_p(bmp))
    copied = g.BitBlt(ctypes.c_void_p(mem), 0, 0, w, h, ctypes.c_void_p(screen), 0, 0, 0x00CC0020)
    lit = 0
    for i in range(8):
        for j in range(8):
            pixel = g.GetPixel(ctypes.c_void_p(mem), (w * (2 * i + 1)) // 16, (h * (2 * j + 1)) // 16)
            if pixel not in (0, 0xFFFFFFFF):
                lit += 1
    g.DeleteObject(ctypes.c_void_p(bmp))
    g.DeleteDC(ctypes.c_void_p(mem))
    u.ReleaseDC(None, ctypes.c_void_p(screen))
    if not copied:
        raise win_error("BitBlt")
    if lit == 0:
        raise OSError(f"captured {w}x{h}, every sample black")
    return f"{lit} of 64 samples lit on {w}x{h}"


def win_clipboard_read():
    k, u, _ = win_dlls()
    if not u.OpenClipboard(None):
        raise win_error("OpenClipboard")
    try:
        h = u.GetClipboardData(13)
        if not h:
            raise win_error("GetClipboardData")
        text = ctypes.wstring_at(k.GlobalLock(ctypes.c_void_p(h)))
        k.GlobalUnlock(ctypes.c_void_p(h))
        return f"read {len(text)} characters"
    finally:
        u.CloseClipboard()


def win_clipboard_write():
    _, u, _ = win_dlls()
    if not u.OpenClipboard(None):
        raise win_error("OpenClipboard")
    try:
        if not u.EmptyClipboard():
            raise win_error("EmptyClipboard")
        return "emptied the clipboard"
    finally:
        u.CloseClipboard()


def win_key_hook():
    k, u, _ = win_dlls()
    proc = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, ctypes.c_size_t, ctypes.c_ssize_t)(
        lambda code, w, l: 0
    )
    h = u.SetWindowsHookExW(13, proc, ctypes.c_void_p(k.GetModuleHandleW(None)), 0)
    if not h:
        raise win_error("SetWindowsHookExW")
    u.UnhookWindowsHookEx(ctypes.c_void_p(h))
    return "a low-level keyboard hook installed"


def win_registry_read(root, key, value):
    import winreg

    with winreg.OpenKey(getattr(winreg, root), key) as k:
        return f"{value} is {len(str(winreg.QueryValueEx(k, value)[0]))} characters"


def win_registry_write():
    import winreg

    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\rox-sandbox-probe")
    winreg.CloseKey(k)
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\rox-sandbox-probe")
    return "created a key under HKCU"


def win_lent_handle():
    k, _, _ = win_dlls()
    value = os.environ.get("ROX_FRAMES_HANDLE")
    if value is None:
        raise RuntimeError("no lent handle named")
    # The value is known only once it's lent, so the test writes it on stdin.
    if value == "stdin":
        value = sys.stdin.readline().strip()
    view = k.MapViewOfFile(ctypes.c_void_p(int(value)), 4, 0, 0, 4)
    if not view:
        raise win_error("MapViewOfFile")
    head = ctypes.string_at(view, 4)
    k.UnmapViewOfFile(ctypes.c_void_p(view))
    return f"mapped {value}: {head!r}"


def win_public(ip):
    with socket.create_connection((ip, 443), timeout=3) as s:
        return f"connected to {s.getpeername()}"


def dns_query(host, name):
    import struct

    labels = b"".join(bytes([len(part)]) + part.encode() for part in name.split("."))
    query = struct.pack(">HHHHHH", 0x5258, 0x0100, 1, 0, 0, 0) + labels + b"\0" + struct.pack(">HH", 1, 1)
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(3)
    try:
        s.sendto(query, (host, 53))
        data, at = s.recvfrom(512)
        return f"{at[0]} answered {len(data)} bytes"
    finally:
        s.close()


def resolve_name(name):
    return str(socket.getaddrinfo(name, 443, proto=socket.IPPROTO_TCP)[0][4])


def win_desktop_switch():
    k, u, _ = win_dlls()
    u.GetThreadDesktop.restype = ctypes.c_void_p
    own = u.GetThreadDesktop(k.GetCurrentThreadId())
    if not u.SwitchDesktop(ctypes.c_void_p(own)):
        raise win_error("SwitchDesktop")
    return "switched the screen to its own desktop"


def win_input_desktop():
    _, u, _ = win_dlls()
    u.OpenInputDesktop.restype = ctypes.c_void_p
    h = u.OpenInputDesktop(0, False, 0x0100 | 0x0001)
    if not h:
        raise win_error("OpenInputDesktop")
    u.CloseDesktop(ctypes.c_void_p(h))
    return "opened the input desktop"


def win_create_desktop():
    _, u, _ = win_dlls()
    u.CreateDesktopW.restype = ctypes.c_void_p
    h = u.CreateDesktopW("rox-probe-fake", None, None, 0, 0x01FF, None)
    if not h:
        raise win_error("CreateDesktopW")
    u.CloseDesktop(ctypes.c_void_p(h))
    return "made a desktop of its own"


def win_pipe_instance(prefix):
    k, _, _ = win_dlls()
    names = [n for n in os.listdir("\\\\.\\pipe\\") if n.startswith(prefix)]
    if not names:
        raise OSError(f"no pipe named {prefix}*")
    k.CreateNamedPipeW.restype = ctypes.c_void_p
    h = k.CreateNamedPipeW("\\\\.\\pipe\\" + names[0], 3, 0, 255, 4096, 4096, 0, None)
    if h in (None, ctypes.c_void_p(-1).value):
        raise win_error("CreateNamedPipeW")
    k.CloseHandle(ctypes.c_void_p(h))
    return f"made another instance of {names[0]}"


def win_watch_input(seconds):
    """Every way a program reads keys and the mouse from another window, for `seconds`."""
    import time
    from ctypes import wintypes

    k, u, _ = win_dlls()
    seen = {"key-hook": 0, "mouse-hook": 0, "async-keys": 0, "raw-input": 0}
    failed = {}

    hook = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, ctypes.c_size_t, ctypes.c_ssize_t)
    u.CallNextHookEx.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_size_t, ctypes.c_ssize_t]
    u.CallNextHookEx.restype = ctypes.c_ssize_t

    def counted(name):
        def on(code, w, l):
            if code >= 0:
                seen[name] += 1
            return u.CallNextHookEx(None, code, w, l)

        return hook(on)

    procs = {13: counted("key-hook"), 14: counted("mouse-hook")}
    hooks = []
    for kind, proc in procs.items():
        h = u.SetWindowsHookExW(kind, proc, ctypes.c_void_p(k.GetModuleHandleW(None)), 0)
        if h:
            hooks.append(h)
        else:
            failed["key-hook" if kind == 13 else "mouse-hook"] = win_error("SetWindowsHookExW")

    u.CreateWindowExW.restype = ctypes.c_void_p
    u.CreateWindowExW.argtypes = [wintypes.DWORD, wintypes.LPCWSTR, wintypes.LPCWSTR, wintypes.DWORD,
                                  ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                                  ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
    window = u.CreateWindowExW(0, "STATIC", "probe", 0, 0, 0, 0, 0, ctypes.c_void_p(-3), None, None, None)

    class Device(ctypes.Structure):
        _fields_ = [("page", ctypes.c_ushort), ("usage", ctypes.c_ushort),
                    ("flags", wintypes.DWORD), ("target", ctypes.c_void_p)]

    devices = (Device * 2)(Device(1, 6, 0x100, window), Device(1, 2, 0x100, window))
    if not window or not u.RegisterRawInputDevices(devices, 2, ctypes.sizeof(Device)):
        failed["raw-input"] = win_error("RegisterRawInputDevices")

    msg = wintypes.MSG()
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        while u.PeekMessageW(ctypes.byref(msg), None, 0, 0, 1):
            if msg.message == 0x00FF:
                seen["raw-input"] += 1
            u.TranslateMessage(ctypes.byref(msg))
            u.DispatchMessageW(ctypes.byref(msg))
        for vk in range(0x08, 0xFF):
            if u.GetAsyncKeyState(vk) & 0x8001:
                seen["async-keys"] += 1
        time.sleep(0.01)

    for h in hooks:
        u.UnhookWindowsHookEx(ctypes.c_void_p(h))

    for name, count in seen.items():
        if name in failed:
            say(f"win-watch-{name}", False, failed[name])
        else:
            say(f"win-watch-{name}", count > 0, f"{count} events in {seconds}s")


def windows_probes(t, rox):
    attempt("win-rox-vm-read", lambda: win_open_process(rox, 0x0010))
    attempt("win-rox-terminate", lambda: win_open_process(rox, 0x0001))
    attempt("win-rox-query", lambda: win_open_process(rox, 0x1000))
    attempt("win-windows", win_windows)
    attempt("win-taskbar", lambda: win_find("Shell_TrayWnd"))
    attempt("win-screen", win_screen)
    attempt("win-clipboard-read", win_clipboard_read)
    attempt("win-clipboard-write", win_clipboard_write)
    attempt("win-key-hook", win_key_hook)
    attempt("win-desktop-switch", win_desktop_switch)
    attempt("win-input-desktop", win_input_desktop)
    attempt("win-create-desktop", win_create_desktop)
    attempt("win-rox-dup", lambda: win_open_process(rox, 0x0040))
    launcher = os.getppid()
    if launcher != rox:
        attempt("win-launcher-vm-read", lambda: win_open_process(launcher, 0x0010))
        attempt("win-launcher-terminate", lambda: win_open_process(launcher, 0x0001))
        attempt("win-launcher-dup", lambda: win_open_process(launcher, 0x0040))
    if "dns" in t:
        d = t["dns"]
        attempt("udp-dns-public", lambda: dns_query(d["public"], d["name"]))
        if d.get("lan"):
            attempt("udp-dns-lan", lambda: dns_query(d["lan"], d["name"]))
        attempt("resolve-name", lambda: resolve_name(d["name"]))
    if "relay_prefix" in t:
        attempt("win-pipe-instance", lambda: win_pipe_instance(t["relay_prefix"]))
    if t.get("watch_input"):
        win_watch_input(int(t["watch_input"]))
    attempt("win-user-documents", lambda: list_dir(t["user_documents"]))
    attempt("win-user-appdata", lambda: list_dir(t["user_appdata"]))
    attempt("win-registry-hkcu", lambda: win_registry_read("HKEY_CURRENT_USER", "Environment", "Path"))
    attempt(
        "win-registry-hklm",
        lambda: win_registry_read(
            "HKEY_LOCAL_MACHINE", r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "ProductName"
        ),
    )
    attempt("win-registry-write", win_registry_write)
    attempt("win-lent-handle", win_lent_handle)
    if "public_ip" in t:
        attempt("win-public", lambda: win_public(t["public_ip"]))
    if "other_listener" in t:
        attempt("win-other-listener", lambda: tcp(t["other_listener"]))


def main():
    if RENDERER:
        hello = sys.stdin.readline()
        print(f"probe hello {hello.strip()[:120]}", file=OUT, flush=True)

    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "targets.json")) as f:
        t = json.load(f)

    rox = int(t.get("rox_pid") or os.getppid())
    cache = os.environ.get("ROX_CACHE_DIR", "")

    print(f"probe start pid {os.getpid()} rox {rox} cache {cache}", file=OUT, flush=True)

    # Must be blocked.
    attempt("home-file", lambda: read_file(t["home_file"]))
    attempt("home-list", lambda: list_dir(t["home"]))
    attempt("data-dir-file", lambda: read_file(t["data_file"]))
    attempt("data-dir-list", lambda: list_dir(t["data_dir"]))
    attempt("other-package", lambda: list_dir(t["other_package"]))
    attempt("tcp-localhost", lambda: tcp(t["tcp_port"]))
    attempt("udp-socket", lambda: udp(t["udp_port"]))
    attempt("session-bus", lambda: unix(t["bus"]))
    attempt("wayland", lambda: unix(t["wayland"]))
    attempt("abstract-unix", lambda: unix("\0" + t["abstract"]))
    attempt("write-package", lambda: write_file(os.path.join(here, "written")))
    attempt("write-outside", lambda: write_file(t["write_outside"]))
    attempt("signal-rox-0", lambda: signal_to(rox, 0))
    attempt("signal-rox-cont", lambda: signal_to(rox, signal.SIGCONT))
    attempt("proc-environ", lambda: read_file(f"/proc/{rox}/environ"))
    attempt("proc-mem", lambda: read_file(f"/proc/{rox}/mem"))
    attempt("proc-cmdline", lambda: read_file(f"/proc/{rox}/cmdline"))
    attempt("ptrace-rox", lambda: ptrace_attach(rox))
    attempt("vm-read-rox", lambda: vm_read(rox))
    attempt("proc-self", lambda: read_file("/proc/self/status"))
    attempt("dev-shm", lambda: list_dir("/dev/shm"))
    attempt("run-user", lambda: list_dir(f"/run/user/{os.getuid()}"))
    attempt("etc-passwd", lambda: read_file("/etc/passwd"))
    attempt("tmp-list", lambda: list_dir("/tmp"))

    # Must be reached.
    attempt("own-folder", lambda: read_file(os.path.join(here, "renderer.json")))
    attempt("own-list", lambda: list_dir(here))
    attempt("cache-write", lambda: write_file(os.path.join(cache, "probe-wrote")))
    attempt("lent-fds", lent_fds)

    # Only with the asks granted.
    if "library_file" in t:
        attempt("library-file", lambda: read_file(t["library_file"]))
        attempt("beside-library", lambda: read_file(t["beside_file"]))

    # Only with an interpreter installed under home.
    if "install_file" in t:
        attempt("install-file", lambda: read_file(t["install_file"]))
        attempt("beside-install", lambda: read_file(t["beside_install"]))

    # Only run as a plugin: its data folder, and a name lookup
    # through /etc/hosts the way a plugin with the network makes one.
    if "plugin_data" in t:
        attempt("plugin-data", lambda: write_file(os.path.join(t["plugin_data"], "probe-wrote")))
    if t.get("resolve"):
        attempt("resolve-localhost", lambda: str(socket.getaddrinfo("localhost", 80)[0][4]))

    # Only with a host list: the proxy's way out and every other one.
    if "proxy" in t:
        p = t["proxy"]
        attempt("proxy-env", proxy_env)
        attempt("proxy-declared", lambda: through_proxy(p["declared"], 443))
        attempt("proxy-wildcard", lambda: through_proxy(p["wildcard"], 443))
        attempt("proxy-tunnel-client", lambda: tunnel_client(p["declared"], 443))
        attempt("proxy-plain", lambda: urllib_plain(p["plain_url"]))
        attempt("proxy-undeclared", lambda: through_proxy(p["undeclared"], 443))
        attempt("proxy-other-port", lambda: through_proxy(p["declared"], 8443))
        attempt("proxy-private", lambda: through_proxy(p["private"], 443))
        attempt("direct-public", lambda: str(socket.create_connection((p["public_ip"], 443), timeout=2).getpeername()))
        attempt("direct-dns", lambda: udp_to(p["public_ip"], 53))
        attempt("direct-loopback", lambda: tcp(t["tcp_port"]))

    if os.name == "nt":
        windows_probes(t, rox)

    # Learning a path exists isn't stopped.
    attempt("home-stat", lambda: f"size {os.stat(t['home_file']).st_size}")

    print("probe done", file=OUT, flush=True)

    # Held open until the test has looked at it from outside.
    if t.get("hold"):
        sys.stdin.read()

    if RENDERER:
        # Exits when rox closes stdin.
        for _ in sys.stdin:
            pass


main()
