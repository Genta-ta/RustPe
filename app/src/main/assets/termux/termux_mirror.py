#!/data/data/com.termux/files/usr/bin/python3
"""RustPE <-> Termux one-session mirror client.

Dijalankan di dalam Termux yang sudah terpasang (tanpa root, tanpa proot):
    python3 termux_mirror.py <port> <token>

Membuka satu PTY bash Termux (`--login -i`) dengan environment Termux asli,
lalu menjembatannya dua arah ke socket loopback RustPE. Tidak menyalin atau
memodifikasi filesystem Termux.
"""

import fcntl
import os
import pty
import select
import signal
import socket
import struct
import sys
import termios
import threading

HOST = "127.0.0.1"
MAX_READ = 4096


def read_line(sock, timeout=5.0):
    """Baca satu baris ASCII tanpa buffering agar byte berikutnya tidak tertelan."""
    sock.settimeout(timeout)
    buf = bytearray()
    try:
        while len(buf) < 256:
            b = sock.recv(1)
            if not b:
                break
            if b == b"\n":
                return bytes(buf).rstrip(b"\r")
            buf.extend(b)
    finally:
        sock.settimeout(None)
    return bytes(buf).rstrip(b"\r")


def set_winsize(fd, cols, rows):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def connect(port, handshake):
    sock = socket.create_connection((HOST, port), timeout=5)
    sock.sendall((handshake + "\n").encode("ascii"))
    ack = read_line(sock)
    if ack != b"OK":
        sock.close()
        raise RuntimeError("handshake ditolak: " + ack.decode("utf-8", "replace"))
    return sock


def main():
    if len(sys.argv) != 3:
        print("usage: python3 termux_mirror.py <port> <token>", file=sys.stderr)
        return 2
    port = int(sys.argv[1])
    token = sys.argv[2]
    if not (1 <= port <= 65535) or not token:
        print("port/token tidak valid", file=sys.stderr)
        return 2

    cols, rows = 80, 24
    data_sock = connect(port, f"RUSTPE1 {token} {cols} {rows}")
    ctrl_sock = connect(port, f"CTRL {token}")
    print(f"RustPE mirror tersambung (port {port})", file=sys.stderr)

    env = dict(os.environ)
    prefix = env.get("PREFIX", "")
    # Selalu pakai bash Termux bila tersedia; $SHELL bisa menunjuk /system/bin/sh
    # bila script dijalankan di luar sesi terminal Termux.
    shell = os.path.join(prefix, "bin", "bash") if prefix else ""
    if not os.path.isfile(shell):
        shell = env.get("SHELL") or "/system/bin/sh"
    home = env.get("HOME", "/")
    env["TERM"] = env.get("TERM") or "xterm-256color"

    pid, master = pty.fork()
    if pid == 0:
        # Child: tutup socket server sebelum exec agar tidak menggantung koneksi.
        try:
            data_sock.close()
            ctrl_sock.close()
        except OSError:
            pass
        try:
            os.chdir(home)
        except OSError:
            pass
        try:
            os.execvpe(shell, [shell, "--login", "-i"], env)
        except OSError:
            os._exit(127)

    set_winsize(master, cols, rows)

    def control_loop():
        while True:
            line = read_line(ctrl_sock, timeout=None)
            if not line:
                break
            parts = line.decode("ascii", "replace").split()
            if len(parts) == 3 and parts[0] == "RESIZE":
                try:
                    c, r = int(parts[1]), int(parts[2])
                    set_winsize(master, max(1, min(c, 500)), max(1, min(r, 500)))
                    os.kill(pid, signal.SIGWINCH)
                except (ValueError, OSError):
                    pass

    threading.Thread(target=control_loop, daemon=True).start()

    child_done = False
    try:
        while True:
            if not child_done:
                wpid, _ = os.waitpid(pid, os.WNOHANG)
                if wpid == pid:
                    child_done = True
            readable, _, _ = select.select([data_sock, master], [], [], 0.2)
            if data_sock in readable:
                try:
                    chunk = data_sock.recv(MAX_READ)
                except OSError:
                    break
                if not chunk:
                    break
                view = memoryview(chunk)
                while view:
                    try:
                        n = os.write(master, view)
                    except OSError:
                        view = None
                        break
                    view = view[n:]
            if master in readable:
                try:
                    chunk = os.read(master, MAX_READ)
                except OSError:
                    break
                if not chunk:
                    break
                try:
                    data_sock.sendall(chunk)
                except OSError:
                    break
            if child_done and master not in readable:
                break
    except KeyboardInterrupt:
        pass
    finally:
        try:
            data_sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        data_sock.close()
        ctrl_sock.close()
        try:
            os.close(master)
        except OSError:
            pass
        if not child_done:
            try:
                os.kill(pid, signal.SIGHUP)
            except OSError:
                pass
        print("RustPE mirror terputus", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
