"""Unix smoke test: python3 tests/confirm_pty.py target/debug/ohmyhack."""
import json
import os
import pty
import re
import select
import subprocess
import sys
import tempfile
import threading
import time
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


def fixture_server(requests, connections):
    class TrackingServer(HTTPServer):
        def get_request(self):
            connection, address = super().get_request()
            connection.settimeout(5)
            connections.append(address)
            return connection, address

    class Fixture(BaseHTTPRequestHandler):
        def do_POST(self):
            requests.append(json.loads(self.rfile.read(int(self.headers['Content-Length']))))
            reply = b'{"choices":[{"message":{"content":"fixture reply"},"finish_reason":"stop"}]}'
            self.send_response(200)
            self.send_header('Content-Length', str(len(reply)))
            self.end_headers()
            self.wfile.write(reply)

        def log_message(self, *args):
            pass

    return TrackingServer(('127.0.0.1', 0), Fixture)


def check(binary, answer):
    requests = []
    connections = []

    with tempfile.TemporaryDirectory() as directory, fixture_server(requests, connections) as server:
        root = Path(directory)
        config = root / 'config.toml'
        config.write_text(f'''[security]
allow_provider_requests = true
[providers.fixture]
kind = "openai_compatible"
base_url = "http://127.0.0.1:{server.server_port}/v1"
default_model = "fixture"
''')
        source = root / 'sample.rs'
        source.write_text('before approval')
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        master, slave = pty.openpty()
        try:
            with subprocess.Popen(
                [binary, '--config', str(config), '--workspace', str(root), 'run', '--live',
                 '--provider', 'fixture', '--file', 'sample.rs', 'Review this'],
                stdin=slave, stderr=slave, stdout=subprocess.PIPE, text=True,
            ) as process:
                try:
                    output = bytearray()
                    deadline = time.monotonic() + 10
                    while b'Type yes:' not in output:
                        remaining = deadline - time.monotonic()
                        assert remaining > 0 and select.select([master], [], [], remaining)[0], output
                        output.extend(os.read(master, 8192))
                    prompt = next(json.loads(line)['prompt'] for line in output.splitlines()
                                  if line.startswith(b'{'))
                    assert f'Endpoint: http://127.0.0.1:{server.server_port}/v1/chat/completions'.encode() in output
                    assert 'before approval' in prompt
                    assert not connections and not requests
                    source.write_text('after approval')
                    os.write(master, b'\x04' if answer is None else answer + b'\n')
                    stdout, _ = process.communicate(timeout=10)
                    assert process.returncode == 0, (output, stdout)
                    if answer == b'yes':
                        assert len(requests) == 1
                        assert requests[0]['messages'] == [{'role': 'user', 'content': prompt}]
                        assert 'fixture reply' in stdout
                    else:
                        assert not connections and not requests
                finally:
                    if process.poll() is None:
                        process.kill()
        finally:
            os.close(master)
            os.close(slave)
            server.shutdown()
            worker.join()


def check_workflow(binary, answer):
    requests = []
    connections = []

    with tempfile.TemporaryDirectory() as directory, fixture_server(requests, connections) as server:
        root = Path(directory)
        config = root / 'config.toml'
        config.write_text(f'''[general]
default_provider = "fixture"
[security]
allow_provider_requests = true
[providers.fixture]
kind = "openai_compatible"
base_url = "http://127.0.0.1:{server.server_port}/v1"
default_model = "fixture"
''')
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        master, slave = pty.openpty()
        try:
            with subprocess.Popen(
                [binary, '--config', str(config), '--workspace', str(root), 'workflow', 'run',
                 'pentest', '--objective', 'Assess the staging app', '--confirm'],
                stdin=slave, stderr=slave, stdout=subprocess.PIPE, text=True,
            ) as process:
                try:
                    output = bytearray()
                    deadline = time.monotonic() + 10
                    while b'Type yes:' not in output:
                        remaining = deadline - time.monotonic()
                        assert remaining > 0 and select.select([master], [], [], remaining)[0], output
                        output.extend(os.read(master, 8192))
                    prompt = next(json.loads(line)['prompt'] for line in output.splitlines()
                                  if line.startswith(b'{'))
                    assert f'Endpoint: http://127.0.0.1:{server.server_port}/v1/chat/completions'.encode() in output
                    assert 'Assess the staging app' in prompt
                    assert 'Authorized penetration test' in prompt
                    assert not connections and not requests
                    os.write(master, b'\x04' if answer is None else answer + b'\n')
                    stdout, _ = process.communicate(timeout=10)
                    assert process.returncode == 0, (output, stdout)
                    if answer == b'yes':
                        assert len(requests) == 1
                        assert requests[0]['messages'] == [{'role': 'user', 'content': prompt}]
                        assert 'fixture reply' in stdout
                    else:
                        assert not connections and not requests
                finally:
                    if process.poll() is None:
                        process.kill()
        finally:
            os.close(master)
            os.close(slave)
            server.shutdown()
            worker.join()


def cli(binary, config, root, args):
    return subprocess.run(
        [binary, '--config', str(config), '--workspace', str(root)] + args,
        capture_output=True, text=True, timeout=15,
    )


