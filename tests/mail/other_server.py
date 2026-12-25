"""The mail server of somebody else: keeps what it gets and shows it on port 8080.
It refuses mail for `gone@`."""

import http.server
import json
import socketserver
import threading

received = []


class Smtp(socketserver.StreamRequestHandler):
    def answer(self, line):
        self.wfile.write(f"{line}\r\n".encode())

    def handle(self):
        self.answer("220 other.test ESMTP")
        sender, recipients = "", []
        while line := self.rfile.readline():
            line = line.decode().strip()
            command = line.upper()
            if command.startswith("MAIL FROM:"):
                sender, recipients = address(line), []
                self.answer("250 ok")
            elif command.startswith("RCPT TO:"):
                if address(line).startswith("gone@"):
                    self.answer("550 5.1.1 nobody here has this address")
                else:
                    recipients.append(address(line))
                    self.answer("250 ok")
            elif command == "DATA":
                self.answer("354 go on")
                data = b""
                while (part := self.rfile.readline()) not in (b".\r\n", b""):
                    data += part[1:] if part.startswith(b"..") else part
                received.append(
                    {"sender": sender, "recipients": recipients, "data": data.decode("latin1")}
                )
                self.answer("250 kept")
            elif command == "QUIT":
                self.answer("221 bye")
                return
            else:
                self.answer("250 other.test")


def address(line):
    return line.partition("<")[2].partition(">")[0]


class Web(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(json.dumps(received).encode())

    def log_message(self, *_):
        pass


web = http.server.ThreadingHTTPServer(("", 8080), Web)
threading.Thread(target=web.serve_forever, daemon=True).start()
socketserver.ThreadingTCPServer.allow_reuse_address = True
socketserver.ThreadingTCPServer(("", 25), Smtp).serve_forever()
