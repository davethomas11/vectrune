"""Exercise manual static exports and Rune-hosted StaticMesh invitations."""

from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import socket
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from time import monotonic, sleep
from urllib.error import HTTPError
from urllib.request import Request, urlopen
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import expect, sync_playwright


ROOT = Path(__file__).resolve().parents[2]
BINARY = Path(os.environ.get(
    "VECTRUNE_BINARY",
    ROOT / "target/debug" / ("vectrune.exe" if os.name == "nt" else "vectrune"),
)).resolve()
TEST_HOST = os.environ.get("STATICMESH_TEST_HOST", "127.0.0.1")


def export(example):
    return subprocess.check_output(
        [str(BINARY), f"examples/rune-web/{example}.rune", "-o", "html"],
        cwd=ROOT,
        text=True,
    )


def exchange(base, handshake=False, exported_html=None, invite_origin=None):
    with sync_playwright() as playwright:
        # Use installed Chrome and direct loopback ICE candidates for this offline test.
        browser = playwright.chromium.launch(
            channel=os.environ.get("STATICMESH_BROWSER_CHANNEL", "chrome"),
            args=["--disable-features=WebRtcHideLocalIpsWithMdns", "--allow-loopback-in-peer-connection"],
        )
        host = browser.new_context().new_page()
        guest = browser.new_context(viewport={"width": 390, "height": 844}).new_page()
        invite_base = base
        if invite_origin:
            # Exercise different browser origins over the same test server.
            invite_base = invite_origin + urlsplit(base).path
            destination = base.rstrip("/")

            def relay(route):
                response = route.fetch(url=destination + route.request.url[len(invite_origin):])
                route.fulfill(response=response)

            guest.route(invite_origin + "/**", relay)
        errors = []
        requests = []
        for page in (host, guest):
            if handshake:
                page.add_init_script("""(() => {
                    window.meshTestChannels = [];
                    window.RTCPeerConnection = class extends RTCPeerConnection {
                        constructor(config) {
                            super(config);
                            this.addEventListener('datachannel', event => meshTestChannels.push(event.channel));
                        }
                        createDataChannel(label, options) {
                            const channel = super.createDataChannel(label, options);
                            meshTestChannels.push(channel);
                            return channel;
                        }
                    };
                })()""")
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("request", lambda request: requests.append((request.method, urlsplit(request.url).path)))

        host_base = base.replace("127.0.0.1", "localhost", 1) if invite_origin else base
        host.goto(host_base + "?lang=en#instructions")
        host.get_by_role("button", name="Create invitation").click()
        invite = host.get_by_label("Invitation link").input_value(timeout=35_000)
        assert urlsplit(invite).query == "lang=en"
        assert urlsplit(invite).netloc == urlsplit(invite_base).netloc
        guest.goto(invite)
        assert guest.url == invite_base + "?lang=en#instructions"
        assert guest.evaluate("document.documentElement.scrollWidth") == 390
        guest.get_by_role("button", name="Join invitation").click()
        if handshake:
            assert re.fullmatch(r"staticmesh=[a-f0-9]{64}&anchor=%23instructions", urlsplit(invite).fragment)
            expect(host.get_by_role("button", name="Accept response")).to_have_count(0)
        else:
            answer = guest.get_by_label("Response to send back").input_value(timeout=35_000)
            response = host.get_by_label("Response link")
            response.fill(invite)
            host.get_by_role("button", name="Accept response").click()
            expect(host.get_by_role("alert")).to_contain_text("Paste the response link")
            response.fill(answer)
            host.get_by_role("button", name="Accept response").click()
        for page in (host, guest):
            expect(page.get_by_role("status")).to_have_text("Connected", timeout=15_000)

        def send(sender, recipient, message):
            sender.get_by_label("Message", exact=True).fill(message)
            sender.get_by_role("button", name="Send", exact=True).click()
            expect(recipient.locator("#received")).to_have_text(f"Peer said: {message}")

        send(host, guest, 'Hello & <world> 🌍')
        send(guest, host, 'Hello back')

        if handshake:
            token = parse_qs(urlsplit(invite).fragment)["staticmesh"][0]
            session = f"/_staticmesh/sessions/{token}"
            for generation, interrupted_peer in enumerate((guest, host), start=1):
                interrupted_peer.evaluate("meshTestChannels.at(-1).close()")
                for page in (host, guest):
                    expect(page.get_by_role("status")).to_have_text("Reconnecting…", timeout=15_000)
                for page in (host, guest):
                    expect(page.get_by_role("status")).to_have_text("Connected", timeout=20_000)
                with urlopen(base.rstrip("/") + session + "/recovery", timeout=2) as recovery:
                    assert json.load(recovery)["generation"] == generation
                send(host, guest, f"Host recovered {generation}")
                send(guest, host, f"Guest recovered {generation}")

        host.get_by_role("button", name="Close connection").click()
        expect(host.get_by_role("status")).to_have_text("Disconnected")
        if handshake:
            guest.get_by_role("button", name="Close connection").click()
        expect(guest.get_by_role("status")).to_have_text("Disconnected", timeout=15_000)
        assert not errors, errors
        if handshake:
            assert set(requests) == {
                ("GET", "/"), ("PUT", session), ("GET", session),
                ("GET", session + "/answer"), ("PUT", session + "/answer"),
                ("GET", session + "/recovery"), ("PUT", session + "/recovery"),
            }, requests
        else:
            assert set(requests) == {("GET", "/index.html")}, requests

        if invite_origin:
            wildcard_page = browser.new_page()
            wildcard_page.goto(base.replace("127.0.0.1", "0.0.0.0", 1) + "?lang=en#instructions")
            wildcard_page.get_by_role("button", name="Create invitation").click()
            wildcard_invite = wildcard_page.get_by_label("Invitation link").input_value(timeout=35_000)
            assert wildcard_invite.startswith(invite_base + "?lang=en#staticmesh=")
            wildcard_page.evaluate("""() => {
                const original = document.execCommand.bind(document);
                document.execCommand = (command) => {
                    const field = document.activeElement;
                    if (command === 'copy' && original(command)) {
                        window.copiedInvite = field.value.slice(field.selectionStart, field.selectionEnd);
                    }
                };
            }""")
            wildcard_page.get_by_role("button", name="Copy link").click()
            assert wildcard_page.evaluate("window.copiedInvite") == wildcard_invite
            wildcard_page.get_by_role("button", name="Close connection").click()
            wildcard_page.close()

        if exported_html:
            # Serve the export at an insecure LAN-style origin without relying on a LAN interface.
            lan_page = browser.new_page()
            lan_origin = "http://192.0.2.42:8000"
            lan_page.route(lan_origin + "/**", lambda route: route.fulfill(
                content_type="text/html", body=exported_html,
            ))
            lan_page.goto(lan_origin)
            assert lan_page.evaluate("window.isSecureContext") is False
            lan_page.get_by_role("button", name="Create invitation").click()
            lan_invite = lan_page.get_by_label("Invitation link").input_value(timeout=35_000)
            assert lan_invite.startswith(lan_origin + "/#mesh=")
        browser.close()


