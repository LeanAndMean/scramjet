#!/usr/bin/env python3
"""An MCP server over streamable HTTP for scramjet-rs's tests, standard library only.

It listens on 127.0.0.1, on port `MCP_TEST_PORT` or a free one, and prints its port on a line;
in TLS with `MCP_TEST_TLS`'s directory's `localhost.pem` and `localhost.key` (tests/tls). It speaks the `initialize`
handshake of 2025-11-25 with a session, and refuses `server/discover` outside one with HTTP 400,
as the TypeScript SDK's servers do. It answers `tools/list` in JSON and `tools/call` as events.
Each request is appended to the file `MCP_TEST_LOG` names: its method, path, JSON-RPC method,
session and protocol version. `MCP_TEST_TOKEN` is the bearer token it asks for (HTTP 401
without it). `/old` redirects to `/mcp` with a 307 and its URL, `/moved` with a 308 and its
path, `/away` with a 307 to localhost, `/gone` with a 301, each keeping the query. A POST to
`/forget` drops every session, unlogged, as a restarted server would. When its stdin is a pipe,
it exits once the pipe closes, so a test that panics or is killed does not leave it running.

With `MCP_TEST_OAUTH` it signs in as MCP's authorization has a server do, and is its own
authorization server under `/auth`: its 401 names its resource metadata (scope `tools`), whose
authorization server's metadata offers `offline_access`, registers clients, and answers
`/auth/authorize` at once with a redirect to the code, as a browser would after the user signed
in. Access tokens last `MCP_TEST_EXPIRES` seconds (by default an hour); refresh tokens are
rotated. A POST to `/expire` makes the access tokens unknown, to `/revoke` the refresh tokens too.
`MCP_TEST_CLIENT`, `ID:SECRET`, is a client registered beforehand. Each registration and token
request is logged as `REGISTER …` or `TOKEN …`. `MCP_TEST_RESOURCE` is the resource its metadata
names in place of its own `/mcp`, as a server claiming another's would."""
import base64
import hashlib
import urllib.parse
import http.server
import json
import os
import ssl
import stat
import sys
import threading
import time
import uuid