def interactive(binary, config, root, args, answer):
    master, slave = pty.openpty()
    try:
        with subprocess.Popen(
            [binary, '--config', str(config), '--workspace', str(root)] + args,
            stdin=slave, stderr=slave, stdout=subprocess.PIPE, text=True,
        ) as process:
            output = bytearray()
            deadline = time.monotonic() + 10
            while b'Type yes' not in output:
                remaining = deadline - time.monotonic()
                assert remaining > 0 and select.select([master], [], [], remaining)[0], output
                output.extend(os.read(master, 8192))
            os.write(master, answer + b'\n')
            stdout, _ = process.communicate(timeout=10)
            return process.returncode, stdout, output.decode(errors='replace')
    finally:
        os.close(master)
        os.close(slave)


def check_engagement(binary):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        config = root / 'config.toml'
        config.write_text('')
        now = datetime.now(timezone.utc)
        before = (now - timedelta(days=1)).strftime('%Y-%m-%dT%H:%M:%SZ')
        after = (now + timedelta(days=30)).strftime('%Y-%m-%dT%H:%M:%SZ')
        init = cli(binary, config, root, [
            'engagement', 'init', '--id', 'lab-pty', '--name', 'PTY Lab',
            '--authorization-ref', 'LAB-PTY', '--operator', 'operator',
            '--not-before', before, '--not-after', after,
            '--data-handling', 'Lab only.', '--stop-criteria', 'Stop on impact.',
            '--emergency-contact', 'lab@example.com',
            '--target', 'domain:lab.example.com', '--exclude', 'domain:prod.example.com',
            '--allow', 'observe', '--allow', 'validate',
        ])
        assert init.returncode == 0, (init.stdout, init.stderr)

        code, stdout, prompt = interactive(
            binary, config, root, ['engagement', 'accept', 'lab-pty'], b'no')
        assert code == 0, (stdout, prompt)
        shown = json.loads(cli(binary, config, root, ['--json', 'engagement', 'show', 'lab-pty']).stdout)
        assert shown['accepted'] is False

        code, stdout, prompt = interactive(
            binary, config, root, ['engagement', 'accept', 'lab-pty'], b'yes')
        assert code == 0 and 'Engagement accepted' in stdout, (stdout, prompt)
        shown = json.loads(cli(binary, config, root, ['--json', 'engagement', 'show', 'lab-pty']).stdout)
        assert shown['accepted'] is True and shown['acceptance_valid'] is True

        observe = cli(binary, config, root, [
            'engagement', 'check', 'lab-pty', '--kind', 'observe',
            '--target', 'https://lab.example.com',
        ])
        assert observe.returncode == 0 and 'Allowed:' in observe.stdout, observe.stderr

        blocked = cli(binary, config, root, [
            'engagement', 'check', 'lab-pty', '--kind', 'validate',
            '--target', 'https://lab.example.com', '--method', 'GET',
        ])
        assert blocked.returncode == 4 and 'approval is required' in blocked.stderr.lower(), blocked.stderr

        code, stdout, prompt = interactive(binary, config, root, [
            'engagement', 'approve', 'lab-pty', '--kind', 'validate',
            '--target', 'https://lab.example.com', '--method', 'GET',
            '--ttl', '300',
        ], b'yes')
        assert code == 0, (stdout, prompt)
        token = re.search(r'Approval token: ([0-9a-f-]{36})', stdout)
        assert token, stdout

        allowed = cli(binary, config, root, [
            'engagement', 'check', 'lab-pty', '--kind', 'validate',
            '--target', 'https://lab.example.com', '--method', 'GET',
            '--approval', token.group(1),
        ])
        assert allowed.returncode == 0, (allowed.stdout, allowed.stderr)

        replay = cli(binary, config, root, [
            'engagement', 'check', 'lab-pty', '--kind', 'validate',
            '--target', 'https://lab.example.com', '--method', 'GET',
            '--approval', token.group(1),
        ])
        assert replay.returncode == 4 and 'already used' in replay.stderr, replay.stderr

        code, stdout, prompt = interactive(binary, config, root, [
            'engagement', 'approve', 'lab-pty', '--kind', 'validate',
            '--target', 'https://lab.example.com', '--method', 'GET',
            '--ttl', '300',
        ], b'yes')
        assert code == 0, (stdout, prompt)
        revoked = re.search(r'Approval token: ([0-9a-f-]{36})', stdout)
        assert revoked, stdout
        revoke = cli(binary, config, root, [
            'engagement', 'revoke', 'lab-pty', revoked.group(1),
        ])
        assert revoke.returncode == 0 and 'Approval revoked' in revoke.stdout, revoke.stderr
        blocked = cli(binary, config, root, [
            'engagement', 'check', 'lab-pty', '--kind', 'validate',
            '--target', 'https://lab.example.com', '--method', 'GET',
            '--approval', revoked.group(1),
        ])
        assert blocked.returncode == 4 and 'revoked' in blocked.stderr, blocked.stderr

        log = cli(binary, config, root, ['--json', 'engagement', 'log', '--verify'])
        entry = json.loads(log.stdout)
        assert log.returncode == 0 and entry['valid'] is True and entry['entries'] >= 6, log.stdout


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve())
    for response in (b'no', None, b'yes'):
        check(binary, response)
    for response in (b'no', None, b'yes'):
        check_workflow(binary, response)
    check_engagement(binary)
    print('PTY confirmation checks passed')