def static_export():
    html = export("staticmesh")
    assert "StaticMesh license:" in html
    assert "StaticMesh license:" not in export("location")
    with TemporaryDirectory() as directory:
        Path(directory, "index.html").write_text(html, encoding="utf-8")
        handler = partial(SimpleHTTPRequestHandler, directory=directory)
        with ThreadingHTTPServer((TEST_HOST, 0), handler) as server:
            thread = Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                exchange(f"http://{TEST_HOST}:{server.server_port}/index.html", exported_html=html)
            finally:
                server.shutdown()
                thread.join()


def check_signaling(base):
    session = base + "_staticmesh/sessions/" + "a" * 64
    offer = b'{"version":1,"offer":{"type":"offer","sdp":"test offer"}}'
    answer = b'{"version":1,"answer":{"type":"answer","sdp":"test answer"}}'

    def status(url, expected, data=None):
        request = Request(url, data=data, method="PUT" if data is not None else "GET",
                          headers={"Content-Type": "application/json"})
        try:
            response = urlopen(request, timeout=2)
        except HTTPError as error:
            response = error
        with response:
            assert response.code == expected, (response.code, expected)
            assert response.headers["Cache-Control"] == "no-store"
            if response.code == 200:
                return json.load(response)

    status(session, 404)
    status(session, 400, answer)
    status(session, 413, b" " * (128 * 1024 + 1))
    status(session, 201, offer)
    status(session, 409, offer)
    recovery = session + "/recovery"
    status(recovery, 409)
    status(session + "/answer", 204)
    status(session + "/answer", 201, answer)
    status(session + "/answer", 409, answer)

    def recovery_signal(action, generation, identifier, **description):
        return json.dumps(dict(version=1, action=action, generation=generation,
                               id=identifier, **description)).encode()

    assert status(recovery, 200) == {
        "version": 1, "generation": 0, "id": None, "request": None, "offer": None, "answer": None,
    }
    request_id = "b" * 64
    attempt_id = "c" * 64
    request = recovery_signal("request", 0, request_id)
    renewed_offer = recovery_signal("offer", 1, attempt_id, offer=json.loads(offer)["offer"])
    renewed_answer = recovery_signal("answer", 1, attempt_id, answer=json.loads(answer)["answer"])
    status(recovery, 201, request)
    assert status(recovery, 200)["request"] == request_id
    status(recovery, 409, renewed_answer)
    status(recovery, 201, renewed_offer)
    status(recovery, 201, renewed_offer)
    status(recovery, 201, request)
    assert status(recovery, 200)["request"] is None
    status(recovery, 201, renewed_answer)
    status(recovery, 201, renewed_answer)
    status(recovery, 409, renewed_answer.replace(b"test answer", b"other answer"))
    assert status(recovery, 200)["answer"]["sdp"] == "test answer"


def served_handshake():
    with socket.socket() as probe:
        probe.bind((TEST_HOST, 0))
        port = probe.getsockname()[1]
    lan_ip = "192.0.2.42"
    lan_args = ["--bind", "0.0.0.0", f"--lan-invites={lan_ip}"] if TEST_HOST == "127.0.0.1" else ["--bind", TEST_HOST]
    with TemporaryDirectory() as logs, Path(logs, "server.log").open("w+") as log, subprocess.Popen(
        [str(BINARY), "examples/rune-web/staticmesh_handshake.rune", "--port", str(port), *lan_args],
        cwd=ROOT, stdout=log, stderr=log,
    ) as process:
        base = f"http://{TEST_HOST}:{port}/"
        invite_origin = f"http://{lan_ip}:{port}" if TEST_HOST == "127.0.0.1" else None
        try:
            deadline = monotonic() + 10
            while True:
                try:
                    with urlopen(base, timeout=1) as response:
                        assert b"StaticMesh short invitations" in response.read()
                    break
                except OSError:
                    if process.poll() is not None or monotonic() >= deadline:
                        raise
                    sleep(0.1)
            check_signaling(base)
            if invite_origin:
                log.seek(0)
                assert f"Vectrune LAN URL: {invite_origin}/" in log.read()
            exchange(base, handshake=True, invite_origin=invite_origin)
        finally:
            process.terminate()
            process.wait(timeout=10)


if __name__ == "__main__":
    static_export()
    served_handshake()
