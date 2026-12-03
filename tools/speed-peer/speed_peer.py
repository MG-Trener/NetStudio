#!/usr/bin/env python3
"""NetStudio NST1 one-shot benchmark peer; Python 3.9+, standard library only."""
import argparse
import ipaddress
import socket
import struct
import sys
import time
import uuid

MIB = 1024 * 1024
VOLUMES = (8 * MIB, 32 * MIB, 128 * MIB)
HEADER = struct.Struct("!4s16sBQ")
RECEIPT = struct.Struct("!QQ")
CHUNK = 64 * 1024
LAN = tuple(ipaddress.IPv4Network(net) for net in (
    "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "127.0.0.0/8"
))


class ProtocolError(Exception):
    """A peer request or reply violates NST1."""


def lan_ip(value):
    try:
        address = ipaddress.IPv4Address(value)
    except ipaddress.AddressValueError as exc:
        raise argparse.ArgumentTypeError("Use a literal IPv4 address.") from exc
    if not any(address in network for network in LAN):
        raise argparse.ArgumentTypeError("Only RFC1918 or loopback IPv4 is allowed.")
    return address


def port_number(value):
    try:
        port = int(value)
    except ValueError as exc:
        raise argparse.ArgumentTypeError("Use a numeric TCP port.") from exc
    if not 1024 <= port <= 65535:
        raise argparse.ArgumentTypeError("Port must be 1024–65535.")
    return port


def remaining(deadline):
    seconds = deadline - time.monotonic()
    if seconds <= 0:
        raise TimeoutError("Absolute session deadline exceeded.")
    return seconds


def read_exact(sock, size, deadline):
    # Callers request at most one bounded chunk, header or receipt.
    if not 0 <= size <= CHUNK:
        raise ProtocolError("Invalid read size.")
    data = bytearray(size)
    view = memoryview(data)
    done = 0
    while done < size:
        sock.settimeout(remaining(deadline))
        count = sock.recv_into(view[done:])
        if count == 0:
            raise ProtocolError("Peer disconnected before completion.")
        done += count
    return data


def write_exact(sock, data, deadline):
    view = memoryview(data)
    while view:
        sock.settimeout(remaining(deadline))
        count = sock.send(view)
        if count == 0:
            raise ProtocolError("Peer disconnected before completion.")
        view = view[count:]


def parse_header(data, code):
    if len(data) != HEADER.size:
        raise ProtocolError("Incomplete header.")
    magic, candidate, direction, size = HEADER.unpack(data)
    if magic != b"NST1" or candidate != code.bytes:
        raise ProtocolError("Incorrect protocol or one-time code.")
    if direction not in (0, 1) or size not in VOLUMES:
        raise ProtocolError("Unsupported direction or volume.")
    return direction, size


def parse_receipt(data, expected):
    if len(data) != RECEIPT.size:
        raise ProtocolError("Incomplete receipt.")
    size, micros = RECEIPT.unpack(data)
    if size != expected or not 1 <= micros <= 60_000_000:
        raise ProtocolError("Invalid completion receipt.")
    return micros


def chunk_delay(size, rate_mbps):
    return size * 8 / (rate_mbps * 1_000_000) if rate_mbps else 0.0


def exchange(sock, direction, size, deadline, rate_mbps=100):
    """Direction is relative to the Windows client: 0 upload, 1 download."""
    if direction not in (0, 1) or size not in VOLUMES:
        raise ProtocolError("Unsupported direction or volume.")
    if direction == 0:
        start = time.monotonic_ns()
        done = 0
        while done < size:
            count = min(CHUNK, size - done)
            read_exact(sock, count, deadline)
            done += count
        micros = max(1, (time.monotonic_ns() - start) // 1000)
        if micros > 60_000_000:
            raise ProtocolError("Invalid receiver time.")
        write_exact(sock, RECEIPT.pack(done, micros), deadline)
        return micros
    payload = bytes(CHUNK)
    done = 0
    while done < size:
        count = min(CHUNK, size - done)
        delay = chunk_delay(count, rate_mbps)
        if delay:
            if delay >= remaining(deadline):
                raise TimeoutError("Absolute session deadline exceeded.")
            time.sleep(delay)
        write_exact(sock, memoryview(payload)[:count], deadline)
        done += count
    return parse_receipt(read_exact(sock, RECEIPT.size, deadline), size)


def serve(bind, peer, port, rate_mbps=100):
    if bind.is_loopback != peer.is_loopback:
        raise ProtocolError("Bind and peer must both be loopback or both LAN.")
    code = uuid.uuid4()
    deadline = time.monotonic() + 60
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        # Exact selected interface; never bind to 0.0.0.0, never change firewall.
        listener.bind((str(bind), port))
        listener.listen(1)
        print("NetStudio NST1 — one connection, 60-second total deadline", flush=True)
        print("Server: {}:{}".format(bind, port), flush=True)
        print("Allowed peer: {}".format(peer), flush=True)
        print("Local send limit: {}".format(str(rate_mbps) + " Mbps" if rate_mbps else "unlimited"), flush=True)
        print("One-time code: {}".format(code), flush=True)
        listener.settimeout(remaining(deadline))
        conn, address = listener.accept()
        # The first attempt consumes this listener, including invalid attempts.
        listener.close()
        with conn:
            if address[0] != str(peer):
                raise ProtocolError("Unexpected client IP.")
            header_deadline = min(deadline, time.monotonic() + 5)
            direction, size = parse_header(
                read_exact(conn, HEADER.size, header_deadline), code
            )
            write_exact(conn, b"OK", header_deadline)
            micros = exchange(conn, direction, size, deadline, rate_mbps)
            print("{}: {} MiB; {:.2f} Mbps; receiver {} us".format(
                "Upload" if direction == 0 else "Download",
                size // MIB, size * 8 / micros, micros
            ), flush=True)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bind", type=lan_ip, default=lan_ip("127.0.0.1"),
                        help="Exact local IPv4 address (default: loopback)")
    parser.add_argument("--peer", type=lan_ip, default=lan_ip("127.0.0.1"),
                        help="Exact allowed client IPv4 address")
    parser.add_argument("--port", type=port_number, default=55201)
    parser.add_argument("--rate-mbps", type=int, choices=(0, 50, 100, 250, 500), default=100,
                        help="Local send pacing; 0 disables pacing (lab only)")
    parser.add_argument("--authorize", action="store_true",
                        help="Confirm the selected test endpoint and load")
    args = parser.parse_args(argv)
    if not args.authorize:
        parser.error("Explicit --authorize is required.")
    if args.bind.is_loopback != args.peer.is_loopback:
        parser.error("Bind and peer must both be loopback or both LAN.")
    try:
        serve(args.bind, args.peer, args.port, args.rate_mbps)
    except KeyboardInterrupt:
        print("Cancelled; listener and connection closed.", file=sys.stderr)
        return 130
    except TimeoutError:
        print("Test timed out; listener and connection closed.", file=sys.stderr)
        return 1
    except ProtocolError as exc:
        print("Test rejected: {}".format(exc), file=sys.stderr)
        return 1
    except OSError:
        # Do not dump request bytes or exception details.
        print("Socket error; check local IP, port, connectivity and policy.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