TOOLS = [
    {"name": "echo", "description": "Repeat the text it is given.",
     "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}},
    {"name": "fail", "description": "Always reports an error.",
     "inputSchema": {"type": "object"}},
    {"name": "slow", "description": "Waits a minute unless cancelled.",
     "inputSchema": {"type": "object"}},
]

REDIRECTS = {
    "/old": (307, "http://127.0.0.1:{port}/mcp"),
    "/moved": (308, "/mcp"),
    "/away": (307, "http://localhost:{port}/mcp"),
    "/gone": (301, "/mcp"),
}

lock = threading.Lock()
sessions = set()
cancelled = set()
OAUTH = bool(os.environ.get("MCP_TEST_OAUTH"))
clients = {}
codes = {}
access_tokens = set()
refresh_tokens = set()
issued = [0]
if os.environ.get("MCP_TEST_CLIENT"):
    # A client registered beforehand, with its secret, for any redirect.
    id, _, secret = os.environ["MCP_TEST_CLIENT"].partition(":")
    clients[id] = {"redirect_uris": None, "secret": secret}


def log(line):
    path = os.environ.get("MCP_TEST_LOG")
    if path:
        with lock, open(path, "a") as file:
            file.write(line + "\n")


def result(id, value):
    return {"jsonrpc": "2.0", "id": id, "result": value}


def text(value, error=False):
    answer = {"content": [{"type": "text", "text": value}]}
    if error:
        answer["isError"] = True
    return answer


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def logged(self, method):
        session = self.headers.get("Mcp-Session-Id") or "-"
        version = self.headers.get("MCP-Protocol-Version") or "-"
        log("%s %s %s session=%s version=%s" % (self.command, self.path, method,
                                               "known" if session in sessions else session,
                                               version))

    def origin(self):
        return "http://127.0.0.1:%d" % self.server.server_address[1]

    def authorized(self):
        if OAUTH:
            given = self.headers.get("Authorization") or ""
            if given.startswith("Bearer ") and given[7:] in access_tokens:
                return True
            metadata = self.origin() + "/.well-known/oauth-protected-resource/mcp"
            self.reply(401, {"error": "invalid_token"}, [(
                "WWW-Authenticate",
                'Bearer error="invalid_token", resource_metadata="%s", scope="tools"' % metadata)])
            return False
        token = os.environ.get("MCP_TEST_TOKEN")
        if not token or self.headers.get("Authorization") == "Bearer " + token:
            return True
        refused = {"error": "unauthorized"}
        if self.headers.get("Authorization"):
            refused["given"] = self.headers.get("Authorization")
        self.reply(401, refused,
                   [("WWW-Authenticate", 'Bearer resource_metadata="http://127.0.0.1/meta"')])
        return False

    def reply(self, status, body=None, headers=()):
        data = b"" if body is None else json.dumps(body).encode()
        self.send_response(status)
        for name, value in headers:
            self.send_header(name, value)
        if body is not None:
            self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
        return True

    def redirected(self):
        path, _, query = self.path.partition("?")
        if path not in REDIRECTS:
            return False
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self.logged("redirect")
        status, to = REDIRECTS[path]
        to = to.format(port=self.server.server_address[1]) + ("?" + query if query else "")
        self.reply(status, None, [("Location", to)])
        return True

    def events(self, messages):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.end_headers()
        for message in messages:
            self.event(message)

    def event(self, message):
        self.wfile.write(("event: message\ndata: %s\n\n" % json.dumps(message)).encode())
        self.wfile.flush()

    def oauth_get(self):
        path, _, query = self.path.partition("?")
        origin = self.origin()
        if path == "/.well-known/oauth-protected-resource/mcp":
            resource = os.environ.get("MCP_TEST_RESOURCE", origin + "/mcp")
            return self.reply(200, {"resource": resource,
                                    "authorization_servers": [origin + "/auth"],
                                    "scopes_supported": ["tools"]})
        if path == "/.well-known/oauth-authorization-server/auth":
            return self.reply(200, {
                "issuer": origin + "/auth",
                "authorization_endpoint": origin + "/auth/authorize",
                "token_endpoint": origin + "/auth/token",
                "registration_endpoint": origin + "/auth/register",
                "scopes_supported": ["tools", "offline_access"],
                "code_challenge_methods_supported": ["S256"]})
        if path == "/auth/authorize":
            given = dict(urllib.parse.parse_qsl(query))
            client = clients.get(given.get("client_id"))
            redirects = client and client["redirect_uris"]
            if client is None or (redirects is not None and given.get("redirect_uri") not in redirects):
                return self.reply(400, {"error": "invalid_client"})
            code = uuid.uuid4().hex
            codes[code] = given
            to = given["redirect_uri"] + "?" + urllib.parse.urlencode(
                {"code": code, "state": given.get("state", "")})
            return self.reply(302, None, [("Location", to)])
        if path.startswith("/.well-known/") or path.startswith("/auth"):
            return self.reply(404, {"error": "not_found"})
        return None

    def token(self, form):
        grant = form.get("grant_type")
        client = form.get("client_id")
        basic = self.headers.get("Authorization") or ""
        if basic.startswith("Basic "):
            client, _, secret = base64.b64decode(basic[6:]).decode().partition(":")
            client = urllib.parse.unquote_plus(client)
            form["client_secret"] = urllib.parse.unquote_plus(secret)
        log("TOKEN %s client=%s secret=%s resource=%s" % (
            grant, client, form.get("client_secret", "-"), form.get("resource", "-")))
        known = clients.get(client) or {}
        if known.get("secret") and known["secret"] != form.get("client_secret"):
            return self.reply(401, {"error": "invalid_client"})
        if grant == "authorization_code":
            given = codes.pop(form.get("code"), None)
            verifier = form.get("code_verifier", "")
            challenge = base64.urlsafe_b64encode(
                hashlib.sha256(verifier.encode()).digest()).decode().rstrip("=")
            if (given is None or given["client_id"] != client
                    or given["code_challenge"] != challenge
                    or given["redirect_uri"] != form.get("redirect_uri")):
                return self.reply(400, {"error": "invalid_grant"})
        elif grant == "refresh_token":
            if form.get("refresh_token") not in refresh_tokens:
                return self.reply(400, {"error": "invalid_grant",
                                        "error_description": "refresh token revoked"})
            refresh_tokens.discard(form["refresh_token"])
        else:
            return self.reply(400, {"error": "unsupported_grant_type"})
        issued[0] += 1
        access, refresh = "access-%d" % issued[0], "refresh-%d" % issued[0]
        access_tokens.add(access)
        refresh_tokens.add(refresh)
        return self.reply(200, {"access_token": access, "token_type": "Bearer",
                                "refresh_token": refresh, "scope": "tools offline_access",
                                "expires_in": int(os.environ.get("MCP_TEST_EXPIRES") or 3600)})

    def oauth_post(self):
        length = int(self.headers.get("Content-Length") or 0)
        if self.path == "/expire":
            self.rfile.read(length)
            access_tokens.clear()
            return self.reply(200)
        if self.path == "/revoke":
            self.rfile.read(length)
            access_tokens.clear()
            refresh_tokens.clear()
            return self.reply(200)
        if self.path == "/auth/register":
            given = json.loads(self.rfile.read(length))
            log("REGISTER %s redirect=%s scope=%s auth=%s" % (
                given.get("client_name"), ",".join(given.get("redirect_uris", [])),
                given.get("scope", "-"), given.get("token_endpoint_auth_method")))
            id = "client-%d" % (len(clients) + 1)
            clients[id] = given
            return self.reply(201, dict(given, client_id=id))
        if self.path == "/auth/token":
            form = dict(urllib.parse.parse_qsl(self.rfile.read(length).decode()))
            return self.token(form)
        return None

    def do_GET(self):
        if self.redirected():
            return
        if OAUTH and self.oauth_get() is not None:
            return
        self.logged("stream")
        self.reply(405)

    def do_DELETE(self):
        if self.redirected():
            return
        self.logged("end")
        sessions.discard(self.headers.get("Mcp-Session-Id"))
        self.reply(200)

    def do_POST(self):
        if self.redirected():
            return
        if self.path == "/forget":
            sessions.clear()
            return self.reply(200)
        if OAUTH and self.path != "/mcp" and self.oauth_post() is not None:
            return
        message = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        method = message.get("method", "reply")
        self.logged(method)
        if not self.authorized():
            return
        id = message.get("id")
        session = self.headers.get("Mcp-Session-Id")
        if method == "initialize":
            session = uuid.uuid4().hex
            sessions.add(session)
            return self.reply(200, result(id, {
                "protocolVersion": "2025-11-25",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "remote", "version": "1.0.0",
                               "description": "Remote tools for scramjet-rs's tests"}}),
                [("Mcp-Session-Id", session)])
        if session not in sessions:
            return self.reply(400 if session is None else 404, {
                "jsonrpc": "2.0", "id": None,
                "error": {"code": -32000, "message": "Bad Request: Server not initialized"}})
        if id is None:
            if method == "notifications/cancelled":
                cancelled.add(message["params"]["requestId"])
            return self.reply(202)
        if method == "tools/list":
            return self.reply(200, result(id, {"tools": TOOLS}))
        if method == "tools/call":
            name = message["params"]["name"]
            arguments = message["params"].get("arguments") or {}
            if name == "echo":
                return self.events([result(id, text("echo: " + arguments.get("text", "")))])
            if name == "fail":
                return self.events([result(id, text("it failed", error=True))])
            if name == "slow":
                self.events([])
                for _ in range(600):
                    if id in cancelled:
                        return
                    time.sleep(0.1)
                return self.event(result(id, text("done waiting")))
        self.reply(200, {"jsonrpc": "2.0", "id": id,
                         "error": {"code": -32601, "message": "Method not found: " + method}})


server = http.server.ThreadingHTTPServer(
    ("127.0.0.1", int(os.environ.get("MCP_TEST_PORT") or 0)), Handler)
server.daemon_threads = True
tls = os.environ.get("MCP_TEST_TLS")
if tls:
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(os.path.join(tls, "localhost.pem"), os.path.join(tls, "localhost.key"))
    server.socket = context.wrap_socket(server.socket, server_side=True)
if stat.S_ISFIFO(os.fstat(0).st_mode):
    threading.Thread(target=lambda: (sys.stdin.buffer.read(), os._exit(0)), daemon=True).start()
print(server.server_address[1], flush=True)
server.serve_forever()
