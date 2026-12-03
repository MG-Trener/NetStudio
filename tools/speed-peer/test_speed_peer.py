"""Synthetic NST1 fixtures; no external hosts or real network configuration."""
import argparse
import socket
import struct
import threading
import time
import unittest
import uuid

import speed_peer as peer


class ProtocolTests(unittest.TestCase):
    def test_rust_wire_fixture(self):
        code = uuid.UUID("00112233-4455-6677-8899-aabbccddeeff")
        # Shared with Rust fixture: NST1, UUID bytes, direction, big-endian u64.
        wire = bytes.fromhex(
            "4e53543100112233445566778899aabbccddeeff010000000000800000"
        )
        self.assertEqual(peer.HEADER.size, 29)
        self.assertEqual(peer.parse_header(wire, code), (1, 8 * peer.MIB))
        self.assertEqual(peer.HEADER.pack(b"NST1", code.bytes, 1, 8 * peer.MIB), wire)
        with self.assertRaises(peer.ProtocolError):
            peer.parse_header(wire, uuid.uuid4())
        with self.assertRaises(peer.ProtocolError):
            peer.parse_header(peer.HEADER.pack(b"NST1", code.bytes, 2, 8 * peer.MIB), code)
        with self.assertRaises(peer.ProtocolError):
            peer.parse_header(peer.HEADER.pack(b"NST1", code.bytes, 0, 129 * peer.MIB), code)

    def test_pacing(self):
        self.assertAlmostEqual(peer.chunk_delay(65536, 100), 0.00524288)
        self.assertAlmostEqual(peer.chunk_delay(65536, 50), 0.01048576)
        self.assertEqual(peer.chunk_delay(65536, 0), 0)

    def test_validation(self):
        for value in ("0.0.0.0", "8.8.8.8", "224.0.0.1", "169.254.1.1", "::1", "localhost"):
            with self.assertRaises(argparse.ArgumentTypeError):
                peer.lan_ip(value)
        for value in ("127.0.0.1", "10.0.0.1", "172.16.0.1", "192.168.50.3"):
            self.assertEqual(str(peer.lan_ip(value)), value)
        for value in ("0", "1023", "65536"):
            with self.assertRaises(argparse.ArgumentTypeError):
                peer.port_number(value)
        for count, micros in ((0, 1), (8 * peer.MIB, 0), (8 * peer.MIB, 60_000_001)):
            with self.assertRaises(peer.ProtocolError):
                peer.parse_receipt(struct.pack("!QQ", count, micros), 8 * peer.MIB)
        with self.assertRaises(TimeoutError):
            peer.remaining(time.monotonic() - 1)

    def test_both_directions_over_local_socket_pair(self):
        size = 8 * peer.MIB
        for direction in (0, 1):
            with self.subTest(direction=direction):
                left, right = socket.socketpair()
                results = []
                errors = []
                deadline = time.monotonic() + 10
                def server():
                    try:
                        results.append(peer.exchange(left, direction, size, deadline, rate_mbps=0))
                    except Exception as exc:
                        errors.append(exc)
                    finally:
                        left.close()
                worker = threading.Thread(target=server)
                worker.start()
                try:
                    with right:
                        if direction == 0:
                            for _ in range(size // peer.CHUNK):
                                peer.write_exact(right, bytes(peer.CHUNK), deadline)
                            receipt = peer.read_exact(right, peer.RECEIPT.size, deadline)
                            micros = peer.parse_receipt(receipt, size)
                        else:
                            for _ in range(size // peer.CHUNK):
                                self.assertEqual(peer.read_exact(right, peer.CHUNK, deadline), bytes(peer.CHUNK))
                            micros = 123456
                            peer.write_exact(right, peer.RECEIPT.pack(size, micros), deadline)
                finally:
                    worker.join(12)
                self.assertFalse(worker.is_alive())
                self.assertEqual(errors, [])
                self.assertEqual(results, [micros])

    def test_truncated_input(self):
        left, right = socket.socketpair()
        with left, right:
            right.sendall(b"x")
            right.shutdown(socket.SHUT_WR)
            with self.assertRaises(peer.ProtocolError):
                peer.read_exact(left, peer.HEADER.size, time.monotonic() + 1)


if __name__ == "__main__":
    unittest.main()
