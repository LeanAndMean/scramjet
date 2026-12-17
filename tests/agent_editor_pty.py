"""Drives `scramjet` in a pseudo-terminal against closed and scripted endpoints: the session
on the full screen, and the full screen's own features."""
import atexit
import base64
import codecs
import fcntl
import glob
import hashlib
import json
import os
import pty
import re
import select
import shutil
import signal
import socket
import ssl
import stat
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib

BINARY = sys.argv[1]
work = tempfile.mkdtemp(prefix='agent-editor-')
atexit.register(shutil.rmtree, work, True)
project = os.path.join(work, 'project')
os.mkdir(project)
# Bound without listening: connections are refused, and later servers cannot take the port.
probe = socket.socket()
probe.bind(('127.0.0.1', 0))
closed = '127.0.0.1:%d' % probe.getsockname()[1]
# Accepts connections into its backlog and never answers, so a turn stays in progress.
silent = socket.socket()
silent.bind(('127.0.0.1', 0))
silent.listen(8)
hanging = '127.0.0.1:%d' % silent.getsockname()[1]
LEVELS = ['off', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']
# The models each scripted server offers, by its address (`provide`).
catalogs = {}
NOTHING_OFFERED = 'nothing offered'
# More providers, by configuration directory, written as they are after the servers' (`provide`).
more_providers = {}


def model(id, levels=None, provider='test', **fields):
    """A model entry of models.json taking images and, when `levels` are given (as requests name
    them), reasoning at those; at every level when they are empty."""
    entry = {'id': id, 'provider': provider, 'input': ['text', 'image'], **fields}
    if levels is not None:
        sent = lambda level: 'none' if level == 'off' else level
        levels = levels or [sent(level) for level in LEVELS]
        entry['reasoning'] = True
        entry['thinkingLevelMap'] = {level: sent(level) if sent(level) in levels else None for level in LEVELS}
    return entry


def offering(address, models):
    """Records that the server at `address` offers `models`: entries (`model`) or ids, each as a
    model's name suggests: Claude on Messages, the others on Responses, reasoning at every level."""
    catalogs[address] = [model(each, []) if isinstance(each, str) else each for each in models]
    return address


def provide(endpoint, config):
    """Writes the models.json of the configuration directory `config`: the models the server at
    `endpoint` offers, else gpt-6-luna, grouped by provider; none for `NOTHING_OFFERED`."""
    providers = {}
    entries = [] if endpoint == NOTHING_OFFERED else catalogs.get(endpoint) or [model('gpt-6-luna', [])]
    for entry in entries:
        entry = dict(entry)
        claude = entry['id'].startswith('claude-')
        entry.setdefault('api', 'anthropic-messages' if claude else 'openai-responses')
        messages = entry['api'] == 'anthropic-messages'
        entry.setdefault('baseUrl', 'http://%s%s' % (endpoint, '' if messages else '/v1'))
        providers.setdefault(entry.pop('provider'), {'models': []})['models'].append(entry)
    providers.update(more_providers.get(config, {}))
    os.makedirs(os.path.join(config, 'scramjet'), exist_ok=True)
    with open(os.path.join(config, 'scramjet', 'models.json'), 'w') as file:
        json.dump({'providers': providers}, file)


def agent(endpoint, config=None):
    """The agent's command, its models those of the server at `endpoint` (`provide`) in the
    configuration directory `config`, by default the journeys'."""
    provide(endpoint, config or env['XDG_CONFIG_HOME'])
    return [BINARY]


def receive(connection):
    """Reads a whole request, so the answer never races the rest of it (an answer sent while the
    client still writes resets the connection)."""
    data = b''
    while b'\r\n\r\n' not in data:
        chunk = connection.recv(65536)
        if not chunk:
            return data
        data += chunk
    head, _, body = data.partition(b'\r\n\r\n')
    length = re.search(rb'(?i)\r\ncontent-length: *(\d+)', head)
    while length and len(body) < int(length.group(1)):
        chunk = connection.recv(65536)
        if not chunk:
            break
        body += chunk
    return head + b'\r\n\r\n' + body


def serve_call(command):
    """Answers every request with a call to run `command` in bash; returns the address."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    call = {'type': 'function_call', 'id': 'fc_1', 'call_id': 'call_1', 'name': 'bash', 'status': 'completed',
            'arguments': json.dumps({'command': command})}
    events = [
        {'type': 'response.created', 'response': {'id': 'resp_1', 'status': 'in_progress', 'output': []}},
        {'type': 'response.output_item.added', 'output_index': 0,
         'item': dict(call, arguments='', status='in_progress')},
        {'type': 'response.function_call_arguments.delta', 'output_index': 0, 'item_id': 'fc_1',
         'delta': call['arguments']},
        {'type': 'response.function_call_arguments.done', 'output_index': 0, 'item_id': 'fc_1',
         'arguments': call['arguments']},
        {'type': 'response.output_item.done', 'output_index': 0, 'item': call},
        {'type': 'response.completed', 'response': {'id': 'resp_1', 'status': 'completed', 'output': [call]}},
    ]
    stream = b''.join(b'data: %s\n\n' % json.dumps(event).encode() for event in events)

    def answer():
        while True:
            connection, _ = listener.accept()
            receive(connection)
            connection.sendall(b'HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: %d\r\n'
                               b'connection: close\r\n\r\n%s' % (len(stream), stream))
            connection.close()

    threading.Thread(target=answer, daemon=True).start()
    return '127.0.0.1:%d' % listener.getsockname()[1]


def serve_quiet_reasoning():
    """Streams one reasoning summary paragraph, then keeps the response open without more events."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    item = {'type': 'reasoning', 'id': 'rs_1', 'summary': []}
    part = {'type': 'summary_text', 'text': ''}
    text = 'Reading the code first, then the paragraph ends here.'
    where = {'output_index': 0, 'item_id': 'rs_1', 'summary_index': 0}
    events = [
        {'type': 'response.created', 'response': {'id': 'resp_1', 'status': 'in_progress', 'output': []}},
        {'type': 'response.output_item.added', 'output_index': 0, 'item': item},
        dict(where, type='response.reasoning_summary_part.added', part=part),
        dict(where, type='response.reasoning_summary_text.delta', delta=text),
        dict(where, type='response.reasoning_summary_text.done', text=text),
        dict(where, type='response.reasoning_summary_part.done', part=dict(part, text=text)),
    ]
    body = b''.join(b'data: %s\n\n' % json.dumps(event).encode() for event in events)

    def answer():
        while True:
            connection, _ = listener.accept()
            receive(connection)
            connection.sendall(b'HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n'
                               b'transfer-encoding: chunked\r\n\r\n%x\r\n%s\r\n' % (len(body), body))
            threading.Thread(target=lambda c=connection: (time.sleep(30), c.close()), daemon=True).start()

    threading.Thread(target=answer, daemon=True).start()
    return '127.0.0.1:%d' % listener.getsockname()[1]


def serve_thoughts(gates):
    """Answers each request with a reasoning paragraph, then, once its gate in `gates` is set,
    another and a reply."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    texts = ['First thought.', 'Second thought.']
    reasoning = {'type': 'reasoning', 'id': 'rs_1', 'status': 'completed',
                 'summary': [{'type': 'summary_text', 'text': text} for text in texts]}
    message = {'type': 'message', 'id': 'msg_1', 'role': 'assistant', 'status': 'completed',
               'content': [{'type': 'output_text', 'text': 'The reply.', 'annotations': []}]}

    def part(index):
        where = {'output_index': 0, 'item_id': 'rs_1', 'summary_index': index}
        empty = {'type': 'summary_text', 'text': ''}
        text = texts[index]
        return [dict(where, type='response.reasoning_summary_part.added', part=empty),
                dict(where, type='response.reasoning_summary_text.delta', delta=text),
                dict(where, type='response.reasoning_summary_text.done', text=text),
                dict(where, type='response.reasoning_summary_part.done', part=dict(empty, text=text))]

    where = {'output_index': 1, 'item_id': 'msg_1', 'content_index': 0}
    empty = {'type': 'output_text', 'text': '', 'annotations': []}
    first = [
        {'type': 'response.created', 'response': {'id': 'resp_1', 'status': 'in_progress', 'output': []}},
        {'type': 'response.output_item.added', 'output_index': 0,
         'item': dict(reasoning, status='in_progress', summary=[])},
        *part(0),
    ]
    rest = [
        *part(1),
        {'type': 'response.output_item.done', 'output_index': 0, 'item': reasoning},
        {'type': 'response.output_item.added', 'output_index': 1,
         'item': dict(message, status='in_progress', content=[])},
        dict(where, type='response.content_part.added', part=empty),
        dict(where, type='response.output_text.delta', delta='The reply.'),
        dict(where, type='response.output_text.done', text='The reply.'),
        dict(where, type='response.content_part.done', part=dict(empty, text='The reply.')),
        {'type': 'response.output_item.done', 'output_index': 1, 'item': message},
        {'type': 'response.completed',
         'response': {'id': 'resp_1', 'status': 'completed', 'output': [reasoning, message]}},
    ]
    chunks = [b''.join(b'data: %s\n\n' % json.dumps(event).encode() for event in events) for events in (first, rest)]

    def answer():
        for gate in gates:
            connection, _ = listener.accept()
            while receive(connection).startswith(b'GET'):
                connection.sendall(b'HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n')
                connection.close()
                connection, _ = listener.accept()
            connection.sendall(b'HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n'
                               b'transfer-encoding: chunked\r\n\r\n%x\r\n%s\r\n' % (len(chunks[0]), chunks[0]))
            gate.wait(10)
            connection.sendall(b'%x\r\n%s\r\n0\r\n\r\n' % (len(chunks[1]), chunks[1]))
            connection.close()

    threading.Thread(target=answer, daemon=True).start()
    return '127.0.0.1:%d' % listener.getsockname()[1]


def serve_replies(replies, models=(), usage=None, backend=None, heads=None, gate=None):
    """Answers the requests in turn with a message streamed as `deltas` whose final text is `text`
    (and `usage`, when given) from `backend` (`x-served-by`), offering `models` (`offering`); each
    request's head is added to `heads` when given. With `gate`, each stream waits after its deltas
    until it is set."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    streams = []
    for deltas, text in replies:
        item = {'type': 'message', 'id': 'msg_1', 'role': 'assistant', 'status': 'completed',
                'content': [{'type': 'output_text', 'text': text, 'annotations': []}]}
        part = {'type': 'output_text', 'text': '', 'annotations': []}
        where = {'output_index': 0, 'item_id': 'msg_1', 'content_index': 0}
        events = [
            {'type': 'response.created', 'response': {'id': 'resp_1', 'status': 'in_progress', 'output': []}},
            {'type': 'response.output_item.added', 'output_index': 0,
             'item': dict(item, status='in_progress', content=[])},
            dict(where, type='response.content_part.added', part=part),
            *(dict(where, type='response.output_text.delta', delta=delta) for delta in deltas),
            None,
            dict(where, type='response.output_text.done', text=text),
            dict(where, type='response.content_part.done', part=dict(part, text=text)),
            {'type': 'response.output_item.done', 'output_index': 0, 'item': item},
            {'type': 'response.completed', 'response': {'id': 'resp_1', 'status': 'completed', 'output': [item],
                                                        **({'usage': usage} if usage else {})}},
        ]
        cut = events.index(None)
        streams.append([b''.join(b'data: %s\n\n' % json.dumps(event).encode() for event in part)
                        for part in (events[:cut], events[cut + 1:])])

    served_by = b'x-served-by: %s\r\n' % backend.encode() if backend else b''

    def answer():
        pending = iter(streams)
        while True:
            connection, _ = listener.accept()
            head = receive(connection).partition(b'\r\n\r\n')[0].decode()
            if heads is not None:
                heads.append(head)
            parts = next(pending)
            connection.sendall(b'HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n%stransfer-encoding: chunked\r\n'
                               b'connection: close\r\n\r\n' % served_by)
            for number, part in enumerate(parts):
                if number and gate:
                    gate.wait(10)
                connection.sendall(b'%x\r\n%s\r\n' % (len(part), part))
            connection.sendall(b'0\r\n\r\n')
            connection.close()

    threading.Thread(target=answer, daemon=True).start()
    return offering('127.0.0.1:%d' % listener.getsockname()[1], models)


def item_events(index, item):
    """The events that stream `item` at `index`, each text in one delta."""
    where = {'output_index': index, 'item_id': item['id']}
    if item['type'] == 'function_call':
        return [{'type': 'response.output_item.added', 'output_index': index,
                 'item': dict(item, arguments='', status='in_progress')},
                dict(where, type='response.function_call_arguments.delta', delta=item['arguments']),
                dict(where, type='response.function_call_arguments.done', arguments=item['arguments']),
                {'type': 'response.output_item.done', 'output_index': index, 'item': item}]
    key, kind, prefix = {'reasoning': ('summary', 'summary_text', 'reasoning_summary_'),
                         'message': ('content', 'output_text', '')}[item['type']]
    events = [{'type': 'response.output_item.added', 'output_index': index,
               'item': dict(item, **{key: []}, status='in_progress')}]
    for number, part in enumerate(item[key]):
        at = dict(where, **({'summary_index': number} if key == 'summary' else {'content_index': number}))
        empty = dict(part, text='')
        part_events = 'response.%spart.' % ('reasoning_summary_' if key == 'summary' else 'content_')
        events += [dict(at, type=part_events + 'added', part=empty),
                   dict(at, type='response.%s%s.delta' % (prefix, 'text' if prefix else 'output_text'), delta=part['text']),
                   dict(at, type='response.%s%s.done' % (prefix, 'text' if prefix else 'output_text'), text=part['text']),
                   dict(at, type=part_events + 'done', part=part)]
    return events + [{'type': 'response.output_item.done', 'output_index': index, 'item': item}]


def serve_items(responses, gate=None, models=(), bodies=None, gated=0, usages=(), held=False):
    """Answers the requests in turn with a response streaming the complete items in `responses`
    with the usage at the same index in `usages`, if any, the one at index `gated` once `gate`, if
    given, is set, offers `models` (`offering`), and adds each request's body to `bodies`, if
    given. With `held`, the first request is never answered, and the others are answered so."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    streams = []
    for number, items in enumerate(responses):
        events = [{'type': 'response.created', 'response': {'id': 'resp_1', 'status': 'in_progress', 'output': []}}]
        for index, item in enumerate(items):
            events += item_events(index, item)
        usage = {'usage': usages[number]} if number < len(usages) else {}
        events.append({'type': 'response.completed',
                       'response': {'id': 'resp_1', 'status': 'completed', 'output': items, **usage}})
        streams.append(b''.join(b'data: %s\n\n' % json.dumps(event).encode() for event in events))

    def answer():
        if held:
            kept, _ = listener.accept()
            receive(kept)
        for number, stream in enumerate(streams):
            connection, _ = listener.accept()
            request = receive(connection)
            if bodies is not None:
                bodies.append(json.loads(request.partition(b'\r\n\r\n')[2]))
            if gate and number == gated:
                gate.wait(10)
            connection.sendall(b'HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: %d\r\n'
                               b'connection: close\r\n\r\n%s' % (len(stream), stream))
            connection.close()

    threading.Thread(target=answer, daemon=True).start()
    return offering('127.0.0.1:%d' % listener.getsockname()[1], models)


def tool_call(call_id, name, arguments):
    return {'type': 'function_call', 'id': 'fc_' + call_id, 'call_id': call_id, 'name': name, 'status': 'completed',
            'arguments': json.dumps(arguments)}
quiet_reasoning = serve_quiet_reasoning()
# As from a gateway's DeepSeek route: the first delta lost, then a text sent only in its done event.
replies = serve_replies([([' of the reply.'], 'The start of the reply.'), ([], 'Only at the end.'),
                         (['Streamed ', 'whole.'], 'Streamed whole.')])
forking = serve_replies([(['Reply one.'], 'Reply one.'), (['Reply two.'], 'Reply two.'),
                         (['Reply three.'], 'Reply three.')], ['gpt-6-luna', 'claude-haiku-5-5'])
# The command's output pipe outlives the killed process group, so a cancellation stays pending for
# about two seconds.
calling = serve_call('setsid sleep 5 & sleep 30')
# Prints a line, then another after the first second of running.
talking = serve_call('echo first; sleep 1.5; echo second; sleep 30')
# The look, bottom and animation the journeys were written against, which are not the defaults:
# `pi`'s footer shows the token counts they check, and `braille`'s spinner tells a running turn.
PINNED = {'look': 'panels', 'bottom': 'pi', 'animation': 'braille'}


# A command whose raw text would show only `echo hello` on a terminal.
disguised = serve_call('rm -rf scratch\r\x1b[2Kecho hello')
approved = serve_call('echo approved-$((6*7)); sleep 30')
pausing = serve_call('sleep 2')
env = dict(os.environ, XDG_STATE_HOME=os.path.join(work, 'state'), SCRAMJET_CACHE=os.path.join(work, 'cache'),
           XDG_CONFIG_HOME=os.path.join(work, 'config'), XDG_DATA_HOME=os.path.join(work, 'data'),
           XDG_RUNTIME_DIR=os.path.join(work, 'runtime'), SCRAMJET_OFFLINE='1',
           CLAUDE_CONFIG_DIR=os.path.join(work, 'claude'))
os.makedirs(env['XDG_RUNTIME_DIR'], mode=0o700)
VERSION = subprocess.run([BINARY, '--version'], capture_output=True, text=True, check=True, env=env).stdout.strip()
env.pop('VISUAL', None)
env.pop('EDITOR', None)
# The journeys never reach the desktop's clipboard: those that copy or paste give a stand-in tool.
for name in ['WSL_DISTRO_NAME', 'WSL_INTEROP', 'WAYLAND_DISPLAY', 'DISPLAY', 'SSH_CONNECTION', 'SSH_CLIENT',
             'MOSH_CONNECTION']:
    env.pop(name, None)
# The same terminal wherever they run: a CI runner sets none of these, Windows Terminal WT_SESSION.
env.update(TERM='xterm-256color', COLORTERM='truecolor')
for name in ['WT_SESSION', 'TERM_PROGRAM', 'TERM_PROGRAM_VERSION', 'LC_TERMINAL', 'COLORFGBG', 'TMUX', 'TMUX_PANE',
             'STY', 'XTERM_VERSION', 'KITTY_WINDOW_ID', 'VTE_VERSION', 'ConEmuANSI', 'ConEmuPID', 'ConEmuTask']:
    env.pop(name, None)
# Temporary files of the external editor go here, so the journeys can check they are removed.
scratch = os.path.join(work, 'tmp')
os.mkdir(scratch)
os.makedirs(os.path.join(env['XDG_CONFIG_HOME'], 'scramjet'))
with open(os.path.join(env['XDG_CONFIG_HOME'], 'scramjet', 'settings.json'), 'w') as settings_file:
    json.dump(PINNED, settings_file)
# Checks its argument, the prompt file's mode and text, then writes a new text; exits 0.
edit_script = os.path.join(work, 'edit.sh')
with open(edit_script, 'w') as script_file:
    script_file.write('#!/bin/sh\n[ "$1" = --wait ] && [ "$(stat -c %a "$2")" = 600 ] || exit 1\n'
                      'printf draft | cmp -s - "$2" || exit 1\nprintf \'edited\\nline two\\n\' > "$2"\n')
os.chmod(edit_script, 0o755)
# Writes a text and exits with status 1, which keeps the prompt.
failing_script = os.path.join(work, 'fail.sh')
with open(failing_script, 'w') as script_file:
    script_file.write('#!/bin/sh\nprintf lost > "$1"\nexit 1\n')
os.chmod(failing_script, 0o755)
# Waits until it gets SIGTERM, which it notes.
waiting_script = os.path.join(work, 'wait.sh')
with open(waiting_script, 'w') as script_file:
    script_file.write('#!/bin/sh\ntrap \'echo term > "$1.term"; kill $!; exit 0\' TERM\necho $$ > "$1.pid"\n'
                      'sleep 60 & wait\n')
os.chmod(waiting_script, 0o755)


def exited(process, read):
    """`process`'s status once it exits within 10 seconds, reading its terminal meanwhile: what
    it writes as it leaves can outgrow the terminal's buffer, and a write nobody reads blocks."""
    end = time.monotonic() + 10
    while process.poll() is None:
        assert time.monotonic() < end, 'still running after 10 seconds'
        read(.05)
    return process.returncode


def run(arguments, script, endpoint=closed, status=0, variables={}, columns=60, rows=24, forget_models=True,
        signal=None, hang_up=False):
    """Runs the agent in `project` on a terminal for `script`, then sends it `signal` if given, or
    with `hang_up` closes the terminal, which is then not its controlling one: its input ends and
    its writes fail, with no SIGHUP to exit for.
    Unless `forget_models` is false, the models chosen are forgotten after it for the project (its
    `defaultModel` stays in the settings, which a journey that chooses one has of its own)."""
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    before = termios.tcgetattr(slave)

    def own_terminal():
        os.setsid()
        if not hang_up:
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    variables = dict(env, **variables)
    child = subprocess.Popen([*agent(endpoint, variables['XDG_CONFIG_HOME']), *arguments], cwd=project, env=variables,
                             stdin=slave, stdout=slave, stderr=slave, close_fds=True, preexec_fn=own_terminal)
    output = bytearray()

    def read(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if select.select([master], [], [], .02)[0]:
                try:
                    output.extend(os.read(master, 65536))
                except OSError:
                    return

    def until(text, since=0):
        end = time.monotonic() + 10
        while text not in output[since:]:
            assert time.monotonic() < end, (text, bytes(output[-2000:]))
            read(.05)
        return output.find(text, since) + len(text)

    def send(data):
        os.write(master, data)

    script(read, until, send, output)
    if signal:
        child.send_signal(signal)
    if hang_up:
        os.close(master)
        assert exited(child, lambda seconds: time.sleep(seconds)) == status, bytes(output[-2000:])
        os.close(slave)
        return output
    assert exited(child, read) == status, bytes(output[-2000:])
    if forget_models and os.path.exists(remembered_models):
        os.remove(remembered_models)
    read(.2)
    assert termios.tcgetattr(slave) == before, 'terminal mode was not restored'
    # Never enabled, without an editor (`-p`), or disabled after it was.
    assert output.rfind(b'\x1b[?2004l') >= output.rfind(b'\x1b[?2004h'), 'bracketed paste left enabled'
    assert output.rfind(b'\x1b[?25h') >= output.rfind(b'\x1b[?25l'), 'cursor left hidden'
    # Never shown (`-p`), or left after it was.
    assert output.rfind(b'\x1b[?1049l') >= output.rfind(b'\x1b[?1049h'), 'alternate screen left on'
    assert output.rfind(b'\x1b[?1002l') >= output.rfind(b'\x1b[?1002h'), 'mouse reports left on'
    assert output.rfind(b'\x1b[<u') >= output.rfind(b'\x1b[>1u'), 'kitty key reporting left on'
    assert output.rfind(b'\x1b[>4;0m') >= output.rfind(b'\x1b[>4;2m'), 'modifyOtherKeys left on'
    os.close(master)
    os.close(slave)
    return output


def run_in_shell(script, endpoint, arguments='', variables={}):
    """Runs the agent, with `arguments` and the environment's `variables`, from an interactive shell with job control, which on a
    stop restores no terminal mode of its own (dash), so the agent's own restoring is what the
    shell sees."""
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 24, 60, 0, 0))

    def own_terminal():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    variables = dict(env, PS1='$ ', **variables)
    variables.pop('ENV', None)
    shell = subprocess.Popen([shutil.which('dash') or 'sh', '-i'], cwd=project, env=variables,
                             stdin=slave, stdout=slave, stderr=slave, close_fds=True, preexec_fn=own_terminal)
    os.close(slave)
    output = bytearray()

    def read(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if select.select([master], [], [], .02)[0]:
                try:
                    output.extend(os.read(master, 65536))
                except OSError:
                    return

    def until(text, since=0):
        end = time.monotonic() + 10
        while text not in output[since:]:
            assert time.monotonic() < end, (text, bytes(output[-2000:]))
            read(.05)
        return output.find(text, since) + len(text)

    def send(data):
        os.write(master, data)

    send(b'stty -g > ../mode; %s %s\r' % (agent(endpoint, variables['XDG_CONFIG_HOME'])[0].encode(), arguments.encode()))
    script(read, until, send, output)
    send(b'exit\r')
    assert exited(shell, read) == 0, bytes(output[-2000:])
    os.close(master)


# Typed into the shell; only the shell's arithmetic makes the reply.
SAME_MODE = b'stty -g | cmp -s - ../mode && echo restored-$((6*7))\r'


remembered_models = os.path.join(work, 'state', 'scramjet', 'last-used-models.json')


def session_files():
    return glob.glob(os.path.join(work, 'state', 'scramjet', 'sessions', '*', '*.jsonl'))


def config_home(name, settings=None, pinned=True):
    """A directory for XDG_CONFIG_HOME of its own, with `settings` (text) as the settings file if
    given, `PINNED` added where `settings` is a JSON object or none and `pinned`."""
    path = os.path.join(work, 'config-' + name)
    os.makedirs(os.path.join(path, 'scramjet'))
    if pinned:
        try:
            settings = json.dumps({**PINNED, **json.loads(settings or '{}')})
        except ValueError:
            pass
    if settings is not None:
        with open(settings_path(path), 'w') as file:
            file.write(settings)
    return path


def settings_path(home):
    return os.path.join(home, 'scramjet', 'settings.json')


def saved(home):
    """The settings saved in `home`, but the version the full screen's first start records."""
    settings = json.load(open(settings_path(home)))
    settings.pop('lastChangelogVersion', None)
    for key, value in PINNED.items():
        if settings.get(key) == value:
            del settings[key]
    return settings


def saved_levels(path):
    return [json.loads(line)['level'] for line in open(path) if 'thinking_level_change' in line]


def message(text):
    return {'type': 'message', 'id': 'msg_1', 'role': 'assistant', 'status': 'completed',
            'content': [{'type': 'output_text', 'text': text, 'annotations': []}]}


def report(call_id, steps=None, recommended=None):
    arguments = {'summary': 'Done.', 'status': 'completed'}
    if steps is not None:
        arguments['next_steps'] = [{'message': text, 'fresh_session': fresh, 'reason': reason}
                                   for text, fresh, reason in steps]
    if recommended is not None:
        arguments['recommended_next_step'] = recommended
    return tool_call(call_id, 'handoff', arguments)


def sgr_reverse(parameters, reverse):
    """Whether reverse video is on after an SGR sequence with `parameters`, from `reverse`."""
    codes = (parameters or '0').split(';')
    index = 0
    while index < len(codes):
        code = codes[index].split(':')[0]
        if code in ('', '0', '27'):
            reverse = False
        elif code == '7':
            reverse = True
        elif code in ('38', '48', '58') and ':' not in codes[index]:
            index += {'5': 2, '2': 4}.get(codes[index + 1] if index + 1 < len(codes) else '', 0)
        index += 1
    return reverse


class Screen:
    """The rows that the frames written since the last switch to the alternate screen leave on a
    terminal `columns` wide, without autowrap as the full screen sets it (a character at the last
    column leaves the cursor there): cursor moves, erasing and text; of the styles only reverse
    video, which the scrollbar's thumb is drawn in."""

    def __init__(self, output, columns, rows=24):
        self.grid = [[' '] * columns for _ in range(rows)]
        self.reversed = [[False] * columns for _ in range(rows)]
        self.row = self.column = 0
        reverse = False
        start = output.rfind(b'\x1b[?1049h')
        # Not final: a read can end inside a character, whose rest comes with the next.
        text = codecs.getincrementaldecoder('utf-8')('replace').decode(
            bytes(output[start:] if start >= 0 else b''), final=False)
        # Nor a sequence: one cut short would draw its parameters as text.
        escape = text.rfind('\x1b')
        if escape >= 0 and not re.match(r'\x1b\[[<=>?0-9;:]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[^[\]]',
                                        text[escape:]):
            text = text[:escape]
        for match in re.finditer(r'\x1b\[([<=>?0-9;:]*)([@-~])|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b.|([\r\n])|'
                                 r'([^\x1b\r\n])', text):
            parameters, final, control, character = match.groups()
            if final == 'H':
                place = (parameters or '1;1').split(';') + ['1']
                self.row, self.column = int(place[0] or 1) - 1, int(place[1] or 1) - 1
            elif final == 'm':
                reverse = sgr_reverse(parameters, reverse)
            elif final == 'K' and parameters == '2':
                self.grid[self.row] = [' '] * columns
                self.reversed[self.row] = [False] * columns
            elif final == 'K':
                self.grid[self.row][self.column:] = [' '] * (columns - self.column)
                self.reversed[self.row][self.column:] = [False] * (columns - self.column)
            elif final == 'J' and parameters == '2':
                self.grid = [[' '] * columns for _ in range(rows)]
                self.reversed = [[False] * columns for _ in range(rows)]
            elif control == '\r':
                self.column = 0
            elif control == '\n':
                self.row = min(self.row + 1, rows - 1)
            elif character is not None and character >= ' ':
                self.grid[self.row][self.column] = character
                self.reversed[self.row][self.column] = reverse
                self.column = min(self.column + 1, columns - 1)

    def all_rows(self):
        """The rows without the last column, which is the scrollbar's and shows nothing else."""
        bar = self.scrollbar()
        assert set(bar) <= set(' \u2502\u2588'), bar
        return [''.join(row[:-1]).rstrip() for row in self.grid]

    def scrollbar(self):
        """The last column, from the top: ` ` where it shows nothing, then `\u2502` (track) and
        `\u2588` (thumb), which is drawn as a reverse-video space."""
        return ''.join('\u2588' if row[-1] == ' ' and reversed[-1] else row[-1]
                       for row, reversed in zip(self.grid, self.reversed))

    def rows(self):
        """The rows above the footer: the conversation, and the dock down to the rule over the
        footer."""
        rows = self.all_rows()
        return rows[:-3] if len(rows) >= 3 and re.fullmatch('\u2500{20,}', rows[-3]) else rows

    def footer(self):
        """The footer's two rows under the rule, or none before a frame was drawn."""
        rows = self.all_rows()
        return rows[-2:] if len(rows) >= 3 and re.fullmatch('\u2500{20,}', rows[-3]) else []


def select_row(read, shown, send, text, key):
    """Presses `key` until the list's selected row has `text`; returns the rows."""
    for _ in range(40):
        rows = shown()
        if any(row.startswith('\u203a') and text in row for row in rows):
            return rows
        send(key)
        read(.15)
    raise AssertionError((text, rows))


def full_screen(columns=60, rows=24):
    """`until` and `shown` for the full screen: waiting for a text to be on screen, and the rows."""

    def make(read, output):
        def shown():
            return Screen(output, columns, rows).rows()

        def on_screen(text, gone=False, either=None):
            """Waits until `text`, or `either` when given, is on screen (or is `gone`)."""
            end = time.monotonic() + 10
            texts = [text] if either is None else [text, either]
            while any(t in '\n'.join(shown()) for t in texts) == gone:
                assert time.monotonic() < end, (texts, '\n'.join(shown()))
                read(.05)
            return shown()
        return shown, on_screen
    return make
# A key pressed after the footer is drawn but before the session first waits for a prompt.
NOT_READY = 'Busy: the session is not ready for a prompt yet'


def once_ready(read, send, shown, key, taken):
    """Sends `key`, again each time the screen refused it as `NOT_READY`, until `taken()`."""
    end = time.monotonic() + 20
    send(key)
    while not taken():
        rows = shown()
        assert time.monotonic() < end, (key, '\n'.join(rows))
        if NOT_READY in '\n'.join(rows):
            while NOT_READY in '\n'.join(shown()):
                assert time.monotonic() < end, (key, '\n'.join(shown()))
                read(.05)
            send(key)
        read(.05)


def until_file(path):
    """Waits until a program the agent started has written `path`."""
    end = time.monotonic() + 10
    while not (os.path.exists(path) and open(path).read().endswith('\n')):
        assert time.monotonic() < end, path
        time.sleep(.05)


def ending(read, output, expected, columns=60, rows=24):
    """Waits until the screen's last rows are `expected`, as the editor or a dialog shows them;
    returns the rows."""
    end = time.monotonic() + 10
    while (shown := Screen(output, columns, rows).rows())[-len(expected):] != expected:
        assert time.monotonic() < end, (expected, shown)
        read(.05)
    return shown


# The dock with an empty prompt.
EMPTY = ['\u2500' * 59, '>']


def footer_spent(read, output, expected, columns=60, rows=24):
    """Waits until the footer says `expected` was spent."""
    end = time.monotonic() + 10
    while expected not in (Screen(output, columns, rows).footer() or ['', ''])[1].split():
        assert time.monotonic() < end, (expected, Screen(output, columns, rows).footer())
        read(.05)


def footer_shows(read, output, expected, columns=60, rows=24):
    """Waits until the footer's two rows are `expected`, where `(RATE)` stands for an output rate
    measured on scripted replies; returns them."""
    end = time.monotonic() + 10
    while True:
        shown = Screen(output, columns, rows).footer()
        shown = [without_rate(row, columns) if '(RATE)' in want else row for row, want in zip(shown, expected)]
        if shown == expected:
            return shown
        assert time.monotonic() < end, (expected, shown)
        read(.05)


def without_rate(row, columns):
    """`row` with an output rate as `(RATE)`, and the model, at the right, where it was."""
    rated = re.sub(r' \(\d+tok/s\)', ' (RATE)', row)
    parts = re.split(r' {2,}', rated)
    return stats(*parts, columns) if rated != row and len(parts) == 2 else rated


def footer_ends(read, output, model, columns=60, rows=24):
    """Waits until the footer's second row ends with `model`, the model and its effort, or with a
    match of it if it is a compiled pattern."""
    end = time.monotonic() + 10
    ends = (lambda row: re.search(model.pattern + '$', row)) if isinstance(model, re.Pattern) else (
        lambda row: row.endswith(model))
    while not ends((Screen(output, columns, rows).footer() or ['', ''])[1]):
        assert time.monotonic() < end, (model, Screen(output, columns, rows).footer())
        read(.05)


def stats(left, right, columns=60):
    """The footer's second row: `left`, then `right` at the end of the screen's last column but one."""
    return left + ' ' * (columns - 1 - len(left) - len(right)) + right


# The status line's spinner, then what the agent does: `\u2839 Running 1s (Esc to interrupt)`.
SPINNING = '[\u280b\u2819\u2839\u2838\u283c\u2834\u2826\u2827\u2807\u280f] '


def ended(read, output, columns=60, rows=24):
    """Waits until no turn runs: the status line over the prompt's rule has no spinner
    (`\u2839 Waiting for reply`, `\u2839 Running 1s`, \u2026); returns the rows. Wait for something the
    turn shows first, as before it starts none runs either; a question of the agent's has no
    spinner either."""
    end = time.monotonic() + 10
    while True:
        shown = Screen(output, columns, rows).rows()
        rules = [index for index, row in enumerate(shown) if re.fullmatch('\u2500{20,}', row)]
        if rules and rules[-1] > 0 and not re.match(SPINNING, shown[rules[-1] - 1]):
            return shown
        assert time.monotonic() < end, shown
        read(.05)


def copied(expected):
    end = time.monotonic() + 10
    while not os.path.exists(clipboard) or open(clipboard).read() != expected:
        assert time.monotonic() < end, (expected, os.path.exists(clipboard) and open(clipboard).read())
        time.sleep(.05)


# The session, on the full screen.
def first(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'\x1b[200~one\r\ntwo\x1b[201~')
    ending(read, output, ['> one', '  two'])
    # Shift+Enter, as kitty's protocol sends it, adds a line; the prompt is sent trimmed.
    send(b'\x1b[13;2uthree\x1b[13;2u\r')
    rows = on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    assert '\n \u203a one\n   two\n   three\n\n\n Error: provider' in '\n'.join(rows), rows
    send(b'\x1b[A')
    ending(read, output, ['> one', '  two', '  three'])
    send(b'\x03')
    ending(read, output, EMPTY)
    send(b'\x03')
    on_screen('Ctrl+C again')
    send(b'\x03')


def resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    # The resumed conversation comes first: its one prompt, whose request failed.
    rows = on_screen('\u2500' * 20)
    assert '\n \u203a one\n   two\n   three\n\n\n Error: provider' in '\n'.join(rows), rows
    send(b'\x1b[A')
    ending(read, output, ['> one', '  two', '  three'])
    # A line ending in a backslash goes on in the next.
    send(b'\x03first\\\rsecond')
    ending(read, output, ['> first', '  second'])
    send(b'\x03\x04')


def suspend_without_job_control(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    # Leading its own session, the agent has no shell to continue it, so Ctrl-Z must not stop it.
    on_screen('\u2500' * 20)
    send(b'ab\x1a')
    read(.5)
    send(b'c')
    on_screen('> abc')
    send(b'\x15go\r')
    on_screen('Waiting for reply')
    send(b'\x1a')
    on_screen('Waiting for reply 2s')
    send(b'\x1b')
    # Stopped before any reply, the prompt goes back in the editor.
    ending(read, output, ['> go'])
    send(b'\x03\x04')


def kitty_reporting(read, until, send, output):
    # Asked on the alternate screen; an answer pushes the disambiguation flags, and Shift+Enter
    # as the kitty protocol reports it is a new line.
    mark = until(b'\x1b[?u\x1b[?4m', until(b'\x1b[?1049h'))
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'\x1b[?0u')
    mark = until(b'\x1b[>1u', mark)
    send(b'one\x1b[13;2utwo')
    ending(read, output, ['> one', '  two'])
    read(.3)
    assert b'\x1b[>4;2m' not in output, 'modifyOtherKeys set beside the kitty protocol'
    # Ctrl+C and Ctrl+D as it reports them: the prompt cleared, then the exit.
    send(b'\x1b[99;5u')
    ending(read, output, EMPTY)
    send(b'\x1b[100;5u')
    left = until(b'\x1b[?1049l', mark)
    assert output.rfind(b'\x1b[<u', 0, left) > output.rfind(b'\x1b[>1u', 0, left), 'popped before leaving'


def unanswered_reporting(read, until, send, output):
    # No answer: modifyOtherKeys after 150 ms, as Scramjet 1 sets it, and its Shift+Enter.
    mark = until(b'\x1b[>4;2m', until(b'\x1b[?u\x1b[?4m'))
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'one\x1b[27;2;13~two')
    ending(read, output, ['> one', '  two'])
    send(b'\x03\x04')
    left = until(b'\x1b[?1049l', mark)
    assert output.rfind(b'\x1b[>4;0m', 0, left) > mark, 'modifyOtherKeys reset before leaving'


def cancel_retry(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    # Wrapped, as the full screen cuts what is wider than it.
    rows = on_screen('Retrying (1/10) in 2s (Ctrl-C to cancel)')
    said = ' '.join(row.strip() for row in rows)
    assert re.search(r'test/gpt-6-luna: cannot connect to 127\.0\.0\.1:\d+: Connection refused \(os error 111\)', said), rows
    # The status line comes later in the same frame, which may not all have arrived.
    end = time.monotonic() + 10
    while not re.match(SPINNING + 'Retrying \\(1/10\\) in [1-3]s \\(Esc to cancel\\)', rows[-3]):
        assert time.monotonic() < end, rows
        read(.05)
        rows = shown()
    send(b'\x03')
    # Stopped before any reply, the prompt goes back in the editor.
    ending(read, output, ['> go'])
    send(b'\x03\x04')


def escape_cancels_command(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'!sleep 30\r')
    on_screen('Running 1s')
    send(b'\x1b')
    on_screen(' (cancelled)')
    send(b'\x04')


ALLOW = 'Allow once (y)'


def escape_after_approval(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen(ALLOW)
    # Typed while the question shows, a key other than the answers does nothing.
    send(b'x')
    read(.6)
    assert 'approved-42' not in '\n'.join(shown()), shown()
    send(b'y')
    rows = on_screen('approved-42')
    assert 'Allowed' in [row.strip() for row in rows], rows
    send(b'\x1b')
    on_screen('(cancelled)')
    send(b'\x04')


def approval_keeps_the_prompt(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen(ALLOW)
    read(.6)
    send(b'y')
    on_screen('Running 1s')
    send(b'kept')
    on_screen('> kept')
    # The next question takes the editor's place; the text typed comes back after it.
    rows = on_screen(ALLOW)
    assert '> kept' not in rows, rows
    send(b'a')
    on_screen('> kept')
    send(b'\x1b')
    rows = on_screen('(cancelled)')
    assert rows[-1] == '> kept', rows
    send(b'\x03\x04')


def typing_through_an_approval(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen(ALLOW)
    read(.6)
    send(b'y')
    on_screen('Running 1s')
    # Typing on as the next question appears: none of the keys answers it, `a` included.
    end = time.monotonic() + 10
    while ALLOW not in '\n'.join(Screen(output, 60, 24).rows()):
        assert time.monotonic() < end, shown()
        send(b'a')
        read(.1)
    for _ in range(5):
        send(b'a\r')
        read(.1)
    rows = shown()
    assert ALLOW in '\n'.join(rows) and 'The user denied' not in '\n'.join(rows), rows
    # Once typing pauses, the question takes its answer.
    read(.6)
    send(b'n')
    on_screen('The user denied this tool call.')
    on_screen(ALLOW)
    send(b'\x03')
    on_screen('(cancelled)')
    send(b'\x03\x04')


def cancel_at_approval(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen(ALLOW)
    read(.3)
    send(b'\x03')
    rows = on_screen('(cancelled)')
    assert 'The user cancelled the turn before this tool call ran.' in '\n'.join(rows), rows
    send(b'\x04')


def approval_shows_hidden_characters(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    rows = on_screen(ALLOW)
    assert b'\x1b[2Kecho hello' not in output, 'a command escape sequence reached the terminal'
    assert ' bash  rm -rf scratch\\r\\u{1b}[2Kecho hello' in '\n'.join(rows), rows
    # Escape declines.
    read(.6)
    send(b'\x1b')
    on_screen('The user denied this tool call.')
    on_screen(ALLOW)
    send(b'\x03')
    on_screen('(cancelled)')
    send(b'\x04')


def exit_during_turn(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('bash  setsid')
    read(.3)
    # The first cancels the turn, the second exits as the cancellation ends.
    send(b'\x03')
    read(.3)
    send(b'\x03')


run(['--retries', '0'], first)
sessions = session_files()
assert len(sessions) == 1, sessions
prompts = [item['content'] for item in map(json.loads, open(sessions[0])) if item.get('role') == 'user']
assert prompts == ['one\ntwo\nthree'], prompts
run(['--continue'], resumed)
# Ctrl+Z undoes by default; suspending is the user's to give it.
suspending = config_home('suspending')
with open(os.path.join(suspending, 'scramjet', 'keybindings.json'), 'w') as file:
    json.dump({'app.suspend': 'ctrl+z'}, file)
run([], suspend_without_job_control, hanging, variables={'XDG_CONFIG_HOME': suspending})
run([], kitty_reporting)
run([], unanswered_reporting)
run([], cancel_retry)
run([], escape_cancels_command)
run(['--ask'], escape_after_approval, approved)
run(['--ask'], approval_keeps_the_prompt, pausing)
run(['--ask'], typing_through_an_approval, pausing)
known = set(session_files())
run(['--ask'], cancel_at_approval, calling)
(cancelled,) = set(session_files()) - known
outputs = [item['output'] for item in map(json.loads, open(cancelled)) if item.get('type') == 'function_call_output']
assert outputs == ['The user cancelled the turn before this tool call ran.'], outputs
run(['--ask'], approval_shows_hidden_characters, disguised)
run([], exit_during_turn, calling)


def running(command):
    """Whether a process runs `command`, waiting up to two seconds for it to end."""
    end = time.monotonic() + 2
    while subprocess.run(['pgrep', '-f', command], stdout=subprocess.DEVNULL).returncode == 0:
        if time.monotonic() > end:
            return True
        time.sleep(.05)
    return False


def started(command):
    """Waits until a process runs `command`."""
    end = time.monotonic() + 10
    while subprocess.run(['pgrep', '-f', command], stdout=subprocess.DEVNULL).returncode != 0:
        assert time.monotonic() < end, command
        time.sleep(.05)


def readable_sessions():
    """Whether every line of every session file is whole."""
    for path in session_files():
        for line in open(path):
            json.loads(line)
    return True


def command_on_screen(command):
    def script(read, until, send, output):
        shown, on_screen = full_screen()(read, output)
        on_screen('\u2500' * 20)
        send(b'go\r')
        on_screen('bash  ' + command)
        started(command)
    return script


def screen_idle(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)


def printed_command(command):
    def script(read, until, send, output):
        until(b'bash(' + command.encode())
        started(command)
    return script


def printed_running(command):
    def script(read, until, send, output):
        until(b'bash(' + command.encode())
        started(command)
        until('Running'.encode())
    return script


def status_line_removed(output):
    """Whether the last frame of `-p`'s status line was erased, so the shell's prompt does not
    follow it on its row."""
    drawn = max(output.rfind(frame.encode()) for frame in SPINNING[1:11])
    return drawn < 0 or output.rfind(b'\r\x1b[2K') > drawn


def printed_cancelled_twice(read, until, send, output):
    until(b'bash(setsid')
    read(.3)
    # The first cancels the turn, the second exits while the cancellation waits for the output.
    send(b'\x03')
    read(.3)
    send(b'\x03')


# As Scramjet's shutdown: the command running is killed and the terminal given back, the screen
# left, with the status of a process killed by the signal. The user's turn sees the credential
# stores, so its command runs outside the sandbox, which would end it with the agent.
run([], command_on_screen('sleep 31.25'), serve_call('sleep 31.25'), status=143, signal=signal.SIGTERM)
assert not running('sleep 31.25')
assert readable_sessions()
run([], screen_idle, status=129, signal=signal.SIGHUP)


def drafting_on_screen(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running')
    started('sleep 31.75')
    send(b'words not sent')
    read(.3)


# A terminal gone while a command runs: the session ends as at the input's end, the command
# stopped and the draft kept, where leaving the screen once panicked on the failed writes and
# aborted the process.
hung_up_state = os.path.join(work, 'hung-up-state')
run([], drafting_on_screen, serve_call('sleep 31.75'), status=0, hang_up=True,
    variables={'XDG_STATE_HOME': hung_up_state})
assert not running('sleep 31.75')
(kept,) = glob.glob(os.path.join(hung_up_state, 'scramjet', 'drafts', '*', '*.json'))
assert json.load(open(kept))['text'] == 'words not sent', kept
visible = config_home('signals', '{"hideCredentials": "never"}')
printed = run(['-p', 'go'], printed_running('sleep 32.5'), serve_call('sleep 32.5'), status=143,
              signal=signal.SIGTERM, variables={'XDG_CONFIG_HOME': visible})
assert not running('sleep 32.5')
assert status_line_removed(printed), bytes(printed[-300:])
run(['-p', 'go'], printed_cancelled_twice, calling, status=130)


def waiting_counts_seconds(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    rows = on_screen('Waiting for reply 1s (Esc to interrupt)')
    assert re.fullmatch(SPINNING + 'Waiting for reply 1s \\(Esc to interrupt\\)', rows[-3]), rows
    on_screen('Waiting for reply 2s')
    # A key's escape sequence is not an Escape.
    send(b'\x1b[C')
    read(.3)
    assert '(cancelled)' not in '\n'.join(shown()), shown()
    # Ctrl-C clears the prompt and leaves the turn waiting; on the empty prompt it stops the turn.
    send(b'dropped')
    on_screen('> dropped')
    send(b'\x03')
    on_screen('> dropped', gone=True)
    read(.3)
    assert '(cancelled)' not in '\n'.join(shown()), shown()
    send(b'\x03')
    # Before any reply, the prompt goes back in the editor.
    ending(read, output, ['> go'])
    send(b'\x03\x04')


def ctrl_t_hides_reasoning(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('First thought.')
    send(b'\x14')
    rows = on_screen('Thinking blocks: hidden')
    assert 'First thought.' not in '\n'.join(rows) and ' Thinking...' in rows, rows
    thought_gate.set()
    rows = on_screen('The reply.')
    assert 'thought' not in '\n'.join(rows), rows
    send(b'\x14')
    rows = on_screen('Second thought.')
    # After the turn, the note follows the hand-off.
    assert 'Waiting for you \u00b7 Thinking blocks: visible' in rows, rows
    send(b'\x14')
    on_screen('Thinking blocks: hidden')
    send(b'\x04')


def remapped_keys(read, until, send, output):
    shown, on_screen = full_screen(columns=100, rows=40)(read, output)
    # The file's problem, said once at start; the action keeps its default key.
    on_screen('keybindings.json: app.model.select: "hyper+l" is')
    # The follow-up key sends between turns, as Alt+Enter did; Alt+Enter is no key now.
    send(b'first\x1b\r')
    read(.3)
    assert 'Reply one.' not in '\n'.join(shown()), shown()
    send(b'\x11')
    on_screen('Reply one.')
    send(b'\x14')
    read(.3)
    assert 'Thinking blocks' not in '\n'.join(shown()), shown()
    send(b'\x1bOQ')
    on_screen('Thinking blocks: hidden')
    # `/hotkeys` lists the keys in use, under each action's id and default keys.
    send(b'/hotkeys\r')
    on_screen('Keyboard shortcuts  \u2191\u2193 move \u00b7 F6 change \u00b7 Esc close')
    send(b'queue follow')
    rows = on_screen('app.message.followUp, by default Ctrl+S / Alt+Enter')
    assert any(re.fullmatch('\u203a +Ctrl\\+Q +Queue follow-up message \\(or send\\)', row) for row in rows), rows
    send(b'\x7f' * 12 + b'thinking block')
    rows = on_screen('app.thinking.toggle, by default Ctrl+T')
    assert any(re.fullmatch('\u203a +F2 +Toggle thinking block visibility', row) for row in rows), rows
    send(b'\x1b')
    on_screen('Keyboard shortcuts', gone=True)
    # The hints name the keys in use.
    send(b'/resume\r')
    on_screen('Resume session (threaded)  Tab all folders \u00b7 Ctrl+S sort \u00b7 Ctrl+N named \u00b7 '
              'Ctrl+P path\n  Ctrl+R rename \u00b7 F4 delete\n')
    send(b'\x1bOS')
    on_screen('Resume session (threaded)  Delete session? F6 confirm \u00b7 Esc cancel')
    send(b'\x1b')
    on_screen('Delete session?', gone=True)
    send(b'\x1b')
    on_screen('Resume session', gone=True)
    # And so does the prose: the command list's, and Installed's notes.
    send(b'/scoped')
    on_screen('/scoped-models  Enable/disable models for F7 cycling')
    send(b'\x7f' * 7)
    on_screen('/scoped-models', gone=True)
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move \u00b7 F6 or \u2190\u2192 change')
    send(b'\x1b[A' * 8)
    on_screen('\u203a   Installed')
    send(b'\x1b[17~')
    rows = on_screen('Installed  \u2191\u2193 move \u00b7 F6 edit \u00b7 Esc back')
    title = next(at for at, row in enumerate(rows) if row.startswith('Installed  '))
    note = ' '.join(row.strip() for row in rows[rows.index('', title) + 1:]).strip()
    assert note.endswith('"hyper+l" is no key; ignored F6 opens %s.'
                         % os.path.join(keys_home, 'scramjet', 'keybindings.json')), rows
    send(b'\x1b')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b')
    on_screen('Settings  \u2191\u2193 move', gone=True)
    send(b'\x03')
    on_screen('Ctrl+C again or Ctrl+X to exit')
    send(b'\x18')


def hidden_from_the_start(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Thinking...')
    read(.3)
    assert b'the paragraph ends here' not in output, bytes(output[-1500:])
    # Ctrl-C clears text typed meanwhile and leaves the turn running; on the empty prompt it stops it.
    send(b'a draft')
    on_screen('a draft')
    send(b'\x03')
    on_screen('a draft', gone=True)
    read(.3)
    assert '(cancelled)' not in '\n'.join(shown()), shown()
    on_screen('Thinking...')
    send(b'\x03')
    # The reasoning never ended, so nothing was saved: the prompt goes back in the editor.
    ending(read, output, ['> go'])
    send(b'\x03\x04')


def quiet_after_reasoning_shows_thinking(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('the paragraph ends here.')
    on_screen('Thinking 1s')
    send(b'\x1b')
    ending(read, output, ['> go'])
    send(b'\x03\x04')


def running_counts_seconds(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen(' bash  setsid sleep 5 & sleep 30')
    on_screen('Running 1s')
    on_screen('Running 2s')
    send(b'\x1b')
    on_screen('(cancelled)')
    send(b'\x04')


def running_shows_output(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    rows = on_screen('\n first')
    assert ' second' not in rows, rows
    rows = on_screen('\n second')
    text = '\n'.join(rows)
    assert re.search(' bash  echo first; sleep 1.5; echo second; sleep 30 +(\\d+s )?\u25cb\n\n first\n second', text), text
    send(b'\x1b')
    on_screen('(cancelled)')
    send(b'\x04')


def calls_running_together_show_at_once(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    # As in Scramjet, each call's rows show in its place while both run.
    # The two run at once, so either's first line may show first.
    on_screen('\n two-1')
    rows = on_screen('\n one-1')
    text = '\n'.join(rows)
    call = ' bash  echo %s-\\$\\(\\(0\\+1\\)\\); sleep \\d; echo[ \u25cb\n]+%s-\\$\\(\\(1\\+1\\)\\)[ \u25cb]*\n\n %s-1\n'
    assert re.search(call % (('one',) * 3) + '\n+' + call % (('two',) * 3), text), text
    assert re.search(SPINNING + 'Running', text), text
    # The first ended above the second, which still runs.
    rows = on_screen('\n one-2')
    text = '\n'.join(rows)
    assert text.index('\n one-2') < text.index(' bash  echo two'), text
    assert '\n two-1\n' in text and '\n two-2' not in text and re.search(SPINNING + 'Running', text), text
    rows = on_screen('Both ended.')
    text = '\n'.join(rows)
    assert text.index('\n one-2') < text.index('\n two-2') < text.index('Both ended.'), text
    send(b'\x04')


def final_texts_replace_lost_deltas(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'one\r')
    on_screen('The start of the reply.')
    rows = ended(read, output)
    assert ' The start of the reply.' in rows, rows
    # The turn is with the user until they type, the seconds counting.
    status = lambda rows: rows[max(i for i, row in enumerate(rows) if re.fullmatch('\u2500{20,}', row)) - 1]
    assert status(rows).startswith('Waiting for you'), rows
    rows = on_screen('Waiting for you 1s')
    send(b'x')
    on_screen('> x')
    read(.3)
    assert not status(shown()).startswith('Waiting'), shown()
    send(b'\x7f')
    send(b'two\r')
    on_screen('Only at the end.')
    send(b'three\r')
    on_screen('Streamed whole.')
    rows = ended(read, output)
    assert '\n'.join(rows).count('Streamed whole.') == 1, rows
    send(b'\x04')


def suspend_in_shell(read, until, send, output):
    mark = until(b'\x1b[?1049h')
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running 1s')
    # In the editor when the agent stops; the shell must not get it.
    send(b'echo LEAK$((1+1))')
    on_screen('> echo LEAK$((1+1))')
    send(b'\x1a')
    mark = until(b'Stopped', until(b'\x1b[?1049l', mark))
    send(SAME_MODE)
    mark = until(b'restored-42', mark)
    send(b'fg\r')
    mark = until(b'\x1b[?1049h', mark)
    # The screen again, the turn still running and the text kept.
    on_screen('Running')
    ending(read, output, ['> echo LEAK$((1+1))'])
    send(b'\x15')
    send(b'\x1b')
    on_screen('(cancelled)')
    send(b'draft')
    on_screen('> draft')
    send(b'\x1a')
    stopped = until(b'Stopped', mark)
    assert output.rfind(b'\x1b[?2004l', 0, stopped) > output.rfind(b'\x1b[?2004h', 0, stopped), 'bracketed paste left on'
    assert output.rfind(b'\x1b[?1002l', 0, stopped) > output.rfind(b'\x1b[?1002h', 0, stopped), 'mouse reports left on'
    assert output.rfind(b'\x1b[>4;0m', 0, stopped) > output.rfind(b'\x1b[>4;2m', 0, stopped), 'modifyOtherKeys left on'
    send(SAME_MODE)
    mark = until(b'restored-42', stopped)
    send(b'fg\r')
    until(b'\x1b[?1049h', mark)
    ending(read, output, ['> draft'])
    send(b'\x7f!')
    ending(read, output, ['> draf!'])
    send(b'\x03\x04')
    mark = until(b'$ ', until(b'\x1b[?1049l', mark))
    send(SAME_MODE)
    until(b'restored-42', mark)
    assert b'LEAK2' not in output, 'text typed during the turn ran in the shell'


run([], waiting_counts_seconds, hanging)
run([], quiet_after_reasoning_shows_thinking, quiet_reasoning)
hiding = config_home('hiding')
thought_gate = threading.Event()
run([], ctrl_t_hides_reasoning, serve_thoughts([thought_gate]), variables={'XDG_CONFIG_HOME': hiding})
# Ctrl+T's last choice, hidden, is saved and read by the next start.
assert saved(hiding) == {'hideThinkingBlock': True}
run([], hidden_from_the_start, serve_quiet_reasoning(), variables={'XDG_CONFIG_HOME': hiding})
keys_home = config_home('keys')
with open(os.path.join(keys_home, 'scramjet', 'keybindings.json'), 'w') as file:
    json.dump({'app.message.followUp': 'ctrl+q', 'app.thinking.toggle': ['f2'], 'app.model.select': 'hyper+l',
               'app.exit': 'ctrl+x', 'app.session.delete': 'f4', 'tui.select.confirm': ['f6', 'enter'],
               'app.model.cycleForward': 'f7'}, file)
run([], remapped_keys, serve_replies([(['Reply one.'], 'Reply one.')]), variables={'XDG_CONFIG_HOME': keys_home},
    columns=100, rows=40)


def changed_keys(read, until, send, output):
    shown, on_screen = full_screen(columns=80, rows=30)(read, output)
    keys_file = os.path.join(changing_home, 'scramjet', 'keybindings.json')
    on_screen('\u2500' * 20)
    send(b'/hotkeys\r')
    on_screen('Keyboard shortcuts  \u2191\u2193 move')
    send(b'queue follow')
    on_screen('app.message.followUp, by default Ctrl+S / Alt+Enter')
    send(b'\r')
    rows = on_screen('Queue follow-up message (or send): Ctrl+S / Alt+Enter  \u2191\u2193 move \u00b7 Enter choose\n  Esc back')
    assert rows[-6:] == ['\u203a Press a new key', '  Press another key', '  Remove Ctrl+S', '  Remove Alt+Enter',
                         '', '  In place of Ctrl+S / Alt+Enter.'], rows
    send(b'\r')
    on_screen('Press the new key  Esc cancels')
    on_screen('For Queue follow-up message (or send), now Ctrl+S / Alt+Enter.')
    # A key the editor uses is taken there; another is asked for.
    send(b'\x0b')
    rows = on_screen('Ctrl+K is taken')
    assert '  Ctrl+K already means: Delete to end of line (Editing). Where they act' in rows, rows
    send(b'\r')
    on_screen('Press the new key  Esc cancels')
    # Ctrl+O, which the screen takes for itself elsewhere, is a key like the others here.
    send(b'\x0f')
    rows = on_screen('Ctrl+O is taken')
    send(b'\x1b')
    on_screen('Queue follow-up message (or send): Ctrl+S / Alt+Enter')
    send(b'\r')
    on_screen('Press the new key  Esc cancels')
    # Ctrl+Q quotes a selection by default; given to the follow-up, it is the follow-up's alone.
    send(b'\x11')
    rows = on_screen('Ctrl+Q is taken')
    assert '  Ctrl+Q already means: Quote the selected text in the prompt (Other). Where' in rows, rows
    send(b'\x1b[B\r')
    rows = on_screen('Keyboard shortcuts  Saved in ')
    assert any(re.fullmatch('\u203a +Ctrl\\+Q +Queue follow-up message \\(or send\\)', row) for row in rows), rows
    # The list shows again as it was left: its query, the rows it matches, the row changed.
    assert any(row.startswith('> queue follow') for row in rows), rows
    assert not any('Move cursor up' in row for row in rows), rows
    assert json.load(open(keys_file)) == {'app.message.followUp': 'ctrl+q'}
    send(b'\x1b')
    on_screen('Keyboard shortcuts', gone=True)
    # The new key works at once, and the old one no longer does.
    send(b'first\x1b\r')
    read(.3)
    assert 'Reply one.' not in '\n'.join(shown()), shown()
    send(b'\x11')
    on_screen('Reply one.')
    # Another key besides it, then the default back, which takes the entry out of the file.
    send(b'/hotkeys\r')
    on_screen('Keyboard shortcuts  \u2191\u2193 move')
    send(b'queue follow')
    on_screen('app.message.followUp, by default Ctrl+S / Alt+Enter')
    # Keys typed at once each reach the list or the wait for a key the one before them leaves.
    send(b'\r\x1b[B\r')
    on_screen('Press another key  Esc cancels')
    send(b'\x1bOS')
    rows = on_screen('Keyboard shortcuts  Saved in ')
    assert any(re.fullmatch('\u203a +Ctrl\\+Q / F4 +Queue follow-up message \\(or send\\)', row)
               for row in rows), rows
    assert json.load(open(keys_file)) == {'app.message.followUp': ['ctrl+q', 'f4']}
    send(b'\r')
    rows = on_screen('Restore the default: Ctrl+S / Alt+Enter')
    assert rows[-6:-2] == ['  Press another key', '  Remove Ctrl+Q', '  Remove F4',
                           '  Restore the default: Ctrl+S / Alt+Enter'], rows
    send(b'\x1b[B' * 4 + b'\r')
    rows = on_screen('Keyboard shortcuts  Saved in ')
    assert json.load(open(keys_file)) == {}
    send(b'\x1b')
    on_screen('Keyboard shortcuts', gone=True)
    # `/keybindings` opens the file in the editor and reads it once the editor exits.
    send(b'/keybindings\r')
    on_screen('is no action; ignored')
    assert json.load(open(seen_keys)) == {}
    send(b'\x04')
    read(.3)
    assert 'Ctrl+C again' not in '\n'.join(shown()), shown()
    send(b'\x18')


def logins(read, until, send, output):
    shown, on_screen = full_screen(columns=80, rows=30)(read, output)
    auth = os.path.join(login_home, 'scramjet', 'auth.json')
    on_screen('\u2500' * 20)
    send(b'/logout\r')
    on_screen('No saved logins to remove.')
    send(b'/login\r')
    rows = on_screen('Log in to  ')
    at = rows.index('  Subscriptions')
    assert rows[at:at + 6] == ['  Subscriptions', '\u203a   ChatGPT Plus/Pro (Codex Subscription)',
                               '    GitHub Copilot', '', '  API keys', '    test'], rows
    # A provider of models.json takes an API key, saved hidden and sent with its requests.
    send(b'\x1b[B\x1b[B')
    on_screen('Its requests carry no key. One saved here is kept in auth.json, as logins are')
    send(b'\r')
    on_screen("API key for test (or a variable's name, or !command)  Enter submit \u00b7 Esc cancel")
    # A key that broke in two as it was copied is refused.
    send(b'\x1b[200~sk-test\n123\x1b[201~\r')
    on_screen('Error: the API key for test was not saved: an API key is letters, digits and')
    assert not os.path.exists(auth) or json.load(open(auth)) == {}
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\x1b[B\x1b[B\r')
    on_screen("API key for test (or a variable's name, or !command)  Enter submit")
    send(b'sk-test-123\r')
    on_screen('\u2713 Saved the API key for test in')
    on_screen(auth)
    # Tied to the server the entry names, as `http://127.0.0.1:PORT`.
    saved_key = json.load(open(auth))
    assert saved_key == {'test': {'type': 'api_key', 'key': 'sk-test-123', 'origins': [keyed_server_origin]}}, saved_key
    assert oct(os.stat(auth).st_mode & 0o777) == '0o600'
    send(b'hi\r')
    on_screen('Keyed reply.')
    assert '\r\nauthorization: Bearer sk-test-123\r\n' in keyed_heads[-1], keyed_heads
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\x1b[B\x1b[B')
    rows = on_screen('Saved in auth.json, as logins are; entering another replaces it')
    assert '\u203a   test \u2713 key saved' in rows, rows
    send(b'\x1b')
    on_screen('Saved in auth.json', gone=True)
    send(b'/logout\r')
    rows = on_screen('Log out of  ')
    assert '\u203a test API key' in rows, rows
    send(b'\r')
    on_screen('\u2713 Removed the saved API key for test; environment variables and models.json')
    assert json.load(open(auth)) == {}
    send(b'hi again\r')
    on_screen('Unkeyed reply.')
    assert '\nauthorization:' not in keyed_heads[-1], keyed_heads
    # ChatGPT's: the page is opened and copied, and the browser's answer comes back to the port.
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\r')
    # Port 1455 may be another login's, as another test run's: then the answer is only pasted.
    rows = on_screen("last address, or log in there  Enter submit \u00b7 Esc cancel", either=
                     "Port 1455 is in use: paste the browser's last address  Enter submit")
    listening = any('or log in there' in row for row in rows)
    until_file(opened_page)
    page = open(opened_page).read().strip()
    assert page.startswith('https://auth.openai.com/oauth/authorize?response_type=code&'), page
    assert open(login_clipboard).read() == page
    on_screen('such as a private window (copied):')
    state = urllib.parse.parse_qs(urllib.parse.urlsplit(page).query)['state'][0]
    try:
        if listening:
            urllib.request.urlopen('http://127.0.0.1:1455/auth/callback?code=c&state=other', timeout=5)
            assert False, 'another login\'s answer was taken'
    except urllib.error.HTTPError as error:
        assert error.code == 400 and b'State mismatch.' in error.read()
    send(b'\x1b')
    on_screen('Login cancelled')
    # Pasted, another login's answer ends it before OpenAI is asked anything.
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\r')
    on_screen("last address, or log in there  Enter submit \u00b7 Esc cancel", either=
              "Port 1455 is in use: paste the browser's last address  Enter submit")
    send(b'\x1b[200~http://localhost:1455/auth/callback?code=c&state=' + state.encode() + b'\x1b[201~\r')
    on_screen("another login's (its state differs)")
    assert not os.path.exists(auth) or json.load(open(auth)) == {}
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\x1b[B\r')
    on_screen('GitHub Enterprise URL or domain (empty for github.com)')
    send(b'not a domain\r')
    on_screen('Error: not a domain is not a GitHub Enterprise URL or domain')
    # A login saved: its models are offered after the others, also an id another provider offers.
    listed = lambda id: {'id': id, 'name': id.upper(), 'supported_endpoints': ['/responses'],
                         'capabilities': {'type': 'chat', 'supports': {'tool_calls': True}}}
    with open(auth, 'w') as file:
        json.dump({'github-copilot': {'type': 'oauth', 'refresh': 'gho', 'access': 'tid=1', 'expires': 0}}, file)
    os.makedirs(os.path.dirname(copilot_models), exist_ok=True)
    # Dated now, it is not read again from GitHub in the background while the test runs.
    with open(copilot_models, 'w') as file:
        json.dump({'fetched': time.time() * 1000, 'data': [listed('gpt-6-luna'), listed('grok-4.6')]}, file)
    send(b'/model\r')
    # Under a heading for each provider, the current model's first.
    rows = on_screen('    grok-4.6')
    at = rows.index('  GitHub Copilot')
    assert rows[at - 3:at + 3] == ['  test', '\u203a   gpt-6-luna \u2713', '', '  GitHub Copilot',
                                   '    gpt-6-luna', '    grok-4.6'], rows
    send(b'\x1b[B\r')
    on_screen('Model set to (github-copilot) gpt-6-luna')
    settings = saved(login_home)
    assert (settings['defaultProvider'], settings['defaultModel']) == ('github-copilot', 'gpt-6-luna'), settings
    send(b'/model\r')
    rows = on_screen('    grok-4.6')
    at = rows.index('  GitHub Copilot')
    assert rows[at:at + 6] == ['  GitHub Copilot', '\u203a   gpt-6-luna \u2713', '    grok-4.6', '', '  test',
                               '    gpt-6-luna'], rows
    send(b'\x1b')
    on_screen('grok-4.6', gone=True)
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\x1b[B')
    rows = on_screen('Logged in; logging in again replaces the saved login')
    assert any(row.startswith('\u203a   GitHub Copilot \u2713 logged in') for row in rows), rows
    send(b'\x1b')
    on_screen('Logged in; logging in again', gone=True)
    send(b'/logout\r')
    on_screen('Log out of  ')
    send(b'\r')
    on_screen('\u2713 Logged out of GitHub Copilot')
    assert json.load(open(auth)) == {}
    assert oct(os.stat(auth).st_mode & 0o777) == '0o600'
    assert not os.path.exists(copilot_models)
    send(b'/model\r')
    on_screen('Select model')
    assert not any('grok' in row for row in shown()), shown()
    send(b'\x1b')
    on_screen('Select model', gone=True)
    # A provider whose entry lists no models offers those its server lists; refused without a
    # key, it is asked again once one is saved.
    assert len(listed_heads) == 1 and '\nauthorization:' not in listed_heads[0], listed_heads
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\x1b[B' * 3 + b'\r')
    on_screen("API key for listed (or a variable's name, or !command)  Enter submit")
    send(b'sk-listed\r')
    on_screen('\u2713 Saved the API key for listed in')
    words = lambda: ' '.join(' '.join(row.split()) for row in shown())
    end = time.monotonic() + 10
    while 'it offers 2 models (/model)' not in words():
        assert time.monotonic() < end, shown()
        read(.05)
    assert listed_heads[-1].startswith('GET /v1/models HTTP/1.1\r\n'), listed_heads
    assert '\r\nauthorization: Bearer sk-listed\r\n' in listed_heads[-1], listed_heads
    send(b'/model\r')
    rows = on_screen('    qwen-coder')
    at = rows.index('  listed')
    assert rows[at:at + 3] == ['  listed', '    llama-chat', '    qwen-coder'], rows
    send(b'\x1b')
    on_screen('Select model', gone=True)
    send(b'\x04')


def serve_listed_models(heads):
    """A server whose model list, `GET /v1/models`, is given only to the key `sk-listed`; each
    request's head is added to `heads`. Returns its address."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)

    def answer():
        while True:
            connection, _ = listener.accept()
            head = receive(connection).partition(b'\r\n\r\n')[0].decode()
            heads.append(head)
            if '\r\nauthorization: Bearer sk-listed\r\n' in head:
                models = [{'id': 'qwen-coder', 'max_model_len': 131072}, {'id': 'llama-chat'}]
                status, body = '200 OK', json.dumps({'object': 'list', 'data': models})
            else:
                status, body = '401 Unauthorized', json.dumps({'error': {'message': 'No key.'}})
            connection.sendall(('HTTP/1.1 %s\r\ncontent-type: application/json\r\ncontent-length: %d\r\n'
                                'connection: close\r\n\r\n%s' % (status, len(body), body)).encode())
            connection.close()

    threading.Thread(target=answer, daemon=True).start()
    return '127.0.0.1:%d' % listener.getsockname()[1]


login_home = config_home('login')
listed_heads = []
more_providers[login_home] = {'listed': {'baseUrl': 'http://%s/v1' % serve_listed_models(listed_heads),
                                         'api': 'openai-completions'}}
copilot_models = os.path.join(work, 'state', 'scramjet', 'logins', 'github-copilot.json')
# Never the desktop's browser or clipboard: stand-ins that keep what they were given.
login_bin = os.path.join(work, 'login-bin')
os.mkdir(login_bin)
opened_page, login_clipboard = os.path.join(work, 'opened.txt'), os.path.join(work, 'login-clipboard.txt')
for name, script in [('xdg-open', 'printf "%s\\n" "$1" > "$OPENED"'), ('wl-copy', 'cat > "$CLIPBOARD"')]:
    with open(os.path.join(login_bin, name), 'w') as script_file:
        script_file.write('#!/bin/sh\n' + script + '\n')
    os.chmod(os.path.join(login_bin, name), 0o755)
keyed_heads = []
keyed_server = serve_replies([(['Keyed reply.'], 'Keyed reply.'), (['Unkeyed reply.'], 'Unkeyed reply.')],
                             heads=keyed_heads)
keyed_server_origin = 'http://%s' % keyed_server
run([], logins, keyed_server, variables={'XDG_CONFIG_HOME': login_home, 'PATH': login_bin + os.pathsep + env['PATH'],
                           'WAYLAND_DISPLAY': 'wayland-test', 'OPENED': opened_page, 'CLIPBOARD': login_clipboard},
    columns=80, rows=30)


def first_login(read, until, send, output):
    shown, on_screen = full_screen(columns=80, rows=30)(read, output)
    on_screen('No provider offers any model: /login (a subscription, an API key for')
    send(b'/login\r')
    on_screen('Log in to  ')
    send(b'\x1b[B' * 2 + b'\r')
    on_screen("API key for listed (or a variable's name, or !command)  Enter submit")
    send(b'sk-listed\r')
    # The placeholder no provider offered gives way to the first model the login brought.
    on_screen('This session now uses qwen-coder')
    footer_shows(read, output, [project, stats('0/131k (0.0%, auto)', 'qwen-coder', 80)], columns=80, rows=30)
    send(b'\x04')


first_login_home = config_home('first-login')
more_providers[first_login_home] = {'listed': {'baseUrl': 'http://%s/v1' % serve_listed_models([]),
                                               'api': 'openai-completions'}}
run([], first_login, NOTHING_OFFERED, variables={'XDG_CONFIG_HOME': first_login_home},
    columns=80, rows=30)


def serve_ollama(seen):
    """An Ollama asking for the key `sk-local`: qwen3:1.7b, which thinks and calls tools, loaded
    with the window `seen['window']` once asked, and an embedding model. Each request's line,
    `authorization` and JSON body is added to `seen['requests']`. Returns its address."""
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    tags = {'models': [
        {'name': 'qwen3:1.7b', 'model': 'qwen3:1.7b', 'details': {'context_length': 40960},
         'capabilities': ['completion', 'tools', 'thinking']},
        {'name': 'nomic-embed-text', 'model': 'nomic-embed-text', 'capabilities': ['embedding']}]}

    def chat(body):
        if not body.get('stream'):
            message = {'role': 'assistant', 'content': 'ok'}
            if body.get('tools'):
                message = {'role': 'assistant', 'content': '', 'reasoning': 'It asks for a call.',
                           'tool_calls': [{'id': 'call_1', 'type': 'function', 'function': {
                               'name': body['tools'][0]['function']['name'], 'arguments': '{"word":"ok"}'}}]}
            return 'application/json', json.dumps({'choices': [{'index': 0, 'message': message}]})
        chunks = [{'choices': [{'index': 0, 'delta': {'role': 'assistant', 'content': 'Local reply.'}}]},
                  {'choices': [{'index': 0, 'delta': {}, 'finish_reason': 'stop'}],
                   'usage': {'prompt_tokens': 900, 'completion_tokens': 3, 'total_tokens': 903}}]
        return 'text/event-stream', ''.join('data: %s\n\n' % json.dumps(c) for c in chunks) + 'data: [DONE]\n\n'

    def answer():
        while True:
            connection, _ = listener.accept()
            head, _, body = receive(connection).partition(b'\r\n\r\n')
            head = head.decode()
            line = head.split('\r\n')[0]
            key = re.search(r'(?i)\r\nauthorization: *([^\r]*)', head)
            body = json.loads(body) if body else None
            seen['requests'].append((line, key and key.group(1), body))
            path = line.split()[1]
            kind, status = 'application/json', '200 OK'
            if not key or key.group(1) != 'Bearer sk-local':
                status, text = '401 Unauthorized', json.dumps({'error': 'unauthorized'})
            elif path == '/v1/models':
                text = json.dumps({'object': 'list', 'data': [{'id': m['name'], 'owned_by': 'library'}
                                                              for m in tags['models']]})
            elif path == '/api/version':
                text = json.dumps({'version': '0.40.16'})
            elif path == '/api/tags':
                text = json.dumps(tags)
            elif path == '/api/ps':
                loaded = [{'name': 'qwen3:1.7b', 'model': 'qwen3:1.7b', 'context_length': seen['window']}]
                text = json.dumps({'models': loaded if seen['loaded'] else []})
            elif path == '/v1/chat/completions':
                seen['loaded'] = True
                kind, text = chat(body)
            else:
                status, text = '404 Not Found', '{}'
            connection.sendall(('HTTP/1.1 %s\r\ncontent-type: %s\r\ncontent-length: %d\r\nconnection: close'
                                '\r\n\r\n%s' % (status, kind, len(text.encode()), text)).encode())
            connection.close()

    threading.Thread(target=answer, daemon=True).start()
    return '127.0.0.1:%d' % listener.getsockname()[1]


def local_models(read, until, send, output):
    shown, on_screen = full_screen(columns=80, rows=30)(read, output)
    models_file = os.path.join(local_home, 'scramjet', 'models.json')
    auth = os.path.join(local_home, 'scramjet', 'auth.json')
    on_screen('\u2500' * 20)
    send(b'/login\r')
    on_screen('Log in to  ')
    select_row(read, shown, send, 'Ollama, llama.cpp, vLLM', b'\x1b[B')
    on_screen('Models a runtime serves here or at an address you give')
    send(b'\r')
    # Runtimes answering at their default ports here, if any, come first; an address is last.
    on_screen('Another address\u2026')
    select_row(read, shown, send, 'Another address', b'\x1b[A')
    on_screen('A runtime elsewhere, or at another port: its address, as host:port')
    send(b'\r')
    on_screen('Runtime address (host:port)')
    send(local_runtime.encode() + b'\r')
    on_screen('http://%s asks for an API key' % local_runtime)
    send(b'sk-local\r')
    rows = on_screen('Ollama at http://%s' % local_runtime)
    assert '\u203a qwen3:1.7b' in rows and '  nomic-embed-text left out' in rows, rows
    on_screen("window known once loaded (the model's own: 40960); the check loads it; thinks")
    send(b'\x1b[B')
    on_screen('Left out: Ollama says it does not chat')
    send(b'\r')
    on_screen('nomic-embed-text is left out: Ollama says it does not chat')
    assert not any(line.startswith('POST') for line, _, _ in local_seen['requests']), local_seen
    send(b'\x1b[A\r')
    on_screen('\u2713 qwen3:1.7b called echo_word with {"word":"ok"}', either='Error:')
    on_screen('qwen3:1.7b thinks; its thinking level is sent as reasoning_effort, off as none')
    rows = on_screen('\u2713 Saved ollama/qwen3:1.7b in')
    words = ' '.join(' '.join(row.split()) for row in rows)
    assert '(window 32768 tokens); choose it in /model' in words, rows
    assert 'Warning' not in words, rows
    rows = on_screen('qwen3:1.7b \u2713 saved')
    # The check sent the tool, then asked it not to think.
    posts = [body for line, _, body in local_seen['requests'] if line.startswith('POST')]
    assert [bool(body.get('tools')) for body in posts] == [True, False], posts
    assert posts[1]['reasoning_effort'] == 'none', posts
    send(b'\x1b')
    on_screen('qwen3:1.7b \u2713 saved', gone=True)
    entry = json.load(open(models_file))['providers']['ollama']
    assert entry['baseUrl'] == 'http://%s/v1' % local_runtime and entry['runtime'] == 'ollama', entry
    assert [m['id'] for m in entry['models']] == ['qwen3:1.7b'], entry
    assert entry['models'][0]['contextWindow'] == 32768, entry
    assert json.load(open(auth))['ollama']['key'] == 'sk-local'
    # /login lists it under Local models, not as another provider taking a key.
    send(b'/login\r')
    rows = on_screen('Log in to  ')
    dialog = rows[[i for i, row in enumerate(rows) if row.startswith('Log in to  ')][-1]:]
    assert dialog[5:13] == ['  API keys', '    test', '    Anthropic', '    Google Gemini', '    OpenAI', '    OpenRouter', '', '  Local models'], dialog
    send(b'\x1b')
    on_screen('Log in to  ', gone=True)
    send(b'/model\r')
    on_screen('  ollama')
    select_row(read, shown, send, 'qwen3:1.7b', b'\x1b[B')
    send(b'\r')
    on_screen('Model set to (ollama) qwen3:1.7b')
    # Loaded again with another window since: the turn follows it, and says so.
    local_seen['window'] = 16384
    before = len(local_seen['requests'])
    send(b'hi\r')
    on_screen('Local reply.')
    words = ' '.join(' '.join(row.split()) for row in shown())
    assert 'Ollama serves qwen3:1.7b with a 16384-token window, not the 32768 saved for it' in words, shown()
    turn = [(line, key, body) for line, key, body in local_seen['requests'][before:] if body and body.get('stream')]
    assert len(turn) == 1 and turn[0][1] == 'Bearer sk-local' and turn[0][2]['model'] == 'qwen3:1.7b', turn
    # Removed: its entry and its key.
    send(b'/login\r')
    on_screen('Log in to  ')
    select_row(read, shown, send, 'Ollama, llama.cpp, vLLM', b'\x1b[B')
    send(b'\r')
    on_screen('Another address\u2026')
    select_row(read, shown, send, '\u2713 saved: 1 model', b'\x1b[A')
    send(b'\r')
    on_screen('Add or check a model of http://%s' % local_runtime)
    select_row(read, shown, send, 'Remove ollama and its models', b'\x1b[A')
    on_screen('Only from models.json; the runtime is left as it is')
    send(b'\r')
    on_screen('\u2713 Removed ollama from')
    assert 'ollama' not in json.load(open(models_file))['providers']
    assert 'ollama' not in json.load(open(auth))
    send(b'\x04')


local_home = config_home('local')
local_seen = {'requests': [], 'window': 32768, 'loaded': False}
local_runtime = serve_ollama(local_seen)
run([], local_models, variables={'XDG_CONFIG_HOME': local_home}, columns=80, rows=30)
# Later journeys count the output rates their own turns measured.
os.remove(os.path.join(work, 'state/scramjet/output-rates.json'))


def serve_copilot_models(ids):
    """Copilot's API over TLS for localhost (tests/tls), listing models of `ids`; returns its port
    and the request lines it took."""
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'tls')
    context.load_cert_chain(os.path.join(tls, 'localhost.pem'), os.path.join(tls, 'localhost.key'))
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(8)
    taken = []
    models = [{'id': id, 'supported_endpoints': ['/responses'],
               'capabilities': {'type': 'chat', 'supports': {'tool_calls': True}}} for id in ids]
    body = json.dumps({'data': models}).encode()

    def answer():
        while True:
            connection, _ = listener.accept()
            try:
                with context.wrap_socket(connection, server_side=True) as secure:
                    head = receive(secure).decode()
                    taken.append(head.split('\r\n')[0])
                    authorized = re.search(r'(?im)^authorization: (.*)\r$', head)
                    taken.append(authorized and authorized.group(1))
                    secure.sendall(b'HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n'
                                   b'content-length: %d\r\nconnection: close\r\n\r\n' % len(body) + body)
            except (ssl.SSLError, OSError):
                pass
    threading.Thread(target=answer, daemon=True).start()
    return listener.getsockname()[1], taken


def relisting_copilot(host, minutes, ids):
    """A Copilot login whose requests go to `host`, its list of `ids` read `minutes` ago."""
    os.makedirs(os.path.join(relisting_home, 'scramjet'), exist_ok=True)
    with open(os.path.join(relisting_home, 'scramjet', 'auth.json'), 'w') as file:
        json.dump({'github-copilot': {'type': 'oauth', 'refresh': 'gho', 'access': 'tid=1;proxy-ep=' + host,
                                      'expires': (time.time() + 3600) * 1000}}, file)
    listed = [{'id': id, 'supported_endpoints': ['/responses'],
               'capabilities': {'type': 'chat', 'supports': {'tool_calls': True}}} for id in ids]
    os.makedirs(os.path.dirname(relisted_models), exist_ok=True)
    with open(relisted_models, 'w') as file:
        json.dump({'fetched': (time.time() - minutes * 60) * 1000, 'data': listed}, file)


def relisted_at_start(read, until, send, output):
    shown, on_screen = full_screen(columns=80, rows=30)(read, output)
    # Twenty minutes old, the list is read again as the session starts, and the change is said.
    rows = on_screen('GitHub Copilot now offers grok-5 (/model)')
    at = rows.index(' GitHub Copilot now offers grok-5 (/model)')
    assert rows[at + 1] == ' GitHub Copilot no longer offers grok-4.6', rows
    send(b'/model\r')
    rows = on_screen('    grok-5')
    picked = rows[[row.startswith('Select model') for row in rows].index(True):]
    assert not any('grok-4.6' in row for row in picked), rows
    send(b'\x1b')
    on_screen('Select model', gone=True)
    send(b'\x04')


def relisting_fails(read, until, send, output):
    shown, on_screen = full_screen(columns=80, rows=30)(read, output)
    rows = on_screen("Warning: GitHub Copilot's models could not be read again, so those it listed")
    send(b'/model\r')
    on_screen('    grok-5')
    send(b'\x1b')
    on_screen('Select model', gone=True)
    send(b'\x04')


relisting_home, relisting_state = config_home('relisting'), os.path.join(work, 'relisting-state')
relisted_models = os.path.join(relisting_state, 'scramjet', 'logins', 'github-copilot.json')
in_relisting = {'XDG_CONFIG_HOME': relisting_home, 'XDG_STATE_HOME': relisting_state,
                'SSL_CERT_FILE': os.path.join(os.path.dirname(os.path.abspath(__file__)), 'tls', 'ca.pem')}
copilot_port, copilot_taken = serve_copilot_models(['gpt-6-luna', 'grok-5'])
relisting_copilot('localhost:%d' % copilot_port, 20, ['gpt-6-luna', 'grok-4.6'])
run([], relisted_at_start, variables=in_relisting, columns=80, rows=30)
assert copilot_taken == ['GET /models HTTP/1.1', 'Bearer tid=1;proxy-ep=localhost:%d' % copilot_port], copilot_taken
relisted = json.load(open(relisted_models))
assert [model['id'] for model in relisted['data']] == ['gpt-6-luna', 'grok-5'], relisted
assert time.time() * 1000 - relisted['fetched'] < 60_000, relisted
# Copilot out of reach: said, and the list kept.
relisting_copilot(closed, 20, ['gpt-6-luna', 'grok-5'])
run([], relisting_fails, variables=in_relisting, columns=80, rows=30)
assert [model['id'] for model in json.load(open(relisted_models))['data']] == ['gpt-6-luna', 'grok-5']


changing_home = config_home('changing')
seen_keys = os.path.join(work, 'seen-keys.json')
keys_edit = os.path.join(work, 'keys-edit.sh')
with open(keys_edit, 'w') as script_file:
    script_file.write('#!/bin/sh\ncp "$1" %s\nprintf \'{"app.exit": "ctrl+x", "app.bogus": "f1"}\\n\' > "$1"\n'
                      % seen_keys)
os.chmod(keys_edit, 0o755)
run([], changed_keys, serve_replies([(['Reply one.'], 'Reply one.')]),
    variables={'XDG_CONFIG_HOME': changing_home, 'VISUAL': keys_edit}, columns=80, rows=30)
run([], running_counts_seconds, calling)
run([], running_shows_output, talking)
run([], final_texts_replace_lost_deltas, replies)
run([], calls_running_together_show_at_once, serve_items([
    [tool_call('call_1', 'bash', {'command': 'echo one-$((0+1)); sleep 2; echo one-$((1+1))'}),
     tool_call('call_2', 'bash', {'command': 'echo two-$((0+1)); sleep 4; echo two-$((1+1))'})],
    [message('Both ended.')]]))
run_in_shell(suspend_in_shell, talking, variables={'XDG_CONFIG_HOME': suspending})


def printing_in_background(read, until, send, output):
    mark = until(b'Waiting for reply')
    send(b'\x1a')
    mark = until(b'Stopped', mark)
    send(b'bg\r')
    mark = until(b'$ ', until(b'bg', mark))
    # The shell has the terminal as it left it, and the turn goes on without it.
    send(SAME_MODE)
    mark = until(b'restored-42', mark)
    send(b'jobs\r')
    mark = until(b'Running', mark)
    read(1.5)
    assert b'Waiting for reply' not in output[mark:], 'the status line drawn over the shell'
    background_gate.set()
    mark = until(b'Answered in the background.', mark)
    send(b'echo after-$((2+3))\r')
    mark = until(b'after-5', mark)
    send(SAME_MODE)
    until(b'restored-42', mark)
    assert b'tty output' not in output, bytes(output[-2000:])


def rewriting_after_a_stop(read, until, send, output):
    mark = until(b' of the')
    send(b'\x1a')
    mark = until(b'Stopped', mark)
    send(b'echo shell-$((2+4))\r')
    mark = until(b'shell-6', mark)
    send(b'fg\r')
    mark = until(b'fg', mark)
    read(.3)
    rewrite_gate.set()
    mark = until(b'The start of the reply.', mark)
    # The shell's lines are below the streamed text now: rewinding over them would erase them.
    assert not re.search(rb'\x1b\[\d+A\x1b\[J', output), bytes(output[-2000:])
    until(b'$ ', mark)


def rewriting_in_place(read, until, send, output):
    mark = until(b' of the')
    rewrite_gate.set()
    until(b'The start of the reply.', mark)
    assert re.search(rb'\x1b\[\d+A\x1b\[J', output), bytes(output[-2000:])
    until(b'$ ', mark)


rewrite_gate = threading.Event()
run_in_shell(rewriting_in_place, serve_replies([([' of the reply.'], 'The start of the reply.')], gate=rewrite_gate),
             '-p go')
rewrite_gate = threading.Event()
run_in_shell(rewriting_after_a_stop, serve_replies([([' of the reply.'], 'The start of the reply.')], gate=rewrite_gate),
             '-p go')

background_gate = threading.Event()
run_in_shell(printing_in_background, serve_items([[message('Answered in the background.')]], gate=background_gate),
             '-p go')

BUSY, IDLE = b'\x1b]9;4;3\x07', b'\x1b]9;4;0;\x07'


def progress_told(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Slept.')
    ended(read, output)
    # Told again each second of the 2.5 s call, then cleared once the turn ended.
    assert output.count(BUSY) >= 3, output.count(BUSY)
    assert output.rfind(IDLE) > output.rfind(BUSY), bytes(output[-300:])
    send(b'x')
    read(1.5)
    assert output.rfind(IDLE) > output.rfind(BUSY), 'told busy with no turn'
    send(b'\x7f\x04')


def progress_quiet(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Slept.')
    ended(read, output)
    send(b'\x04')


sleeping = [[tool_call('call_1', 'bash', {'command': 'sleep 2.5'})], [message('Slept.')]]
progress_home = config_home('progress', '{"terminal": {"showTerminalProgress": true}}')
run([], progress_told, serve_items(sleeping), variables={'XDG_CONFIG_HOME': progress_home})
assert b'\x1b]9;4' not in run([], progress_quiet, serve_items(sleeping))


def progress_waits(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Go on?')
    read(0.3)
    asked = len(output)
    assert BUSY in output and output.rfind(IDLE) > output.rfind(BUSY), 'still busy at the question'
    read(2.5)
    assert BUSY not in output[asked:], 'told busy while waiting for the user'
    send(b'\r')
    on_screen('Went on.')
    ended(read, output)
    assert BUSY in output[asked:], 'not told busy again once answered'
    assert output.rfind(IDLE) > output.rfind(BUSY), bytes(output[-300:])
    send(b'\x04')


# On by default in Windows Terminal, and off there when the setting says so.
waiting = [[tool_call('call_1', 'bash', {'command': 'sleep 1.2'})],
           [tool_call('call_2', 'get_scramjet_user_input', {
               'type': 'select', 'message': 'Go on?',
               'options': [{'value': 'yes', 'label': 'Yes'}, {'value': 'no', 'label': 'No'}]})],
           [tool_call('call_3', 'bash', {'command': 'sleep 1.2'})], [message('Went on.')]]
run([], progress_waits, serve_items(waiting),
    variables={'XDG_CONFIG_HOME': config_home('progress-default'), 'WT_SESSION': 'test'})
progress_off = config_home('progress-off', '{"terminal": {"showTerminalProgress": false}}')
assert b'\x1b]9;4' not in run([], progress_quiet, serve_items(sleeping),
                               variables={'XDG_CONFIG_HOME': progress_off, 'WT_SESSION': 'test'})


def reply_then_exit(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('line 40')
    ended(read, output)
    send(b'\x04')


def after_screen(output):
    """What reaches the terminal's own screen after the full screen is left, without styles."""
    rest = bytes(output[output.rfind(b'\x1b[?1049l'):]).decode()
    return re.sub(r'\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07', '', rest)


long_reply = '\n\n'.join('line %d' % number for number in range(1, 41))
retain_home = config_home('retain', '{"retainTranscriptOnExit": true}')
retained = after_screen(run([], reply_then_exit, serve_replies([([long_reply], long_reply)]),
                            variables={'XDG_CONFIG_HOME': retain_home}))
# The whole conversation, its start long scrolled off the screen, then the prompt's rule.
rows = [row.strip() for row in retained.split('\r\n')]
order = [rows.index(text) for text in ('\u203a go', 'line 1', 'line 40')]
assert order == sorted(order), rows
assert any(re.fullmatch('\u2500{20,}', row) for row in rows[order[-1]:]), rows
assert retained.endswith('\r\n'), retained
assert 'line 1' not in after_screen(run([], reply_then_exit, serve_replies([([long_reply], long_reply)])))


def new_session(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'one\r')
    on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    send(b'/clear\r')
    # The screen scramjet opens with: the banner, without the session's path.
    rows = on_screen(' \u203a one', gone=True)
    text = '\n'.join(rows)
    assert 'scramjet v' in text and 'cannot connect' not in text, rows
    assert 'New session started' not in text and '.jsonl' not in text, rows
    send(b'two\r')
    on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    # Up recalls the prompts of the session before too.
    send(b'\x1b[A\x1b[A')
    ending(read, output, ['> one'])
    send(b'\x03\x04')


def completes_paths_and_commands(read, until, send, output):
    os.makedirs(os.path.join(project, 'completion'))
    for name in ['alpha-file', 'alpine-file', 'unique-file']:
        open(os.path.join(project, 'completion', name), 'w').close()
    open(os.path.join(project, 'notes.txt'), 'w').close()
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # Several entries are listed; Down and Tab insert the second one.
    send(b'see comp\t')
    ending(read, output, ['> see completion/'])
    send(b'al\t')
    ending(read, output, ['> see completion/al', '\u2192 alpha-file', '  alpine-file'])
    send(b'\x1b[B')
    ending(read, output, ['\u2192 alpine-file'])
    send(b'\t')
    ending(read, output, ['> see completion/alpine-file'])
    # The list follows what is typed, and Enter inserts without sending.
    send(b' and completion/\t')
    on_screen('  unique-file')
    send(b'u')
    ending(read, output, ['\u2192 unique-file'])
    send(b'\r')
    ending(read, output, ['> see completion/alpine-file and completion/unique-file'])
    send(b'\r')
    on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    # `/autopilot`'s argument is completed too, and Enter puts it in without sending it.
    send(b'/autopilot s')
    ending(read, output, ['> /autopilot s', '\u2192 status'])
    send(b'\r')
    ending(read, output, ['> /autopilot status'])
    send(b'\r')
    on_screen('Autopilot is off')
    # Commands are listed as soon as `/` starts the prompt, the built-in scramjet set's among
    # them; Escape closes the list.
    send(b'/')
    on_screen('(1/38)')
    send(b'mdl')
    on_screen('\u2192 /model')
    # On an empty prompt Tab lists the project; the Escape that closes the list does not count
    # toward the double Escape that opens the tree.
    send(b'\x03\t')
    on_screen('\u2192 completion/')
    send(b'\x1b')
    read(.1)
    send(b'\x1b')
    read(.7)
    assert 'Session Tree' not in '\n'.join(shown()), shown()
    # Enter on a command inserts and sends it.
    send(b'/exi\r')


def completes_file_references(read, until, send, output):
    os.makedirs(os.path.join(project, 'references', 'deep'))
    open(os.path.join(project, 'references', 'deep', 'target-file.rs'), 'w').close()
    open(os.path.join(project, 'references', 'some notes.md'), 'w').close()
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # An `@` word lists the entries fd finds anywhere in the project, with their paths.
    send(b'look at @target')
    rows = on_screen('\u2192 target-file.rs')
    assert 'references/deep/' in rows[-1], rows
    send(b'\t')
    ending(read, output, ['> look at @references/deep/target-file.rs'])
    # A directory is put in without a space, and its entries are looked for next; a name with
    # a space is quoted.
    send(b' @refer')
    on_screen('\u2192 references/')
    send(b'\r')
    on_screen('@references/')
    send(b'so')
    on_screen('\u2192 some notes.md')
    send(b'\t')
    on_screen('@"references/some notes.md"')
    # Typed after `=`, the word is looked for on Tab, and a single entry is put in at once.
    send(b'\x03x=@target-f')
    read(.3)
    assert '\u2192' not in '\n'.join(shown()), shown()
    send(b'\t')
    ending(read, output, ['> x=@references/deep/target-file.rs'])
    send(b'\x03\x04')


def bang_commands(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'!echo hi; exit 3\r')
    rows = on_screen(' (exit 3)')
    rule = '\u2500' * 20
    assert re.search(rule + '+\n \\$ echo hi; exit 3\n\n hi\n\n \\(exit 3\\)\n' + rule, '\n'.join(rows)), rows
    # Scramjet's colors: green rules and command, dim output, the exit code red (scramjet-dark's).
    assert b'\x1b[1;38;2;63;216;138m$ echo hi; exit 3' in output, output
    assert b'\x1b[38;2;255;95;109m(exit 3)' in output, output
    send(b'!!echo secret\r')
    on_screen(' secret')
    send(b'!sleep 30\r')
    on_screen('Running 1s')
    send(b'\x03')
    on_screen(' (cancelled)')
    send(b'\x1b[A\x1b[A')
    ending(read, output, ['> !!echo secret'])
    send(b'\x03\x04')


def failed_after_bang(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen(' secret')
    # The prompt Ctrl+C cleared as the session was left comes back with it.
    ending(read, output, ['> !!echo secret'])
    send(b'\x03hello\r')
    on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    send(b'\x03\x04')


def resumed_bang_and_error(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    rows = '\n'.join(on_screen('Error: provider: test/gpt-6-luna: cannot connect'))
    assert ' $ echo secret\n\n secret\n' in rows and ' \u203a hello\n\n\n Error: provider: test/gpt-6-luna: cannot connect' in rows, rows
    send(b'\x03\x04')


def edited_in_editor(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'draft')
    on_screen('> draft')
    send(b'\x07')
    ending(read, output, ['> edited', '  line two'])
    send(b'\r')
    on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    send(b'\x04')


def terminated_in_editor(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'draft')
    on_screen('> draft')
    send(b'\x07')
    end = time.monotonic() + 10
    while not glob.glob(os.path.join(scratch, '*.pid')):
        assert time.monotonic() < end, os.listdir(scratch)
        read(.05)


def kept_when_editor_fails(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'kept')
    on_screen('> kept')
    mark = len(output)
    send(b'\x07')
    until(b'\x1b[?1049h', mark)
    read(.3)
    ending(read, output, ['> kept'])
    assert 'lost' not in '\n'.join(shown()), shown()
    send(b'\x15\x04')


def editor_cannot_start(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'kept')
    on_screen('> kept')
    send(b'\x07')
    # Wrapped on the status line, above the editor.
    ending(read, output, ['cannot start /nonexistent/scramjet-editor: No such file or',
                          'directory (os error 2)', '\u2500' * 59, '> kept'])
    send(b'\x15\x04')


def no_editor_configured(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'kept')
    on_screen('> kept')
    send(b'\x07')
    ending(read, output, ['No editor configured. Set $VISUAL or $EDITOR environment', 'variable.',
                          '\u2500' * 59, '> kept'])
    send(b'\x15\x04')


def fork_session(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'first\r')
    on_screen('Reply one.')
    send(b'second\r')
    on_screen('Reply two.')
    # The selector starts at the last prompt; Escape leaves it as it was.
    send(b'/fork\r')
    rows = on_screen('Fork from message')
    assert '\u203a second' in rows, rows
    send(b'\x1b')
    ending(read, output, EMPTY)
    send(b'/fork 3\r')
    on_screen('Error: no message numbered 3 (/fork lists them)')
    send(b'/fork\r')
    on_screen('Fork from message')
    send(b'\x1b[B')
    on_screen('\n\u203a first')
    send(b'\x1b[A')
    on_screen('\n\u203a second')
    send(b'\r')
    # The conversation before the second prompt is shown, then that prompt waits in the editor.
    rows = on_screen('\u2713 Forked to new session \u00b7 gpt-6-luna \u00b7 thinking medium')
    text = '\n'.join(rows)
    assert ' \u203a first\n\n\n Reply one.\n' in text and 'Reply two.' not in text, text
    ending(read, output, ['> second'])
    send(b' again\r')
    on_screen('Reply three.')
    # The fork is the current session, under the original, at which the selector starts.
    send(b'/resume\r')
    rows = on_screen('Resume session')
    at = rows.index('\u203a first (4 items, now)')
    assert rows[at + 1] == '     \u2514\u2500 first (4 items, now) \u2713', rows
    send(b'\r')
    rows = on_screen('\u2713 Resumed session \u00b7 gpt-6-luna')
    assert ' Reply two.' in rows, rows
    send(b'/model\r')
    rows = on_screen('Select model')
    assert '\u203a   gpt-6-luna \u2713' in rows, rows
    send(b'\x1b[B\r')
    on_screen('\u2713 Model set to claude-haiku-5-5')
    # A fork before the first prompt, quit before anything is said in it, is not kept.
    send(b'/fork\r')
    on_screen('Fork from message')
    send(b'\x1b[B')
    on_screen('\u203a first')
    send(b'\r')
    on_screen('\u2713 Forked to new session \u00b7 claude-haiku-5-5')
    ending(read, output, ['> first'])
    send(b'\x15\x04')


def clone_session(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/clone\r')
    on_screen('Nothing to clone yet')
    send(b'first\r')
    on_screen('Reply one.')
    send(b'/name Work\r')
    on_screen('Session name set: Work')
    send(b'/branch\r')
    # The conversation is shown again as it was, in the new session.
    rows = on_screen('\u2713 Cloned to new session \u00b7 gpt-6-luna \u00b7 thinking medium')
    text = '\n'.join(rows)
    assert ' \u203a first\n\n\n Reply one.\n' in text and 'Session name set' not in text, text
    ending(read, output, EMPTY)
    send(b'second\r')
    on_screen('Reply two.')
    # The clone, with the name, is under the original, which has kept only the first exchange.
    send(b'/resume\r')
    rows = on_screen('Resume session')
    at = rows.index('\u203a Work (2 items, now)')
    assert rows[at + 1] == '     \u2514\u2500 Work (4 items, now) \u2713', rows
    send(b'\r')
    rows = on_screen('\u2713 Resumed session \u00b7 gpt-6-luna')
    assert ' Reply one.' in rows and 'Reply two.' not in '\n'.join(rows), rows
    # As Claude Code's `/branch [name]`, a name given names the new session.
    send(b'/branch Other try\r')
    on_screen('Session name set: Other try')
    send(b'/resume\r')
    rows = on_screen('Resume session')
    assert 'Other try (2 items, now) \u2713' in '\n'.join(rows), rows
    send(b'\x1b')
    ending(read, output, EMPTY)
    send(b'\x04')


def tree_session(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'first\r')
    on_screen('Reply one.')
    send(b'second\r')
    on_screen('Reply two.')
    # The tree starts at the current entry, with its path marked.
    send(b'/tree\r')
    rows = on_screen('Session Tree')
    text = '\n'.join(rows)
    for row in ['\u2022 user: first', '\u2022 assistant: Reply one.', '\u2022 user: second', '\u203a \u2022 assistant: Reply two.']:
        assert row in text, (row, text)
    send(b'\r')
    on_screen('Already at this point')
    send(b'/tree\r')
    on_screen('Session Tree')
    send(b'\x1b[A')
    on_screen('\u203a \u2022 user: second')
    # Shift+P asks for instructions; Escape there goes back to the tree at the same row.
    send(b'P')
    on_screen('Custom summarization instructions')
    send(b'\x1b')
    on_screen('Session Tree')
    on_screen('\u203a \u2022 user: second')
    send(b'P')
    on_screen('Custom summarization instructions')
    # As in Scramjet, Enter without instructions gives the default summary.
    send(b'\r')
    # The conversation before that prompt is shown again with the summary, and the prompt waits in
    # the editor.
    rows = on_screen('\u2713 Navigated to selected point')
    text = '\n'.join(rows)
    for expected in [' \u203a first\n\n\n Reply one.', 'Summary of that exploration:', 'The branch said two.']:
        assert expected in text, (expected, text)
    assert 'Reply two.' not in text, text
    ending(read, output, ['> second'])
    send(b' again\r')
    on_screen('Reply three.')
    send(b'/tree\r')
    rows = on_screen('Session Tree')
    text = '\n'.join(rows)
    for row in ['\u2022 assistant: Reply one.',
                '\u251c\u229f \u2022 [branch summary]: The user explored a different',
                '\u2502     \u2022 user: second again', '\u2022 assistant: Reply three.',
                '\u2514\u229f user: second', '      assistant: Reply two.', '(5/7)']:
        assert row in text, (row, text)
    # As Scramjet's tree, Ctrl+U shows only the prompts, each under the one before it, with the
    # current entry's nearest shown ancestor selected and the filter named; Ctrl+O and Ctrl+T,
    # which the screen otherwise takes, choose filters too.
    send(b'\x15')
    rows = on_screen('(2/3) [user]')
    text = '\n'.join(rows[next(at for at, row in enumerate(rows) if 'Session Tree' in row):])
    for row in ['\u2022 user: first', '\u203a \u251c\u2500 \u2022 user: second again',
                '\u2514\u2500 user: second']:
        assert row in text, (row, text)
    assert 'Reply' not in text, text
    send(b'\x0f')
    on_screen('(0/0) [labeled]')
    send(b'\x0f')
    on_screen('[all]')
    send(b'\x14')
    on_screen('[no-tools]')
    send(b'\x04')
    on_screen('(4/7)')
    # Typing searches; Escape clears the query before it cancels.
    send(b'AGAIN')
    rows = on_screen('(1/1)')
    assert '\u203a \u2022 user: second again' in rows, rows
    send(b'\x1b')
    on_screen('(4/7)')
    # Ctrl+Left goes up to where the branch starts, then folds it.
    send(b'\x1b[1;5D')
    on_screen('(3/7)')
    send(b'\x1b[1;5D')
    rows = on_screen('(3/5)')
    assert '\u203a \u251c\u229e \u2022 [branch summary]: The user explored a different' in '\n'.join(rows), rows
    send(b'\x1b[1;5C')
    on_screen('(3/7)')
    # As in Scramjet, Shift+L labels the entry, the list showing again after the label is given,
    # Ctrl+L shows the labeled entries only, and Shift+T when they were labeled.
    send(b'L')
    on_screen('Label (empty to remove)')
    send(b'checkpoint\r')
    rows = on_screen('(3/7)')
    assert '\u203a \u251c\u229f \u2022 [checkpoint] [branch summary]: The user explored' in '\n'.join(rows), rows
    send(b'\x0c')
    rows = on_screen('(1/1) [labeled]')
    send(b'T')
    rows = on_screen('(1/1) [labeled] [+label time]')
    assert re.search(r'\u203a \u2022 \[checkpoint\] \d\d:\d\d \[branch summary\]', '\n'.join(rows)), rows
    send(b'\x0c')
    on_screen('(3/7) [+label time]')
    # Escape in the label's dialog leaves it as it was.
    send(b'L')
    on_screen('Label (empty to remove)')
    send(b'\x1b')
    rows = on_screen('(3/7) [+label time]')
    assert '[checkpoint]' in '\n'.join(rows), rows
    send(b'\x1b')
    ending(read, output, EMPTY)
    # As in Scramjet, Escape twice within half a second on an empty prompt opens the tree in the
    # prompt's place, and cancelling it shows the prompt again.
    send(b'\x1b')
    read(.1)
    send(b'\x1b')
    on_screen('Session Tree')
    send(b'\x1b')
    ending(read, output, EMPTY)
    # Too slow, or with text in the prompt, Escape does nothing.
    send(b'\x1b')
    read(.7)
    send(b'\x1b')
    read(.3)
    send(b'  x\x1b')
    read(.1)
    send(b'\x1b')
    read(.3)
    assert 'Session Tree' not in '\n'.join(shown()), shown()
    send(b'\x03')
    send(b'/tree 9\r')
    on_screen('Error: no entry numbered 9 (/tree lists them)')
    send(b'\x04')


known = set(session_files())
run(['--retries', '0'], new_session)
started = sorted(set(session_files()) - known)
prompts = [[item['content'] for item in map(json.loads, open(path)) if item.get('role') == 'user'] for path in started]
assert prompts == [['one'], ['two']], prompts
known = set(session_files())
run(['--retries', '0'], completes_paths_and_commands)
(completed,) = set(session_files()) - known
prompts = [item['content'] for item in map(json.loads, open(completed)) if item.get('role') == 'user']
assert prompts == ['see completion/alpine-file and completion/unique-file'], prompts
run([], completes_file_references)
known = set(session_files())
run([], bang_commands)
(ran,) = set(session_files()) - known
items = [item for item in map(json.loads, open(ran)) if item.get('role') == 'user']
assert [item['_scramjet_typed'] for item in items] == ['!echo hi; exit 3', '!sleep 30'], items
assert items[1]['content'] == 'Ran `sleep 30`\n(no output)\n\n(command cancelled)', items
# As Scramjet's `!!`, saved to be shown on a resume, outside the conversation the model gets.
excluded = [item for item in map(json.loads, open(ran)) if item.get('type') == 'bang_excluded']
assert excluded == [{'type': 'bang_excluded', 'command': 'echo secret', 'output': 'secret\n'}], excluded
# A turn's error is saved too, and both are shown again on a resume.
run(['--retries', '0', '--session', ran], failed_after_bang)
stopped = [item for item in map(json.loads, open(ran)) if item.get('type') == 'turn_stopped']
assert len(stopped) == 1 and stopped[0]['error'].startswith('provider: test/gpt-6-luna: cannot connect'), stopped
run(['--session', ran], resumed_bang_and_error)


def draft_left(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'keep this prompt')
    ending(read, output, ['> keep this prompt'])
    # Ctrl+C clears it, and twice more exits: the draft kept is the one cleared.
    send(b'\x03')
    ending(read, output, EMPTY)
    send(b'\x03')
    on_screen('Ctrl+C again')
    send(b'\x03')


def draft_back(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    ending(read, output, ['> keep this prompt'])
    # Its undo steps came with it.
    send(b'\x1f')
    ending(read, output, ['> keep this'])
    # What is typed just before a hangup is kept too, and what undo took back, for redo.
    send(b' and more')
    ending(read, output, ['> keep this and more'])
    send(b'\x1f')
    ending(read, output, ['> keep this and'])


def draft_sent(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    ending(read, output, ['> keep this and'])
    send(b'\x1e')
    ending(read, output, ['> keep this and more'])
    send(b'\r')
    on_screen('Error: provider: test/gpt-6-luna: cannot connect')
    send(b'\x04')


def draft_for_resume(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'left for /resume')
    ending(read, output, ['> left for /resume'])
    send(b'\x03\x04')


def draft_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # In a new session, `/resume` brings back the prompt left in the one resumed.
    send(b'/resume\r')
    on_screen('Resume session')
    send(b'\r')
    on_screen('\u2713 Resumed session')
    ending(read, output, ['> left for /resume'])
    send(b'\x15\x04')


# A prompt left unsent in a session never written goes on with `--continue`, as a session would.
drafted_state = os.path.join(work, 'drafted-state')
in_drafted = {'XDG_STATE_HOME': drafted_state}
run([], draft_left, variables=in_drafted)
drafted = glob.glob(os.path.join(drafted_state, 'scramjet', 'drafts', '*', '*.json'))
assert len(drafted) == 1 and not glob.glob(os.path.join(drafted_state, 'scramjet', 'sessions', '*', '*.jsonl'))
assert stat.S_IMODE(os.stat(drafted[0]).st_mode) == 0o600, drafted
assert json.load(open(drafted[0]))['text'] == 'keep this prompt', drafted
run(['--continue'], draft_back, variables=in_drafted, status=129, signal=signal.SIGHUP)
run(['--continue', '--retries', '0'], draft_sent, variables=in_drafted)
assert not os.path.exists(drafted[0]), 'a prompt sent is no longer kept'
(written,) = glob.glob(os.path.join(drafted_state, 'scramjet', 'sessions', '*', '*.jsonl'))
stem = lambda path: os.path.basename(path).split('.')[0]
assert stem(written) == stem(drafted[0]), (written, drafted)
prompts = [item['content'] for item in map(json.loads, open(written)) if item.get('role') == 'user']
assert prompts == ['keep this and more'], prompts
run(['--continue'], draft_for_resume, variables=in_drafted)
run([], draft_resumed, variables=in_drafted)
known = set(session_files())
run(['--retries', '0'], edited_in_editor,
    variables={'VISUAL': edit_script + ' --wait', 'EDITOR': failing_script, 'TMPDIR': scratch})
(edited,) = set(session_files()) - known
prompts = [item['content'] for item in map(json.loads, open(edited)) if item.get('role') == 'user']
assert prompts == ['edited\nline two'], prompts
assert os.listdir(scratch) == [], os.listdir(scratch)
run([], kept_when_editor_fails, variables={'EDITOR': failing_script, 'TMPDIR': scratch})
# SIGTERM while the editor has the terminal passes on to it and waits for it, rather than leaving
# it to stop in the background at its next read; its prompt's file is removed, as after an edit.
run([], terminated_in_editor, variables={'VISUAL': waiting_script, 'TMPDIR': scratch}, status=143,
    signal=signal.SIGTERM)
(pid_file,) = glob.glob(os.path.join(scratch, '*.pid'))
prompt_file = pid_file[:-len('.pid')]
assert open(prompt_file + '.term').read() == 'term\n', os.listdir(scratch)
assert not os.path.exists(prompt_file), os.listdir(scratch)
assert not os.path.exists('/proc/' + open(pid_file).read().strip()), 'the editor still runs'
for left in (pid_file, prompt_file + '.term'):
    os.remove(left)
run([], editor_cannot_start, variables={'VISUAL': '/nonexistent/scramjet-editor', 'TMPDIR': scratch})
run([], no_editor_configured)
assert os.listdir(scratch) == [], os.listdir(scratch)
known = set(session_files())
run([], fork_session, forking, variables={'XDG_CONFIG_HOME': config_home('fork-session')})
started = sorted(set(session_files()) - known)
prompts = [[item['content'] for item in map(json.loads, open(path)) if item.get('role') == 'user'] for path in started]
assert prompts == [['first', 'second'], ['first', 'second again']], prompts
assert json.loads(open(started[0]).readlines()[-1]) == {'type': 'model_change', 'model': 'test/claude-haiku-5-5'}
known = set(session_files())
run([], clone_session, serve_replies([(['Reply one.'], 'Reply one.'), (['Reply two.'], 'Reply two.')]))
started = sorted(set(session_files()) - known)
prompts = [[item['content'] for item in map(json.loads, open(path)) if item.get('role') == 'user'] for path in started]
assert prompts == [['first'], ['first', 'second'], ['first']], prompts
assert [json.loads(open(path).readline()).get('parentSession') for path in started[1:]] == [started[0]] * 2
known = set(session_files())
branching = serve_replies([(['Reply one.'], 'Reply one.'), (['Reply two.'], 'Reply two.'),
                           (['The branch said two.'], 'The branch said two.'),
                           (['Reply three.'], 'Reply three.')])
run([], tree_session, branching)
(branched,) = set(session_files()) - known
lines = [json.loads(line) for line in open(branched)]
assert {'type': 'branch', 'parent': 4} in lines, lines
(summary,) = [line['summary'] for line in lines if line.get('type') == 'branch_summary']
assert summary.startswith('The user explored a different conversation branch before returning here.\n'), summary
assert summary.endswith('\n\nThe branch said two.'), summary
prompts = [item['content'] for item in lines if item.get('role') == 'user']
assert prompts == ['first', 'second', 'second again'], prompts
(label,) = [line for line in lines if line.get('type') == 'label']
assert label['label'] == 'checkpoint' and lines[label['target']]['type'] == 'branch_summary', label


def shift_tab_cycles_effort(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    footer_shows(read, output, [project, stats('0', 'gpt-6-luna \u2022 medium')])
    send(b'\x1b[Z')
    # The footer says so, and nothing else does.
    rows = footer_shows(read, output, [project, stats('0', 'gpt-6-luna \u2022 high')])
    assert shown()[-3:] == ['', '\u2500' * 59, '>'], shown()
    # Inside a prompt it keeps the text and the cursor.
    send(b'ab\x1b[D\x1b[Z')
    footer_ends(read, output, 'gpt-6-luna \u2022 xhigh')
    send(b'X\r')
    on_screen('Reply.')
    ended(read, output)
    # The reply reported no tokens: how full the context is, is not known.
    footer_shows(read, output, [project, stats('', 'gpt-6-luna \u2022 xhigh')])
    send(b'\x04')


def started_at(level):
    """Checks the effort level the session starts at, on the footer."""
    def check(read, until, send, output):
        shown, on_screen = full_screen()(read, output)
        on_screen('\u2500' * 20)
        footer_ends(read, output, 'gpt-6-luna \u2022 ' + ('thinking off' if level == 'off' else level))
        send(b'\x04')
    return check


class Footer:
    """What a step of `starts_with` waits for the footer's second row to end with."""
    def __init__(self, end):
        self.end = end


def starts_with(model, steps=(), notices=(), columns=60):
    """Checks the model the session starts with, on the footer (`model`, then its effort if it has
    one), and `notices` above it; then
    sends each step's keys and waits for its text, or the footer's end (`Footer`), or a moment
    without one, before quitting."""
    def check(read, until, send, output):
        shown, on_screen = full_screen(columns)(read, output)
        rows = on_screen('\u2500' * 20)
        footer_ends(read, output, re.compile(' %s( \u2022 .+)?' % re.escape(model)), columns)
        rows = shown()
        for notice in notices:
            assert ' ' + notice in rows, rows
        for keys, said in steps:
            send(keys)
            if isinstance(said, Footer):
                footer_ends(read, output, said.end, columns)
            elif said:
                on_screen(said)
            else:
                # An Escape and a key right after it would be one Alt key.
                read(.3)
        send(b'\x04')
    return check


def started_without_thinking(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    footer_ends(read, output, ' gpt-6-luna')
    send(b'\x1b[Z')
    rows = on_screen('Current model does not support thinking')
    # Above the editor, until it goes by itself a few seconds later.
    assert rows[-3:] == ['Current model does not support thinking', '\u2500' * 59, '>'], rows
    started = time.monotonic()
    on_screen('Current model does not support thinking', gone=True)
    assert 2.5 < time.monotonic() - started < 4, time.monotonic() - started
    send(b'\x04')


def shift_tab_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    footer_ends(read, output, 'gpt-6-luna \u2022 xhigh')
    send(b'\x1b[Z')
    footer_ends(read, output, 'gpt-6-luna \u2022 max')
    send(b'\x04')


def ctrl_p_cycles_models(read, until, send, output):
    shown, on_screen = full_screen(columns=80)(read, output)
    rows = on_screen('\u2500' * 20)
    # A new session starts with the first model in the scope, at the effort its pattern sets.
    footer_ends(read, output, 'gpt-6-terra \u2022 high', columns=80)
    assert 'settings: enabledModels: no models match pattern "nothing"' in '\n'.join(rows), rows
    once_ready(read, send, shown, b'\x10',
               lambda: (Screen(output, 80, 24).footer() or ['', ''])[1].endswith('gpt-6-luna \u2022 low'))
    footer_shows(read, output, [project, stats('0', 'gpt-6-luna \u2022 low', 80)], columns=80)
    assert 'Switched' not in '\n'.join(shown()), shown()
    # Shift+Ctrl+P, as a terminal reporting modified keys sends it, goes back.
    send(b'\x1b[112;6u')
    footer_shows(read, output, [project, stats('0', 'gpt-6-terra \u2022 high', 80)], columns=80)
    # During a turn, the next request goes to the next model, as the footer says once it starts.
    send(b'go\r')
    on_screen('Running 1s')
    send(b'\x10')
    on_screen('The model changes before the next request')
    footer_shows(read, output, [project, stats('', 'gpt-6-luna \u2022 low', 80)], columns=80)
    on_screen('Switched.')
    ended(read, output, columns=80)
    send(b'\x04')


switch_gate = threading.Event()


def agent_switches_the_model(read, until, send, output):
    shown, on_screen = full_screen(columns=80)(read, output)
    on_screen('\u2500' * 20)
    footer_shows(read, output, [project, stats('0', 'gpt-6-luna \u2022 medium', 80)], columns=80)
    send(b'go\r')
    on_screen('Switched to GPT-6 Terra (ID: gpt-6-terra, provider: openai).')
    # While its next request runs, the footer names the new model at its level nearest
    # the one set, and Shift+Tab cycles its levels.
    footer_shows(read, output, [project, stats('', 'gpt-6-terra \u2022 high', 80)], columns=80)
    send(b'\x1b[Z')
    footer_shows(read, output, [project, stats('', 'gpt-6-terra \u2022 low', 80)], columns=80)
    assert 'Terra replied.' not in '\n'.join(shown()), shown()
    switch_gate.set()
    on_screen('Terra replied.')
    ended(read, output, columns=80)
    footer_shows(read, output, [project, stats('', 'gpt-6-terra \u2022 low', 80)], columns=80)
    send(b'\x04')


def ctrl_p_in_a_scope_of_one(read, until, send, output):
    shown, on_screen = full_screen(columns=80)(read, output)
    rows = on_screen('\u2500' * 20)
    footer_ends(read, output, 'gpt-6-terra \u2022 medium', columns=80)
    assert '--models: no models match pattern "x"' in '\n'.join(rows), rows
    once_ready(read, send, shown, b'\x10', lambda: 'Only one model in scope' in '\n'.join(shown()))
    send(b'\x04')


def scoped_models_list(read, until, send, output):
    shown, on_screen = full_screen(columns=80)(read, output)
    on_screen('\u2500' * 20)
    send(b'/scoped-models\r')
    rows = on_screen('Models for Ctrl+P')
    text = '\n'.join(rows)
    assert '\u203a gpt-6-luna [openai]\n  gpt-6-terra [openai]\n  claude-haiku-5-5 [anthropic]' in text, text
    assert 'GPT-6 Luna \u00b7 all on' in text, text
    # With all on, Enter leaves only the selected one on, which goes first and stays selected.
    send(b'\x1b[B\r')
    rows = on_screen('GPT-6 Terra \u00b7 1 of 3 on, for this session until Ctrl+S saves them')
    text = '\n'.join(rows)
    assert '\u203a gpt-6-terra [openai] \u2713\n  gpt-6-luna [openai] \u2717' in text, text
    assert rows[-1] == "  Ctrl+A/X: all shown on/off \u00b7 Ctrl+P: its provider's \u00b7 Alt+\u2191\u2193: move it", rows
    # A query shows those it matches; Enter switches one on after those on.
    send(b'luna\r')
    on_screen('GPT-6 Luna \u00b7 2 of 3 on')
    send(b'\x7f' * 4)
    rows = on_screen('\u203a gpt-6-terra [openai] \u2713\n  gpt-6-luna [openai] \u2713')
    # Alt+Down moves it after the next one on; Ctrl+S saves them.
    send(b'\x1b[1;3B')
    on_screen('  gpt-6-luna [openai] \u2713\n\u203a gpt-6-terra [openai] \u2713')
    send(b'\x13')
    rows = on_screen('Model selection saved to settings')
    assert '  GPT-6 Terra \u00b7 2 of 3 on\n' in '\n'.join(rows), rows
    send(b'\x1b')
    on_screen('Models for Ctrl+P', gone=True)
    # Ctrl+P takes them in that order.
    send(b'\x10')
    footer_ends(read, output, 'gpt-6-terra \u2022 medium', columns=80)
    send(b'\x10')
    footer_ends(read, output, 'gpt-6-luna \u2022 medium', columns=80)
    send(b'\x04')


def model_list_in_a_scope(read, until, send, output):
    shown, on_screen = full_screen(columns=80)(read, output)
    on_screen('\u2500' * 20)
    # With a scope, /model opens on its models, in its order, with each one's provider.
    send(b'/model\r')
    rows = on_screen('Models for Ctrl+P  \u2191\u2193 move \u00b7 Enter select \u00b7 Tab all models \u00b7 Esc cancel')
    text = '\n'.join(rows)
    assert '\u203a gpt-6-luna [openai] \u2713\n  claude-haiku-5-5 [anthropic]\n' in text, text
    assert 'terra' not in text and rows[-1] == '  GPT-6 Luna', rows
    # Tab shows all of them under their providers, the current one's first, the model selected
    # staying so.
    send(b'\x1b[B\t')
    rows = on_screen('All models  \u2191\u2193 move \u00b7 Enter select \u00b7 Tab models for Ctrl+P')
    text = '\n'.join(rows)
    grouped = '  openai\n    gpt-6-luna \u2713\n    gpt-6-terra\n\n  anthropic\n\u203a   claude-haiku-5-5\n'
    assert grouped in text, text
    # The query stays across Tab, matching nothing in the scope.
    send(b'terra\t')
    rows = on_screen('No matching models')
    text = '\n'.join(rows)
    assert 'Models for Ctrl+P  ' in text and '> terra\n  No matching models' in text, text
    send(b'\t')
    on_screen('  openai\n\u203a   gpt-6-terra')
    send(b'\r')
    # With models of several providers, the model is named after its provider, as in the footer.
    on_screen('\u2713 Model set to (openai) gpt-6-terra \u00b7 thinking medium')
    # A model named exactly, case aside, is set; another word opens the list with it as the query.
    send(b'/model OpenAI/GPT-6-Luna\r')
    on_screen('\u2713 Model set to (openai) gpt-6-luna \u00b7 thinking medium')
    # The editor completes a provider's name too, as Scramjet's: Enter puts the model in, and
    # another sets it.
    send(b'/model anthropic\r')
    on_screen('> /model anthropic/claude-haiku-5-5')
    send(b'\r')
    on_screen('\u2713 Model set to (anthropic) claude-haiku-5-5')
    # Without the completion, the list opens with the word as its query, searching providers too.
    send(b'/model openai')
    on_screen('\u2192 gpt-6-luna')
    send(b'\x1b')
    on_screen('\u2192 gpt-6-luna', gone=True)
    send(b'\r')
    rows = on_screen('\u203a gpt-6-luna [openai]')
    assert '> openai' in rows and 'Models for Ctrl+P' in '\n'.join(rows), rows
    send(b'\r')
    on_screen('\u2713 Model set to (openai) gpt-6-luna')
    send(b'\x04')


def setting(label, value):
    """A row of `/settings`, indented under its heading, its label as wide as the widest."""
    return '  ' + label.ljust(len('Follow-up messages')) + '  ' + value


def appearance(label, value):
    """A row of `/settings`' Appearance page, its label as wide as the widest."""
    return label.ljust(len('Animation')) + '  ' + value


def open_appearance(read, shown, send, on_screen):
    """Opens `/settings`' Appearance page from the settings; returns its rows."""
    select_row(read, shown, send, 'Appearance', b'\x1b[B')
    send(b'\r')
    return on_screen('Appearance  \u2191\u2193 move \u00b7 Enter or \u2190\u2192 change \u00b7 Esc back')


def defaults_shown(read, until, send, output):
    shown, on_screen = full_screen(80, 30)(read, output)
    # bar's mark in the thinking level's color before the model, under pi's prompt.
    on_screen('\u258c gpt-6-luna \u2022 medium')
    send(b'/settings\r')
    rows = on_screen('Settings  \u2191\u2193 move \u00b7 Enter or \u2190\u2192 change \u00b7 Esc close')
    assert '  ' + setting('Appearance', 'scramjet-dark, tinted, bar, header, orbit') in rows, rows
    rows = open_appearance(read, shown, send, on_screen)
    assert '\u203a ' + appearance('Theme', 'scramjet-dark (recommended)') in rows, rows
    assert '  ' + appearance('Look', 'tinted (recommended)') in rows, rows
    assert '  ' + appearance('Bottom', 'bar (recommended)') in rows, rows
    assert '  ' + appearance('Banner', 'header (recommended)') in rows, rows
    assert '  ' + appearance('Animation', 'orbit (recommended)') in rows, rows
    # The sample session shows in the conversation's place, after the banner.
    assert any('The words test fails. Fix it.' in row for row in rows), rows
    send(b'\x1b')
    on_screen('\u203a ' + setting('Appearance', 'scramjet-dark, tinted, bar, header, orbit'))
    send(b'\x1b')
    on_screen('Settings  \u2191\u2193', gone=True)
    send(b'\x04')


def settings_menu(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/settings\r')
    rows = on_screen('Settings  \u2191\u2193 move \u00b7 Enter or \u2190\u2192 change \u00b7 Esc close')
    assert '\u203a ' + setting('Thinking level', 'medium') in rows, rows
    assert '  ' + setting('Appearance', 'scramjet-dark, panels, pi, header,\u2026') in rows, rows
    assert rows[-1] == '  start at. Shift+Tab cycles it.', rows
    # The rows are under headings, which the selection passes over.
    assert rows.index('  Model') < rows.index('  Display'), rows
    # Typing shows the rows whose label, value, heading or description has each word, under
    # their headings; Enter changes one, and the list shows again with the query.
    send(b'version')
    rows = on_screen('> version')
    heading = rows.index('  Display')
    assert rows[heading + 1:heading + 3] == ['\u203a ' + setting('Changelog', 'whole'), ''], rows
    send(b'\r')
    rows = on_screen('\u203a ' + setting('Changelog', 'titles'))
    assert '> version' in rows, rows
    # Left and Right step it too, the query kept.
    send(b'\x1b[D')
    rows = on_screen('\u203a ' + setting('Changelog', 'whole'))
    assert '> version' in rows, rows
    send(b'\x1b[C')
    on_screen('\u203a ' + setting('Changelog', 'titles'))
    send(b'zz')
    on_screen('No matching setting')
    send(b'\x7f' * 9)
    on_screen('\u203a ' + setting('Thinking level', 'medium'))
    # The thinking level is chosen from the model's levels; Enter takes one and goes back.
    send(b'\r')
    rows = on_screen('Thinking level  \u2191\u2193 move \u00b7 Enter select \u00b7 Esc back')
    assert '\u203a medium \u2713' in rows, rows
    send(b'\x1b[B\r')
    on_screen(setting('Thinking level', 'high'))
    # Keys typed at once each reach the list the one before them leaves, none lost between.
    send(b'\x1b[B\x1b[B\r' + b'\x1b[B' * 6 + b'\r')
    rows = on_screen(setting('Steering messages', 'one at a time'))
    assert rows[-2:] == ['  Sent with Enter during a turn: how many the model gets',
                         '  before its next request.'], rows
    send(b'\x1b[B' * 13 + b'\r')
    rows = on_screen('Tools  \u2191\u2193 move \u00b7 Enter or \u2190\u2192 switch on or off \u00b7 Esc back')
    assert '\u203a [x] read' in rows and '  [x] grep' in rows and rows[-1] == '  Read file contents', rows
    send(b'\x1b[B\x1b[B\x1b[B\x1b[B\r')
    on_screen('\u203a [ ] grep')
    # The harness's own tools follow the coding tools.
    send(b'\x1b[B' * 11 + b'\r')
    rows = on_screen('\u203a [ ] switch_scramjet_model')
    assert rows[-1] == '  Changes the session\'s model', rows
    send(b'\x1b')
    on_screen('\u203a ' + setting('Tools', 'read, bash, edit, write, find, ls;…'))
    send(b'\x1b')
    ending(read, output, EMPTY)
    # Typed during a turn, it opens at once while the call runs; the turn's next request has what
    # it changed.
    send(b'go\r')
    on_screen('Running 1s')
    send(b'/settings\r')
    rows = on_screen('Settings  \u2191\u2193 move')
    assert 'Command: ' not in '\n'.join(rows), rows
    # A list the user opened leaves the status row on what the turn does.
    assert any(' Running ' in row for row in rows), rows
    send(b'\x1b[B' * 21 + b'\r')
    on_screen('Tools  \u2191\u2193 move')
    send(b'\x1b[B' * 6 + b'\r\x1b')
    on_screen('\u203a ' + setting('Tools', 'read, bash, edit, write, find; swi…'))
    send(b'\x1b')
    on_screen('Replied.')
    send(b'\x04')


def banner_choice(read, until, send, output):
    shown, on_screen = full_screen(80)(read, output)
    rows = on_screen('\u2500' * 20)
    assert rows[0].startswith('\u256d\u2500 scramjet v'), rows
    assert rows[1].startswith('\u2502 model    gpt-6-luna \u00b7 thinking medium '), rows
    assert 'Esc interrupt \u00b7 Ctrl+C/D clear/exit \u00b7 / commands \u00b7 ! bash \u00b7 Ctrl+O more' in rows, rows
    # Ctrl+O shows every key, and again only the main ones.
    send(b'\x0f')
    on_screen('/hotkeys for every key')
    send(b'\x0f')
    on_screen('/hotkeys for every key', gone=True)
    # Changed in /settings, the banner shown is the next one at once.
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    open_appearance(read, shown, send, on_screen)
    rows = select_row(read, shown, send, 'Banner', b'\x1b[B')
    assert '\u203a ' + appearance('Banner', 'card') in rows, rows
    assert any(row.startswith('  What a session shows as it starts: header, the default and the') for row in rows), rows
    send(b'\r')
    on_screen('\u203a ' + appearance('Banner', 'logo'))
    send(b'\x1b')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b')
    rows = on_screen('Settings  \u2191\u2193 move', gone=True)
    # Too narrow for its text beside it, the logo goes over it.
    assert '\u2584\u2584\u2584\u2584\u2584\u2584' in rows[1] and rows[4].endswith(' RS'), rows
    assert rows[5].startswith('v2.'), rows
    send(b'\x04')


def markdown_reads(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'read the guide\r')
    rows = on_screen('Read it.')
    assert ' # Guide' in rows and ' Some **bold** text.' in rows, rows
    # Changed in /settings, the file read shows as a document at once.
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    rows = select_row(read, shown, send, 'Markdown reads', b'\x1b[B')
    assert '\u203a ' + setting('Markdown reads', 'source') in rows, rows
    assert rows[-2:] == ['  Markdown files the agent reads: shown as documents, or as',
                         '  their source. Ctrl+O expands either.'], rows
    send(b'\r')
    on_screen('\u203a ' + setting('Markdown reads', 'rendered'))
    send(b'\x1b')
    rows = on_screen('Settings  \u2191\u2193 move', gone=True)
    assert ' Guide' in rows and ' Some bold text.' in rows and ' # Guide' not in rows, rows
    send(b'\x04')


def theme_choice(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'hello\r')
    on_screen('Run ls now.')
    assert b'\x1b[36mls\x1b[0m' in output, bytes(output[-2000:])
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    rows = open_appearance(read, shown, send, on_screen)
    assert '\u203a ' + appearance('Theme', 'terminal-colors') in rows, rows
    assert note(rows) == ("The colors of the conversation and of everything around it. The one recommended "
                          "follows the terminal's background: scramjet-dark on a dark one, scramjet-light on a light one."), rows
    send(b'\r')
    rows = on_screen('Theme  \u2191\u2193 move \u00b7 Enter use \u00b7 Esc back')
    assert '\u203a terminal-colors \u2713' in rows and '  scramjet-dark (recommended)' in rows and '  scramjet-light' in rows and '  pi-light' in rows, rows
    assert note(rows) == "The terminal's own 16 colors, which follow its color scheme.", rows
    # Chosen, everything shows in it at once, the sample behind the list included, and the
    # conversation once it is back.
    assert not any('Run ls now.' in row for row in rows), rows
    assert any(row.endswith(' more lines below') for row in rows), rows
    since = len(output)
    send(b'\x1b[B')
    send(b'\r')
    rows = on_screen('\u203a scramjet-dark (recommended) \u2713')
    assert note(rows) == ("Scramjet's theme, in exact colors, for a dark background. "
                          "The one recommended, as it follows this terminal's background."), rows
    send(b'\x1b')
    on_screen('\u203a ' + appearance('Theme', 'scramjet-dark (recommended)'))
    send(b'\x1b')
    on_screen('\u203a ' + setting('Appearance', 'scramjet-dark, panels, pi, header,\u2026'))
    send(b'\x1b')
    ending(read, output, EMPTY)
    until(b'\x1b[38;2;56;225;255mls\x1b[0m', since)
    send(b'\x04')


def note(rows):
    """The note under a list: its rows after the last blank one, joined."""
    last = len(rows) - rows[::-1].index('') if '' in rows else 0
    return ' '.join(row.strip() for row in rows[last:] if row.startswith('  '))


def themed_start(expected):
    def script(read, until, send, output):
        shown, on_screen = full_screen()(read, output)
        on_screen('\u2500' * 20)
        # The footer, in the theme's dim color.
        until(expected)
        send(b'\x04')
    return script


def user_theme(ocean):
    def script(read, until, send, output):
        shown, on_screen = full_screen(columns=120)(read, output)
        on_screen('\u2500' * 20)
        # The file that is no theme, said at start.
        on_screen('skipping theme ' + os.path.join(os.path.dirname(ocean), 'broken.json') + ': EOF while parsing')
        send(b'hello\r')
        on_screen('Run ls now.')
        send(b'/settings\r')
        on_screen('Settings  \u2191\u2193 move')
        open_appearance(read, shown, send, on_screen)
        send(b'\r')
        on_screen('Theme  \u2191\u2193 move \u00b7 Enter use \u00b7 Esc back')
        rows = select_row(read, shown, send, 'Ocean', b'\x1b[B')
        assert rows[-1] == '  From ' + ocean + '.', rows
        since = len(output)
        send(b'\r')
        on_screen('\u203a Ocean \u2713')
        send(b'\x1b')
        on_screen('\u203a ' + appearance('Theme', 'Ocean'))
        send(b'\x1b')
        on_screen('Settings  \u2191\u2193 move')
        send(b'\x1b')
        on_screen('Settings  \u2191\u2193 move', gone=True)
        until(b'\x1b[38;2;10;20;30mls\x1b[0m', since)
        # The file changed, read again by /reload.
        theme = json.load(open(ocean))
        theme['colors']['mdCode'] = '#1e140a'
        with open(ocean, 'w') as file:
            json.dump(theme, file)
        since = len(output)
        send(b'/reload\r')
        until(b'\x1b[38;2;30;20;10mls\x1b[0m', since)
        # Changed again, it shows without /reload, as Scramjet reads its own again.
        theme['colors']['mdCode'] = '#28323c'
        since = len(output)
        with open(ocean, 'w') as file:
            json.dump(theme, file)
        until(b'\x1b[38;2;40;50;60mls\x1b[0m', since)
        # Saved as no theme, it says why and keeps its colors; mended, it shows.
        with open(ocean, 'w') as file:
            file.write('{"name": "Ocean"}')
        on_screen('Error: theme Ocean: it has no colors; its colors stay as they were')
        assert b'\x1b[38;2;40;50;60mls\x1b[0m' in output[since:], bytes(output[-2000:])
        theme['colors']['mdCode'] = '#323c46'
        since = len(output)
        with open(ocean, 'w') as file:
            json.dump(theme, file)
        until(b'\x1b[38;2;50;60;70mls\x1b[0m', since)
        on_screen('Theme Ocean read again')
        # With a main background, each row is erased on it, its text in the theme's text color,
        # and each reset in a row starts them again; without it, the terminal's own again.
        theme['colors']['background'] = '#010203'
        theme['colors']['text'] = '#fafbfc'
        since = len(output)
        with open(ocean, 'w') as file:
            json.dump(theme, file)
        base = b'\x1b[38;2;250;251;252;48;2;1;2;3m'
        until(base + b'\x1b[2K', since)
        until(b'\x1b[38;2;50;60;70mls\x1b[0m' + base, since)
        del theme['colors']['background']
        since = len(output)
        with open(ocean, 'w') as file:
            json.dump(theme, file)
        # Rows erased without a base, all of them, since the base changed.
        at = until(b';1H\x1b[2K', since)
        read(.3)
        assert b'48;2;1;2;3m' not in output[at:], bytes(output[at:])
        # The list offers it as it is now.
        send(b'/settings\r')
        on_screen('Settings  \u2191\u2193 move')
        open_appearance(read, shown, send, on_screen)
        send(b'\r')
        rows = on_screen('\u203a Ocean \u2713')
        assert rows[-1] == '  From ' + ocean + '.', rows
        # Chosen again, it keeps its colors, not those /reload read.
        since = len(output)
        send(b'\r')
        read(.5)
        assert b'38;2;30;20;10m' not in output[since:], bytes(output[-2000:])
        send(b'\x1b')
        on_screen('\u203a ' + appearance('Theme', 'Ocean'))
        send(b'\x1b')
        on_screen('Settings  \u2191\u2193 move')
        send(b'\x1b')
        on_screen('Settings  \u2191\u2193 move', gone=True)
        send(b'\x04')
    return script


def given_themes(given):
    def script(read, until, send, output):
        shown, on_screen = full_screen(columns=120)(read, output)
        on_screen('\u2500' * 20)
        send(b'/settings\r')
        on_screen('Settings  \u2191\u2193 move')
        open_appearance(read, shown, send, on_screen)
        send(b'\r')
        rows = on_screen('Theme  \u2191\u2193 move \u00b7 Enter use \u00b7 Esc back')
        title = next(at for at, row in enumerate(rows) if row.startswith('Theme  '))
        names = [row[2:].strip() for row in rows[title + 1:title + 6]]
        assert names == ['terminal-colors', 'scramjet-dark (recommended) \u2713', 'scramjet-light', 'pi-light', 'Given'], rows
        assert 'Ocean' not in '\n'.join(rows), rows
        rows = select_row(read, shown, send, 'Given', b'\x1b[B')
        assert rows[-1] == '  From ' + given + '.', rows
        send(b'\x1b')
        on_screen('\u203a ' + appearance('Theme', 'scramjet-dark (recommended)'))
        send(b'\x1b')
        on_screen('Settings  \u2191\u2193 move')
        send(b'\x1b')
        on_screen('Settings  \u2191\u2193 move', gone=True)
        send(b'\x04')
    return script


def missing_theme(read, until, send, output):
    shown, on_screen = full_screen(columns=120)(read, output)
    on_screen('settings: theme gone is not one of the themes found; using terminal-colors')
    send(b'\x04')


def double_escape_forks(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'first\r')
    on_screen('Reply one.')
    send(b'second\r')
    on_screen('Reply two.')
    # doubleEscapeAction "fork": the fork selector opens in the prompt's place, and cancelling it
    # shows the prompt again.
    send(b'\x1b')
    read(.1)
    send(b'\x1b')
    rows = on_screen('Fork from message')
    assert '\u203a second' in rows, rows
    send(b'\x1b')
    ending(read, output, EMPTY)
    # Enter leaves a branch without asking about a summary.
    send(b'/tree\r')
    on_screen('Session Tree')
    send(b'\x1b[A')
    on_screen('\u203a \u2022 user: second')
    send(b'\r')
    on_screen('\u2713 Navigated to selected point')
    assert b'Summarize branch?' not in output, 'asked for a summary'
    ending(read, output, ['> second'])
    send(b'\x03\x04')


def double_escape_does_nothing(read, until, send, output):
    shown, on_screen = full_screen(200)(read, output)
    rows = on_screen('\u2500' * 20)
    footer_ends(read, output, 'gpt-6-luna \u2022 medium', columns=200)
    assert (' settings: ' + settings_path(quiet) + ': defaultThinkingLevel must be "off", "minimal", "low", "medium", '
            '"high", "xhigh", "max"; ignored') in rows, rows
    send(b'\x1b')
    read(.1)
    send(b'\x1b')
    read(.4)
    assert 'Session Tree' not in '\n'.join(shown()) and 'No entries' not in '\n'.join(shown()), shown()
    send(b'\x04')


def broken_settings_are_kept(read, until, send, output):
    shown, on_screen = full_screen(200)(read, output)
    rows = on_screen('\u2500' * 20)
    # Broken settings leave the defaults, tinted's `!` before a notice among them.
    assert ('! settings: ' + settings_path(broken) + ': EOF while parsing a value at line 1 column 25; using the '
            'defaults') in rows, rows
    send(b'\x14')
    on_screen('Thinking blocks: hidden')
    send(b'\x04')
    # Once the terminal is back.
    until(b'Error: settings not saved: ', until(b'\x1b[?1049l'))


def name_and_session(read, until, send, output):
    shown, on_screen = full_screen(200, 30)(read, output)
    on_screen('\u2500' * 20)
    footer_shows(read, output, [project, stats('0', 'gpt-6-luna \u2022 medium', 200)], 200, 30)
    send(b'/rename\r')
    on_screen('Usage: /rename <name>')
    send(b'hello\r')
    on_screen('Reply one.')
    # The tokens neither read from the cache nor written to it, the output, the cache reads and
    # writes, what the backend's rates price them at, then the context's.
    footer_shows(read, output, [project, stats(SPENT, 'gpt-6-luna \u2022 medium', 200)], 200, 30)
    send(b'/name  Parser work \r')
    on_screen('Session name set: Parser work')
    footer_shows(read, output, [project + ' \u2022 Parser work', stats(SPENT, 'gpt-6-luna \u2022 medium', 200)],
                 200, 30)
    send(b'/status\r')
    rows = on_screen('Cost')
    (path,) = set(session_files()) - known
    expected = ['Session Info', '', 'Name: Parser work', 'File: ' + path,
                'ID: ' + os.path.basename(path)[:-len('.jsonl')], '', 'Messages', 'User: 1', 'Assistant: 1',
                'Tool Calls: 0', 'Tool Results: 0', 'Total: 2', '', 'Tokens', 'Input: 100', 'Output: 34',
                'Cache Read: 1,000', 'Cache Write: 100', 'Total: 1,234', '', 'Cost', 'Total: $0.0740']
    # At the replies' edge, as panels show the session's own messages.
    expected = [' ' + row if row else '' for row in expected]
    start = rows.index(' Session Info')
    assert rows[start:start + len(expected)] == expected, rows
    send(b'\x04')


def name_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # The session's tokens, read from its file, and its name; the model's rate, kept for all
    # sessions, has the room the model's effort had.
    spent = SPENT.replace('(RATE)', '(34tok/s)')
    footer_shows(read, output, [project + ' \u2022 Parser work', stats(spent, 'gpt-6-luna \u2022 med')])
    send(b'/name\r')
    on_screen('Session name: Parser work')
    send(b'/resume\r')
    on_screen('Resume session')
    on_screen('Parser work (2 items, now) \u2713')
    send(b'\x1b')
    ending(read, output, EMPTY)
    send(b'\x04')


def search_selectors(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'zebra stripes\r')
    on_screen('Reply one.')
    send(b'/new\r')
    on_screen('Reply one.', gone=True)
    send(b'other words\r')
    on_screen('Striped reply.')
    # Typed text filters the sessions by their prompts and replies, best first.
    send(b'/resume\r')
    on_screen('Resume session')
    send(b'"striped REPLY"')
    rows = on_screen('> "striped REPLY"')
    on_screen('\u203a other words (2 items, now) \u2713')
    send(b'x')
    on_screen('No matching sessions')
    send(b'\x7f' * 16)
    send(b'zebra')
    on_screen('> zebra')
    on_screen('\u203a zebra stripes (2 items, now)')
    send(b'\r')
    rows = on_screen('\u2713 Resumed session \u00b7 gpt-6-luna')
    assert ' \u203a zebra stripes' in rows and ' Reply one.' in rows, rows
    send(b'/model\r')
    on_screen('Select model')
    send(b'haiku')
    on_screen('\u203a   claude-haiku-5-5')
    send(b'\r')
    on_screen('\u2713 Model set to claude-haiku-5-5')
    # After `/model `, the providers' models are completed, each with its provider, as a reference.
    send(b'/model 6.1')
    ending(read, output, ['> /model 6.1', '\u2192 gpt-6.1-sol' + ' ' * 21 + 'test'])
    send(b'\t')
    ending(read, output, ['> /model test/gpt-6.1-sol'])
    send(b'\r')
    on_screen('\u2713 Model set to gpt-6.1-sol')
    send(b'\x04')


def manage_sessions(read, until, send, output):
    shown, on_screen = full_screen(100)(read, output)
    on_screen('\u2500' * 20)
    send(b'kiwi first\r')
    on_screen('Kiwi reply.')
    send(b'/new\r')
    on_screen('Kiwi reply.', gone=True)
    send(b'mango second\r')
    on_screen('Mango reply.')
    send(b'/resume\r')
    on_screen('Resume session (threaded)  Tab all folders \u00b7 Ctrl+S sort \u00b7 Ctrl+N named \u00b7 '
              'Ctrl+P path\n  Ctrl+R rename \u00b7 Ctrl+D delete\n')
    send(b'kiwi')
    on_screen('\u203a kiwi first (2 items, now)')
    # Ctrl+R renames the selected session; the list comes back with its query.
    send(b'\x12')
    on_screen('Rename session  Enter submit \u00b7 Esc cancel')
    send(b'Kiwi work\r')
    rows = on_screen('\u203a Kiwi work (2 items, now)')
    assert '> kiwi' in rows, rows
    # As in Scramjet, Ctrl+N shows only the named sessions, Ctrl+S sorts them another way and
    # Ctrl+P shows their paths; the query and the selected session stay.
    send(b'\x0e')
    rows = on_screen('Resume session (named, threaded)')
    assert '\u203a Kiwi work (2 items, now)' in rows and '> kiwi' in rows, rows
    send(b'\x7f' * 4 + b'\x13')
    rows = on_screen('Resume session (named, recent)')
    listed = rows[[row.startswith('Resume session') for row in rows].index(True):]
    assert '\u203a Kiwi work (2 items, now)' in listed, rows
    assert not any('mango second' in row for row in listed), rows
    send(b'\x0e')
    rows = on_screen('Resume session (recent)')
    assert '\u203a Kiwi work (2 items, now)' in rows and '  mango second (2 items, now) \u2713' in rows, rows
    send(b'\x10')
    # The path, cut at its start, after the count and age.
    rows = on_screen('(2 items, now) \u2026')
    (selected,) = [row for row in rows if row.startswith('\u203a')]
    assert selected.startswith('\u203a Kiwi work (2 items, now) ') and selected.endswith('.jsonl'), rows
    assert len(selected) == 99, selected
    send(b'\x10\x13')
    on_screen('Resume session (relevance)')
    on_screen('(2 items, now) \u2026', gone=True)
    send(b'\x13kiwi')
    rows = on_screen('Resume session (threaded)')
    on_screen('> kiwi')
    rows = on_screen('\u203a Kiwi work (2 items, now)')
    # Ctrl+D asks first; Escape keeps it, Enter deletes it, to the trash.
    send(b'\x04')
    on_screen('Delete session? Enter confirm \u00b7 Esc cancel')
    send(b'\x1b')
    on_screen('Delete session?', gone=True)
    send(b'\x04')
    on_screen('Delete session? Enter confirm \u00b7 Esc cancel')
    send(b'\r')
    on_screen('Session moved to trash')
    on_screen('No matching sessions')
    # As in Scramjet, the note goes by itself after 2 seconds.
    on_screen('Session moved to trash', gone=True)
    # The current session cannot be deleted.
    send(b'\x7f' * 4 + b'mango')
    on_screen('\u203a mango second (2 items, now) \u2713')
    send(b'\x04')
    on_screen('Cannot delete the currently active session')
    on_screen('Cannot delete the currently active session', gone=True)
    send(b'\x1b')
    ending(read, output, ['\u2500' * 99, '>'], columns=100)
    send(b'\x04')


def resume_at_start(read, until, send, output):
    shown, on_screen = full_screen(100)(read, output)
    # The sessions show first, the newest selected: no session is current yet.
    rows = on_screen('\u203a mango second (2 items, now)')
    assert not any('scramjet v' in row for row in rows), rows
    send(b'\r')
    rows = on_screen('\u2713 Resumed session \u00b7 gpt-6-luna')
    text = '\n'.join(rows)
    assert ' \u203a mango second\n\n\n Mango reply.' in text and 'scramjet v' not in text, rows
    send(b'\x04')


def nothing_resumed(read, until, send, output):
    shown, on_screen = full_screen(100)(read, output)
    on_screen('Resume session')
    send(b'\x1b')
    until(b'No session selected')


trash = os.path.join(work, 'trash')
os.makedirs(os.path.join(trash, 'bin'))
with open(os.path.join(trash, 'bin', 'trash'), 'w') as trash_file:
    trash_file.write('#!/bin/sh\nmv "$1" %s/\n' % trash)
os.chmod(os.path.join(trash, 'bin', 'trash'), 0o755)
with_trash = {'PATH': os.path.join(trash, 'bin') + ':' + env['PATH']}
known = set(session_files())
run([], manage_sessions, serve_replies([(['Kiwi reply.'], 'Kiwi reply.'), (['Mango reply.'], 'Mango reply.')]),
    variables=with_trash, columns=100)
(kept,) = set(session_files()) - known
(trashed,) = glob.glob(os.path.join(trash, '*.jsonl'))
infos = [line for line in map(json.loads, open(trashed)) if line.get('type') == 'session_info']
assert infos == [{'type': 'session_info', 'name': 'Kiwi work'}], infos
known = set(session_files())
run(['-r'], resume_at_start, columns=100)
run(['--resume'], nothing_resumed, columns=100)
# Neither start left a session of its own.
assert set(session_files()) == known, set(session_files()) - known

known = set(session_files())
levels = config_home('levels')
effort_models = [model('gpt-6-luna', ['none', 'low', 'medium', 'high', 'xhigh', 'max'])]
in_levels = {'XDG_CONFIG_HOME': levels}
run([], shift_tab_cycles_effort, serve_replies([(['Reply.'], 'Reply.')], models=effort_models),
    variables=in_levels)
(effort,) = set(session_files()) - known
# A new session starts at Scramjet's default level, medium.
assert saved_levels(effort) == ['medium', 'high', 'xhigh'], saved_levels(effort)
assert saved(levels) == {'effortLevel': 'xhigh'}
prompts = [item['content'] for item in map(json.loads, open(effort)) if item.get('role') == 'user']
assert prompts == ['aXb'], prompts
run(['--continue'], shift_tab_resumed, serve_replies([], models=effort_models), variables=in_levels)
assert saved_levels(effort) == ['medium', 'high', 'xhigh', 'max'], saved_levels(effort)
run(['-c', '--effort', 'low'], started_at('low'), serve_replies([], models=effort_models),
    variables=in_levels)
assert saved_levels(effort) == ['medium', 'high', 'xhigh', 'max', 'low'], saved_levels(effort)
# --effort is not saved; a new session starts at the level Shift+Tab saved.
assert saved(levels) == {'effortLevel': 'max'}
known = set(session_files())
run([], started_at('max'), serve_replies([], models=effort_models), variables=in_levels)
# Scramjet's `off` is requests' `none`, and is named `off`.
run(['--effort', 'off'], started_at('off'), serve_replies([], models=effort_models), variables=in_levels)
# Quit before a prompt, neither session was kept, as Scramjet writes none before the first reply.
assert set(session_files()) == known, set(session_files()) - known
scope_models = [model(id, ['none', 'low', 'medium', 'high'], 'openai', name=name)
                for id, name in [('gpt-6-luna', 'GPT-6 Luna'), ('gpt-6-terra', 'GPT-6 Terra')]]
scoped = config_home('scoped', '{"enabledModels": ["gpt-6-terra:high", "luna:low", "nothing"]}')
bodies = []
run([], ctrl_p_cycles_models, serve_items([
    [tool_call('call_1', 'bash', {'command': 'sleep 2'})], [message('Switched.')], [message('Unused.')],
], models=scope_models, bodies=bodies),
    variables={'XDG_CONFIG_HOME': scoped}, columns=80, forget_models=False)
assert [(body['model'], body['reasoning']['effort']) for body in bodies] == [
    ('gpt-6-terra', 'high'), ('gpt-6-luna', 'low')], bodies
assert saved(scoped) == {
    'enabledModels': ['gpt-6-terra:high', 'luna:low', 'nothing'], 'effortLevel': 'low',
    'defaultProvider': 'openai', 'defaultModel': 'gpt-6-luna'}
# The model chosen last, when the scope has it, starts the next session, at its pattern's effort.
run([], starts_with('gpt-6-luna \u2022 low'), serve_replies([], models=scope_models),
    variables={'XDG_CONFIG_HOME': scoped})
switch_models = [scope_models[0], model('gpt-6-terra', ['low', 'high'], 'openai', name='GPT-6 Terra')]
known, bodies = set(session_files()), []
switching = config_home('switching')
run([], agent_switches_the_model, serve_items([
    [tool_call('call_1', 'switch_scramjet_model', {'provider': 'openai', 'model': 'gpt-6-terra'})],
    [message('Terra replied.')],
], gate=switch_gate, gated=1, models=switch_models, bodies=bodies),
    variables={'XDG_CONFIG_HOME': switching}, columns=80)
# As /model, the agent's switch is remembered.
assert saved(switching) == {
    'defaultProvider': 'openai', 'defaultModel': 'gpt-6-terra', 'effortLevel': 'low'}
assert [(body['model'], body['reasoning']['effort']) for body in bodies] == [
    ('gpt-6-luna', 'medium'), ('gpt-6-terra', 'high')], bodies
(switched,) = set(session_files()) - known
changes = [line['model'] for line in map(json.loads, open(switched)) if line.get('type') == 'model_change']
assert changes == ['openai/gpt-6-luna', 'openai/gpt-6-terra'], changes
# In printed output too.
printing = config_home('printed-switch')
ran = subprocess.run([*agent(serve_items([
    [tool_call('call_1', 'switch_scramjet_model', {'provider': 'openai', 'model': 'gpt-6-terra'})],
    [message('Terra replied.')],
], models=switch_models), printing), '-p', 'go'], cwd=project,
    env=dict(env, XDG_CONFIG_HOME=printing), capture_output=True, timeout=30)
assert ran.returncode == 0 and b'Terra replied.' in ran.stdout + ran.stderr, ran
assert saved(printing) == {'defaultProvider': 'openai', 'defaultModel': 'gpt-6-terra'}
assert json.load(open(remembered_models)) == {os.path.realpath(project): 'openai/gpt-6-terra'}
os.remove(remembered_models)
run(['--models', 'terra, x'], ctrl_p_in_a_scope_of_one,
    serve_replies([], models=scope_models),
    variables={'XDG_CONFIG_HOME': config_home('scope-of-one')}, columns=80)
# As Scramjet's --model, a pattern names a model, a provider's prefix among its own, and :level sets
# the effort, unless --thinking does.
named = config_home('named-model')
for arguments, started in [(['--model', 'terra:low'], 'gpt-6-terra \u2022 low'),
                           (['--model', 'OpenAI/Terra:low', '--thinking', 'high'], 'gpt-6-terra \u2022 high')]:
    run(arguments, starts_with(started), serve_replies([], models=scope_models),
        variables={'XDG_CONFIG_HOME': named})
# One naming none is refused before a session is written.
known = set(session_files())
ran = subprocess.run([*agent(serve_replies([], models=scope_models), named),
                      '--model', 'sol', '-p', 'go'], cwd=project, env=dict(env, XDG_CONFIG_HOME=named),
                     capture_output=True, timeout=30)
assert (ran.returncode, ran.stdout, ran.stderr) == (
    1, b'', b'scramjet: --model "sol" names none of the providers\' models (--list-models lists them)\n'), ran
assert set(session_files()) == known, set(session_files()) - known
ran = subprocess.run([*agent(serve_replies([], models=scope_models)), '--list-models', 'terra'], cwd=project,
                     env=env, capture_output=True, timeout=30)
assert (ran.returncode, ran.stdout.decode()) == (0, 'provider  model        context  max-out  thinking  images\n'
                                                   'openai    gpt-6-terra  -        -        yes       yes\n'), ran
listed = config_home('listed')
haiku = model('claude-haiku-5-5', provider='anthropic', name='Claude Haiku 5.5')
run([], scoped_models_list,
    serve_replies([], models=scope_models + [haiku]),
    variables={'XDG_CONFIG_HOME': listed}, columns=80)
# Saved by reference, as Scramjet saves them.
assert saved(listed) == {
    'enabledModels': ['openai/gpt-6-luna', 'openai/gpt-6-terra'],
    'defaultProvider': 'openai', 'defaultModel': 'gpt-6-luna'}
remembering = config_home('remembering')
in_remembering = {'XDG_CONFIG_HOME': remembering}
other = os.path.join(work, 'other')
os.mkdir(other)
here, there = os.path.realpath(project), os.path.realpath(other)
both = lambda: serve_replies([], models=scope_models)
# As in Scramjet, a model chosen during a session is remembered for its project and anywhere...
run([], starts_with('gpt-6-luna', [(b'/model gpt-6-terra\r', '\u2713 Model set to gpt-6-terra')]), both(),
    variables=in_remembering, forget_models=False)
assert saved(remembering) == {'defaultProvider': 'openai', 'defaultModel': 'gpt-6-terra'}
assert json.load(open(remembered_models)) == {here: 'openai/gpt-6-terra'}
# ... and another project starts with it until one is chosen there.
run(['--project', other], starts_with('gpt-6-terra', [(b'\x10', Footer('gpt-6-luna \u2022 medium'))]), both(),
    variables=in_remembering, forget_models=False)
assert saved(remembering) == {'defaultProvider': 'openai', 'defaultModel': 'gpt-6-luna'}
assert json.load(open(remembered_models)) == {here: 'openai/gpt-6-terra', there: 'openai/gpt-6-luna'}
# --model and a resumed session's model win over the project's own and teach nothing.
run(['--model', 'gpt-6-luna'], starts_with('gpt-6-luna', [(b'hi\r', 'Luna reply.')]),
    serve_replies([(['Luna reply.'], 'Luna reply.')], models=scope_models),
    variables=in_remembering, forget_models=False)
run([], starts_with('gpt-6-terra'), both(), variables=in_remembering, forget_models=False)
# The session just quit without a prompt is not kept, so --continue takes the one before it.
run(['--continue'], starts_with('gpt-6-luna'), both(), variables=in_remembering, forget_models=False)
assert json.load(open(remembered_models)) == {here: 'openai/gpt-6-terra', there: 'openai/gpt-6-luna'}
assert saved(remembering) == {'defaultProvider': 'openai', 'defaultModel': 'gpt-6-luna'}
# One the providers do not offer is passed over, saying so.
unlisted = 'openai/gpt-6-terra, the model last chosen in this project, is not one the providers offer; not used'
run([], starts_with('gpt-6-luna', notices=[unlisted], columns=120),
    serve_replies([], models=scope_models[:1]), variables=in_remembering, columns=120,
    forget_models=False)
# With startupModel global, every project starts with the model chosen last anywhere.
run([], starts_with('gpt-6-terra', [(b'/settings\r', 'Settings  \u2191\u2193 move'),
                                    (b'\x1b[B\r', setting('Startup model', 'last chosen anywhere')),
                                    (b'\x1b', None)]),
    both(), variables=in_remembering, forget_models=False)
assert saved(remembering) == {
    'defaultProvider': 'openai', 'defaultModel': 'gpt-6-luna', 'startupModel': 'global'}
run([], starts_with('gpt-6-luna'), both(), variables=in_remembering)
run(['--models', 'luna,haiku'], model_list_in_a_scope,
    serve_replies([], models=scope_models + [haiku]),
    variables={'XDG_CONFIG_HOME': config_home('model-scope')}, columns=80)
run([], started_without_thinking, serve_replies([], models=[model('gpt-6-luna')]), variables=in_levels)
menu_home = config_home('menu', '{"quietStartup": true, "branchSummary": {"reserveTokens": 16384}}')
bodies = []
run([], defaults_shown, variables={'XDG_CONFIG_HOME': config_home('defaults', pinned=False)}, columns=80, rows=30)
run([], settings_menu, serve_items([[tool_call('call_1', 'bash', {'command': 'sleep 2'})], [message('Replied.')]],
                                   models=effort_models, bodies=bodies), variables={'XDG_CONFIG_HOME': menu_home})
# Each change is used at once: the next request has the level and the tools chosen.
assert bodies[0]['reasoning']['effort'] == 'high', bodies
coding = ('read', 'bash', 'edit', 'write', 'grep', 'find', 'ls')
tools = lambda body: [tool['name'] for tool in body['tools'] if tool['name'] in coding]
assert tools(bodies[0]) == ['read', 'bash', 'edit', 'write', 'find', 'ls'], bodies[0]['tools']
assert '\n- grep: Search file contents' not in bodies[0]['instructions'], bodies[0]['instructions']
assert tools(bodies[1]) == ['read', 'bash', 'edit', 'write', 'find'], bodies[1]['tools']
assert '\n- ls: List directory contents' not in bodies[1]['instructions'], bodies[1]['instructions']
assert all('switch_scramjet_model' not in str(body['tools']) for body in bodies), bodies[0]['tools']
assert "'name': 'handoff'" in str(bodies[0]['tools']), bodies[0]['tools']
assert saved(menu_home) == {
    'quietStartup': True, 'branchSummary': {'reserveTokens': 16384}, 'effortLevel': 'high',
    'hideThinkingBlock': True, 'steeringMode': 'one-at-a-time', 'collapseChangelog': True,
    'tools': {'grep': False, 'ls': False, 'switch_scramjet_model': False},
}, open(settings_path(menu_home)).read()
guide = os.path.join(work, 'guide.md')
with open(guide, 'w') as file:
    file.write('# Guide\n\nSome **bold** text.\n')
banner_home = config_home('banner', '{"banner": "card"}')
run([], banner_choice, variables={'XDG_CONFIG_HOME': banner_home}, columns=80)
assert saved(banner_home) == {'banner': 'logo'}
reads_home = config_home('reads', '{"markdown": {"toolDisplay": "source"}}')
run([], markdown_reads, serve_items([[tool_call('call_1', 'read', {'path': guide})], [message('Read it.')]]),
    variables={'XDG_CONFIG_HOME': reads_home})
assert saved(reads_home) == {'markdown': {'toolDisplay': 'rendered'}}
theme_home = config_home('theme', '{"theme": "terminal-colors"}')
exact = {'XDG_CONFIG_HOME': theme_home, 'COLORTERM': 'truecolor'}
run([], theme_choice, serve_replies([(['Run `ls` now.'], 'Run `ls` now.')]), variables=exact)
assert saved(theme_home) == {'theme': 'scramjet-dark'}
run([], themed_start(b'\x1b[38;2;129;139;157m'), variables=exact)
# Where the terminal may not show 24-bit colors, the nearest of its 256.
indexed = dict(exact, COLORTERM='', WT_SESSION='', TERM='screen-256color')
run([], themed_start(b'\x1b[38;5;103m'), variables=indexed)
# A theme of the user's own, in their configuration directory.
user_theme_home = config_home('user-theme')
user_themes = os.path.join(user_theme_home, 'scramjet', 'themes')
os.makedirs(user_themes)
ocean = os.path.join(user_themes, 'ocean.json')
theme = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'src', 'agent_cli', 'themes',
                                    'scramjet-dark.json')))
theme['name'] = 'Ocean'
theme['colors']['mdCode'] = '#0a141e'
with open(ocean, 'w') as file:
    json.dump(theme, file)
with open(os.path.join(user_themes, 'broken.json'), 'w') as file:
    file.write('{')
run([], user_theme(ocean), serve_replies([(['Run `ls` now.'], 'Run `ls` now.')]),
    variables={'XDG_CONFIG_HOME': user_theme_home, 'COLORTERM': 'truecolor'},
    columns=120)
assert saved(user_theme_home) == {'theme': 'Ocean'}
# Themes from --theme, without those found elsewhere (--no-themes), the settings' themes included.
given_theme = os.path.join(work, 'given.json')
with open(given_theme, 'w') as file:
    json.dump(dict(theme, name='Given'), file)
listed_home = config_home('listed-themes', json.dumps({'themes': [user_themes]}))
run(['--no-themes', '--theme', given_theme], given_themes(given_theme),
    variables={'XDG_CONFIG_HOME': listed_home}, columns=120)
run([], missing_theme, variables={'XDG_CONFIG_HOME': config_home('missing-theme', '{"theme": "gone"}')}, columns=120)
forking_home = config_home('forking', '{"doubleEscapeAction": "fork", "branchSummary": {"skipPrompt": true}}')
run([], double_escape_forks, serve_replies([(['Reply one.'], 'Reply one.'), (['Reply two.'], 'Reply two.')]),
    variables={'XDG_CONFIG_HOME': forking_home})
quiet = config_home('quiet', '{"doubleEscapeAction": "none", "defaultThinkingLevel": "hgih"}')
# Wide enough for the warnings in one line.
run([], double_escape_does_nothing, variables={'XDG_CONFIG_HOME': quiet}, columns=200)
broken = config_home('broken', '{"hideThinkingBlock": tru')
run([], broken_settings_are_kept, variables={'XDG_CONFIG_HOME': broken}, columns=200)
assert open(settings_path(broken)).read() == '{"hideThinkingBlock": tru'
known = set(session_files())
usage = {'input_tokens': 1200, 'output_tokens': 34, 'total_tokens': 1234,
         'input_tokens_details': {'cached_tokens': 1000, 'cache_write_tokens': 100}}
luna = [model('gpt-6-luna', ['low', 'medium', 'high'], cost={
    'input': 1, 'cacheWrite': 1.25, 'cacheRead': 0.1, 'output': 5, 'header': 'x-served-by',
    'byHeader': {'azure': {'input': 100, 'cacheWrite': 200, 'cacheRead': 10, 'output': 1000}}})]
# 100 input tokens at $100 per million, 100 written at $200, 1,000 read at $10 and 34 output at $1,000.
SPENT = '\u2191100 \u219334 (RATE) R1.0k W100 $0.074 1.2k'
run([], name_and_session, serve_replies([(['Reply one.'], 'Reply one.')], models=luna, usage=usage, backend='azure'),
    columns=200, rows=30)
rates = os.path.join(work, 'state/scramjet/output-rates.json')
samples = json.load(open(rates))['samples']
assert [(sample['model'], sample['output_tokens']) for sample in samples] == [('test/gpt-6-luna', 34)], samples
json.dump({'version': 1, 'samples': [dict(samples[0], duration_ms=1000)]}, open(rates, 'w'))
run(['--continue'], name_resumed)
(named,) = set(session_files()) - known
infos = [line for line in map(json.loads, open(named)) if line.get('type') == 'session_info']
assert infos == [{'type': 'session_info', 'name': 'Parser work'}], infos
run([], search_selectors, serve_replies([(['Reply one.'], 'Reply one.'), (['Striped reply.'], 'Striped reply.')],
                                        ['gpt-6-luna', 'claude-haiku-5-5', 'gpt-6.1-sol']),
    variables={'XDG_CONFIG_HOME': config_home('searching')})


def command_sets(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # Loaded commands are listed after the built-in ones, the argument hint before the description.
    send(b'/demo:g')
    on_screen('\u2192 /demo:greet  <name> \u2014 Greet someone')
    send(b'\t')
    ending(read, output, ['> /demo:greet'])
    send(b'Ada "the reader"\r')
    rows = on_screen('Greeted.')
    assert ' \u203a /demo:greet Ada "the reader"' in rows, rows
    # Without a report, Scramjet's status check follows, hidden; the model reports there.
    rows = on_screen(' handoff  completed')
    assert 'Status check for' not in '\n'.join(rows), rows
    on_screen('status: completed')
    send(b'/tools:echo a  b\r')
    on_screen('Echoed.')
    # Status checks answered without a report: after three, the command waits for the user.
    on_screen('Nearly there.')
    rows = on_screen('/tools:echo is waiting for you')
    assert 'Reply to continue.' in ' '.join(row.strip() for row in rows), rows
    send(b'\x04')


def command_sets_resumed(read, until, send, output):
    # The resumed conversation and Up show the prompts as typed.
    shown, on_screen = full_screen(rows=40)(read, output)
    rows = on_screen('Still here.')
    assert ' \u203a /tools:echo a  b\n\n\n [command] tools:echo, sent as 1 line (Ctrl+O to expand)' in '\n'.join(rows), rows
    assert ' \u203a /demo:greet Ada "the reader"' in rows, rows
    send(b'\x1b[A')
    ending(read, output, ['> /tools:echo a  b'], rows=40)
    send(b'\x1b[A')
    ending(read, output, ['> /demo:greet Ada "the reader"'], rows=40)
    send(b'\x03\x04')


def skills(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # Skills are listed after the commands, as `skill:<name>` with their description; the bare
    # name finds one.
    send(b'/pdf')
    rows = on_screen('Fills PDF forms.')
    assert re.search(r'\u2192 /skill:pdf +Fills PDF forms\.', '\n'.join(rows)), rows
    send(b'\t')
    ending(read, output, ['> /skill:pdf'])
    send(b'form.pdf\r')
    rows = on_screen('Filled.')
    # Shown as typed, as a command is, with what it sent behind Ctrl+O, without its tags or the
    # arguments typed.
    assert ' \u203a /skill:pdf form.pdf\n\n\n [skill] pdf, sent as 3 lines (Ctrl+O to expand)' in '\n'.join(rows), rows
    send(b'\x0f')
    rows = on_screen('Use ./fill.sh')
    assert ' [skill] pdf' in rows and ' form.pdf' not in rows, rows
    assert '<skill' not in '\n'.join(rows), rows
    send(b'\x04')


def reloads(read, until, send, output):
    shown, on_screen = full_screen(200)(read, output)
    on_screen('\u2500' * 20)
    send(b'/fresh:')
    read(.3)
    assert '/fresh:hi' not in '\n'.join(shown()), shown()
    send(b'\x03')
    # A command and settings written after the start count from /reload on.
    os.makedirs(os.path.dirname(fresh_command))
    with open(fresh_command, 'w') as file:
        file.write('---\ndescription: Say hi\n---\nSay hi to $ARGUMENTS.\n')
    with open(settings_path(reloading), 'w') as file:
        json.dump({**PINNED, 'tools': ['read', 'bash'], 'followUpMode': 'each'}, file)
    send(b'/reload\r')
    rows = on_screen('Reloaded settings, keybindings, themes, providers, command sets, agents, skills and context files')
    assert (' settings: %s: followUpMode must be "all" or "one-at-a-time"; ignored'
            % settings_path(reloading)) in rows, rows
    send(b'/fresh:h')
    rows = on_screen('\u2192 /fresh:hi')
    assert rows[-1].split() == ['\u2192', '/fresh:hi', 'Say', 'hi'], rows
    send(b'\tthere\r')
    on_screen('Waiting for reply 1s')
    # As in Scramjet, not while a turn runs.
    send(b'/reload\r')
    rows = on_screen('Wait for the current response to finish before reloading.')
    # After the status line's activity, above the editor.
    assert re.fullmatch(SPINNING + 'Waiting for reply \\d+s \\(Esc to interrupt\\) \u00b7 Wait for the current response '
                        'to finish before reloading\\.', rows[-3]) and rows[-1] == '>', rows
    reload_gate.set()
    on_screen('Hi.')
    send(b'\x04')


def installed_view(read, until, send, output):
    shown, on_screen = full_screen(120, 40)(read, output)
    rows = on_screen('\u2500' * 20)
    # One line about the problems, which /settings lists under Installed.
    attention = ' 3 problems in what was loaded: see Installed in /settings'
    assert attention in rows and not any('followUpMode' in row for row in rows), rows
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b[A' * 8)
    rows = on_screen('\u203a ' + setting('Installed', '3 problems \u00b7 3 command sets, 4 commands, 8 agents, 3 skills'))
    assert 'What this session loaded: command sets, commands, agents, skills' in rows[-2], rows
    send(b'\r')
    rows = on_screen('Installed  \u2191\u2193 move \u00b7 Enter edit \u00b7 Esc back')
    at = rows.index('  Needs attention')
    assert rows[at + 1].startswith('\u203a   settings: '), rows
    assert rows[at + 2].startswith('    agents: %s: failed to read agent file (No such' % stale_agent), rows
    assert rows[at + 3].startswith('    skills: skill path does not exist: '), rows
    assert rows[at + 4:at + 6] == ['', '  Command sets'], rows
    # The program's own set, here its checkout's, comes last.
    builtin = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'sets', 'scramjet')
    home = os.path.expanduser('~')
    builtin = '~' + builtin[len(home):] if builtin.startswith(home + os.sep) else builtin
    assert rows[at + 6:at + 9] == ['    demo      project   ' + os.path.join(project, '.scramjet', 'demo'),
                                   '    tools     project   ' + os.path.join(project, '.scramjet', 'tools'),
                                   '    scramjet  built in  ' + builtin], rows
    # The note under the list says the whole problem, which the row cuts, and that Enter opens the
    # settings file, which has it.
    note = ' '.join(row.strip() for row in rows[-4:]).strip()
    assert note.startswith('settings: ' + settings_path(listing)), rows
    assert note.endswith('followUpMode must be "all" or "one-at-a-time"; ignored Enter opens %s.'
                         % settings_path(listing)), rows
    send(b'\x1b[F')
    project_file = os.path.join(project, '.scramjet', 'autonomy.yaml')
    rows = on_screen('\n  ' + project_file + '\n')
    (selected,) = [row for row in rows if row.startswith('\u203a')]
    assert selected.split() == ['\u203a', project_file, 'next', 'steps,', 'this', 'project'], rows
    assert '  Settings files' in rows, rows
    note = ' '.join(row.strip() for row in rows[rows.index('  ' + project_file) + 1:])
    assert note == "What follows each command in this project; Scramjet 1 reads it too. Not there " \
        "yet: changing a next step for this project writes it.", rows
    # Enter on a row without a file leaves the list as it was.
    send(b'\r')
    read(.3)
    assert [row for row in shown() if row.startswith('\u203a')] == [selected], shown()
    # On a command, it opens the command's file in the editor, and the session reads what changed.
    select_row(read, shown, send, '/demo:greet', b'\x1b[A')
    send(b'\r')
    rows = on_screen('\u203a   /demo:greet             Greet someone kindly')
    assert ' Reloaded settings, keybindings, themes, providers, command sets, agents, skills and context files' in rows, rows
    assert rows.count(attention) == 2, rows
    # On a link that leads nowhere, it asks before removing the link; Escape keeps it.
    rows = select_row(read, shown, send, 'agents: ', b'\x1b[A')
    note = ' '.join(row.strip() for row in rows[-3:]).strip()
    assert note.endswith('A link that leads nowhere: Enter removes it once you confirm.'), rows
    send(b'\r')
    rows = on_screen('Remove this broken link?')
    assert '\u2192 Keep it' in rows and '  Remove ' + stale_agent in rows, rows
    assert '     It leads to %s, which is not there. Only the link goes.' % stale_target in rows, rows
    send(b'\x1b')
    on_screen('Installed  \u2191\u2193 move')
    assert os.path.islink(stale_agent)
    send(b'\r')
    on_screen('Remove this broken link?')
    send(b'\x1b[B\r')
    rows = on_screen('Removed %s, a link to' % stale_agent)
    assert not os.path.lexists(stale_agent)
    # What was loaded is read again, and the list no longer has it.
    after = ' 2 problems in what was loaded: see Installed in /settings'
    rows = on_screen(after)
    assert not any(row.startswith('    agents: ') for row in rows), rows
    # The settings file opened from its own row comes back on that row, not on its problem's.
    send(b'\x1b[F')
    rows = select_row(read, shown, send, settings_path(listing), b'\x1b[A')
    (selected,) = [row for row in rows if row.startswith('\u203a')]
    assert not selected.startswith('\u203a   settings: '), rows
    send(b'\r')
    end = time.monotonic() + 10
    while not os.path.exists(settings_opened):
        assert time.monotonic() < end, shown()
        read(.05)
    read(.5)
    rows = on_screen('Installed  \u2191\u2193 move')
    assert [row for row in rows if row.startswith('\u203a')] == [selected], rows
    send(b'\x1b')
    on_screen('\u203a ' + setting('Installed', '2 problems'))
    send(b'\x1b')
    ending(read, output, ['\u2500' * 119, '>'], columns=120, rows=40)
    send(b'/reload\r')
    end = time.monotonic() + 10
    while (rows := shown()).count(after) < 2:
        assert time.monotonic() < end, rows
        read(.05)
    send(b'\x04')


def project_agent_approval(read, until, send, output):
    shown, on_screen = full_screen(120, 40)(read, output)
    on_screen('\u2500' * 20)
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b[A' * 8 + b'\r')
    on_screen('Installed  \u2191\u2193 move')
    rows = select_row(read, shown, send, 'helper', b'\x1b[B')
    (selected,) = [row for row in rows if row.startswith('\u203a')]
    assert selected.split() == ['\u203a', 'helper', 'project', 'approved'], rows
    note = ' '.join(row.strip() for row in rows[rows.index('  ' + helper_agent) + 1:]).strip()
    assert note.endswith("You approved running this project's agents with this file as it is; Enter opens it or "
                         "forgets the approval. Helps. Tools: the main agent's read-only ones. Model: the main "
                         "agent's."), rows
    # Enter asks whether to open the file or forget; Escape does neither.
    send(b'\r')
    rows = on_screen('Open it, or forget the approval?')
    assert '\u2192 Open ' + helper_agent in rows, rows
    assert "  Forget the approval of this project's agents" in rows, rows
    send(b'\x1b')
    on_screen('Installed  \u2191\u2193 move')
    send(b'\r')
    on_screen('Open it, or forget the approval?')
    send(b'\x1b[B\r')
    rows = on_screen("Forgot the approval of this project's agents")
    (selected,) = [row for row in rows if row.startswith('\u203a')]
    assert selected.split() == ['\u203a', 'helper', 'project', 'not', 'approved'], rows
    assert json.load(open(agent_approvals)) == {other_agent: 'f' * 64}
    send(b'\x1b')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b')
    ending(read, output, ['\u2500' * 119, '>'], columns=120, rows=40)
    send(b'\x04')


def installed_edited_during_turn(read, until, send, output):
    shown, on_screen = full_screen(120, 40)(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running 1s')
    # Opened before the turn's next request, which waits for it; what changed is read once it ends.
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b[A' * 8 + b'\r')
    on_screen('Installed  \u2191\u2193 move \u00b7 Enter edit \u00b7 Esc back')
    select_row(read, shown, send, '/demo:greet', b'\x1b[B')
    send(b'\r')
    rows = on_screen(greet_file + ' changed; run /reload once the turn ends')
    text = '\n'.join(rows)
    assert 'Reloaded' not in text and 'Done.' not in text, text
    (selected,) = [row for row in rows if row.startswith('\u203a')]
    assert selected.split() == ['\u203a', '/demo:greet', 'Greet', 'someone'], rows
    send(b'\x1b')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b')
    on_screen('Done.')
    ended(read, output, 120, 40)
    send(b'/reload\r')
    on_screen('Reloaded settings, keybindings, themes, providers, command sets, agents, skills and context files')
    send(b'/demo:g')
    on_screen('\u2192 /demo:greet  <name> \u2014 Greet someone kindly')
    send(b'\x03')
    ending(read, output, ['\u2500' * 119, '>'], columns=120, rows=40)
    send(b'\x04')


def questions(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'pick\r')
    # Typed before the question shows: kept for the next prompt, and it chooses nothing.
    read(.3)
    send(b'later')
    on_screen('> later')
    question_gate.set()
    rows = on_screen('Which one?')
    read(.6)
    text = '\n'.join(rows)
    assert '\u2192 Beta' in text and 'the second' in text, text
    send(b'\x1b[A')
    on_screen('\u2192 Alpha')
    send(b'\r')
    on_screen('\u2192 Alpha \u2014 the first')
    on_screen('Chose alpha.')
    ending(read, output, ['> later'])
    send(b'\x7f' * 5 + b'go\r')
    on_screen('Commit now?')
    read(.6)
    send(b'\x1b')
    # The turn ends without another request; the server has no response for one.
    on_screen('Cancelled')
    ended(read, output)
    send(b'\x04')


def typed_answer(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'commit\r')
    on_screen('Commit now?')
    on_screen('Type something.')
    read(.6)
    # Up from the first option wraps to the last row; typing there opens its field.
    send(b'\x1b[A')
    on_screen('\u2192 Type something.')
    send(b'after lunch')
    on_screen('\u2192 after lunch')
    on_screen('Enter send')
    send(b'\r')
    on_screen('Answer: after lunch')
    on_screen('Later then.')
    ended(read, output)
    send(b'\x04')


def questions_resumed(read, until, send, output):
    shown, on_screen = full_screen(rows=40)(read, output)
    rows = on_screen('Cancelled')
    text = '\n'.join(rows)
    for expected in [' \u203a pick', 'Which one?', '\u2192 Alpha \u2014 the first', ' \u203a go', 'Commit now?']:
        assert expected in text, (expected, text)
    send(b'\x04')


def next_steps(read, until, send, output):
    # Tall enough for the whole flow.
    shown, on_screen = full_screen(rows=50)(read, output)
    on_screen('\u2500' * 20)
    send(b'/flow:step one\r')
    on_screen(' handoff  completed')
    # The steps the model offered, the recommended one selected, each reason under it.
    rows = on_screen('Select next step')
    read(.6)
    text = '\n'.join(rows)
    for expected in ['\u2192 0: /flow:step two', 'Do the second.', '1: /flow:done',
                     'model: GPT-6 Luna (test/gpt-6-luna) \u00b7 \u2190\u2192 change',
                     'effort: medium \u00b7 Shift+Tab cycle', 'session: this one \u00b7 Tab change']:
        assert expected in text, (expected, text)
    assert '(fresh session)' not in text, text
    # Tab makes the step start a fresh session, which the model did not ask for.
    send(b'\t')
    on_screen('\u2192 0: /flow:step two (fresh session)')
    on_screen('session: fresh \u00b7 Tab change')
    # Right chooses the model the step runs with, Shift+Tab its effort, among the model's levels.
    send(b'\x1b[C')
    on_screen('model: GPT-6 Sol (test/gpt-6-sol)')
    send(b'\x1b[Z\x1b[Z')
    on_screen('effort: xhigh \u00b7 Shift+Tab cycle')
    send(b'\r')
    # Run as if typed, in the new session, with them; the status check after its reply offers a
    # step that the project's edge chains without asking.
    rows = on_screen('Second done.')
    text = '\n'.join(rows)
    assert ' \u203a /flow:step two' in rows and 'New session started' not in text, rows
    assert text.index('Next step runs with gpt-6-sol \u00b7 thinking xhigh') \
        < text.index(' \u203a /flow:step two'), text
    rows = on_screen('All done.')
    text = '\n'.join(rows)
    assert text.index('\u2192 /flow:done \u2014 Finish.') < text.index(' \u203a /flow:done') < text.index('All done.'), text
    send(b'/flow:step three\r')
    on_screen('Select next step')
    read(.6)
    send(b'\x1b')
    rows = on_screen('Cancelled')
    assert '- /flow:step four \u2014 Again.' in rows, rows
    # Above the new session's start, the session left shows in a block with its command and
    # what it reported.
    send(b'\x1b[5~' * 2)
    text = '\n'.join(on_screen('[session] /flow:step one \u00b7 '))
    block = text.index('[session] /flow:step one \u00b7 ')
    assert block < text.index('Done.') < text.index('Next step runs with gpt-6-sol'), text
    assert '(click or Alt+O to' in text and 'show its conversation)' in text, text
    # Ctrl+O leaves it closed; Alt+O opens it.
    send(b'\x0f')
    read(.6)
    assert 'show its conversation)' in '\n'.join(shown()), shown()
    send(b'\x1bo')
    on_screen('hide its conversation)')
    send(b'\x04')


def next_steps_resumed(read, until, send, output):
    shown, on_screen = full_screen(rows=50)(read, output)
    # Each record shows where it showed when chosen, or when the list was dismissed.
    text = '\n'.join(on_screen('Cancelled'))
    chosen, chained = text.index('\u2192 /flow:done \u2014 Finish.'), text.index(' \u203a /flow:done')
    assert chosen < chained < text.index('- /flow:step four \u2014 Again.'), text
    # The session before it in the chain, above its conversation.
    send(b'\x1b[5~' * 2)
    text = '\n'.join(on_screen('[session] /flow:step one \u00b7 '))
    assert text.index('[session] /flow:step one') < text.index(' \u203a /flow:step two'), text
    send(b'\x04')


def suggested_steps(read, until, send, output):
    shown, on_screen = full_screen(rows=50)(read, output)
    on_screen('\u2500' * 20)
    send(b'what next?\r')
    # Once the turn ends, the steps the agent suggested, with the effort they run with.
    rows = on_screen('Agent suggests a next step')
    read(.6)
    text = '\n'.join(rows)
    for expected in ['Pick one.', '\u2192 0: /flow:step two', '[recommended] Go on.',
                     'effort: medium \u00b7 Shift+Tab cycle']:
        assert expected in text, (expected, text)
    assert text.index('Pick one.') < text.index('Agent suggests a next step'), text
    read(.6)
    send(b'\r')
    # Run as if typed, after the record of the choice.
    rows = on_screen(' \u203a /flow:step two')
    text = '\n'.join(rows)
    assert text.index('Agent-suggested next step:\n\u2192 /flow:step two \u2014 Go on.') < text.index(' \u203a /flow:step two'), text
    on_screen(' handoff  completed')
    send(b'again\r')
    on_screen('Agent suggests a next step')
    read(.6)
    # Tab on a text step puts it in the editor, to change before sending.
    send(b'\x1b[B')
    on_screen('session: this one \u00b7 Tab edit first')
    send(b'\t')
    rows = on_screen('> Explain more')
    assert '  /flow:done \u2014 Finish.' in rows and '\u2192 Explain more \u2014 Ask.' in rows, rows
    send(b'\r')
    on_screen('Last one.')
    on_screen('Agent suggests a next step')
    read(.6)
    # Enter on a text step sends it at once, as a command step runs.
    send(b'\x1b[B\r')
    rows = on_screen('Sent at once.')
    text = '\n'.join(rows)
    record = text.index('Agent-suggested next step:\n  /flow:done \u2014 Finish.\n\u2192 Explain more \u2014 Ask.')
    assert record < text.index(' \u203a Explain more') < text.index('Sent at once.'), text
    on_screen('Agent suggests a next step')
    read(.6)
    send(b'\x1b')
    rows = on_screen('Cancelled')
    assert '- /flow:done \u2014 Finish.' in rows, rows
    send(b'\x04')


def dispatched_prompt_shows_escapes(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/flow:step hostile\r')
    # The model wrote the chained step: its control characters show escaped, never raw.
    rows = on_screen('Finished hostile.')
    assert ' \u203a /flow:done \\u{1b}]0;pwned\\u{7}' in rows, rows
    assert b'\x1b]0;pwned' not in output, 'a next step wrote an escape sequence to the terminal'
    send(b'\x04')


def parked_question(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/flow:step ask\r')
    rows = on_screen('Waiting for your reply')
    assert 'Which colour?' in '\n'.join(rows), rows
    send(b'\x04')


def parked_question_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    rows = on_screen('Waiting for your reply')
    assert 'Which colour?' in '\n'.join(rows), rows
    send(b'blue\r')
    # The reply resumes the command the session saved as waiting for it: its turn gets the
    # status check, and the step the report offers is listed.
    on_screen('Used blue.')
    on_screen(' handoff  completed')
    rows = on_screen('Select next step')
    read(.6)
    assert '\u2192 0: /flow:step again' in rows, rows
    send(b'\x1b')
    rows = on_screen('Cancelled')
    assert '- /flow:step again \u2014 Ask again.' in rows, rows
    send(b'\x04')


def abandoned_command(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/flow:step x\r')
    # The model's summary, then the choice, Keep working selected: Enter keeps the command.
    rows = on_screen('\u2192 Keep working')
    read(.6)
    text = '\n'.join(rows)
    for expected in ['Abandon /flow:step?', 'Half done: the parser is in, its tests are not.',
                     'No next step will run.', '  Abandon']:
        assert expected in text, (expected, text)
    send(b'\r')
    on_screen('keep /flow:step running')
    on_screen('\u2192 Keep working')
    read(.6)
    send(b'\x1b[A\r')
    on_screen('The user confirmed: /flow:step is abandoned')
    rows = ended(read, output)
    text = '\n'.join(rows)
    assert 'The user confirmed: /flow:step is abandoned' in text, text
    assert 'Select next step' not in text and 'Next step' not in text, text
    send(b'\x04')


def credentials_hidden_when_unattended(read, until, send, output):
    # Tall enough for the whole flow.
    shown, on_screen = full_screen(rows=70)(read, output)
    on_screen('\u2500' * 20)
    send(b'/flow:step one\r')
    # Typed, and then chosen from the steps offered: the user's turns see the credential stores.
    rows = on_screen('Select next step')
    read(.6)
    assert ' FAKE-netrc-secret' in rows and '\u2192 0: /flow:step two' in rows, rows
    send(b'\r')
    on_screen(' \u203a /flow:step two')
    on_screen(' FAKE-netrc-secret')
    # Chained by the project's edge, no one started it: they are hidden, the rest is writable.
    rows = on_screen('Finished.')
    chained = rows.index(' \u203a /flow:done')
    assert ' ran-42' in rows[chained:] and 'FAKE-' not in '\n'.join(rows[chained:]), rows
    send(b'\x04')


def autopilot(read, until, send, output):
    shown, on_screen = full_screen(rows=70)(read, output)
    on_screen('\u2500' * 20)
    send(b'/autopilot maybe\r')
    on_screen('Usage: /autopilot on|off|status')
    send(b'/autopilot\r')
    on_screen('Autopilot is off')
    send(b'/autopilot on\r')
    on_screen('Autopilot is on')
    send(b'/flow:step one\r')
    # The recommended step is chosen when nothing is pressed, and runs unattended.
    rows = on_screen('auto-selects in 3s')
    assert '\u2192 0: /flow:step two' in rows, rows
    on_screen('auto-selects in 2s')
    rows = on_screen('Stepped.')
    chosen = rows.index('\u2192 /flow:step two \u2014 Go on.')
    assert ' \u203a /flow:step two' in rows[chosen:] and ' ran-42' in rows[chosen:], rows
    assert 'FAKE-' not in '\n'.join(rows[chosen:]), rows
    # A key stops the countdown: the list waits for the user.
    on_screen('auto-selects in 3s')
    send(b'\x1b[B')
    rows = on_screen('\u2192 1: /flow:step four')
    assert 'auto-selects' not in '\n'.join(rows), rows
    read(3.5)
    assert 'Select next step' in '\n'.join(shown()), shown()
    send(b'\x1b')
    on_screen('Cancelled')
    send(b'/autopilot off\r')
    on_screen('Autopilot is off')
    send(b'/autopilot on\r')
    end = time.monotonic() + 10
    while '\n'.join(shown()).count('Autopilot is on') < 2:
        assert time.monotonic() < end, shown()
        read(.05)
    send(b'\x04')


def autopilot_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/autopilot status\r')
    on_screen('Autopilot is on')
    send(b'\x04')


def next_step_settings(read, until, send, output):
    shown, on_screen = full_screen(columns=100, rows=40)(read, output)
    on_screen('\u2500' * 20)
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b[A' * 10)
    rows = on_screen('\u203a ' + setting(
        'Next steps', 'continue automatically: 1 \u00b7 ask me: 2 \u00b7 suggested: 1'))
    assert '  ' + setting('Autopilot', 'off') in rows, rows
    # Each command's steps under it (the built-in /scramjet:troubleshoot's too, whose step to
    # /mach12:issue-create widens the column): what follows each, and where that is set; first, applying
    # what the set suggests where nothing is set (its suggestion for /flow:done is set already).
    send(b'\r')
    rows = on_screen('Next steps  \u2191\u2193 move \u00b7 Enter or \u2190\u2192 change \u00b7 Esc back')
    at = rows.index('  After /flow:step')
    assert rows[at - 2:at + 4] == [
        '\u203a Apply 1 suggested setting',
        '',
        '  After /flow:step',
        '    \u2192 /flow:step            ask me \u00b7 as any other command \u00b7 suggested: continue automatically',
        '    \u2192 /flow:done            continue automatically \u00b7 this project',
        '    \u2192 any other command     ask me \u00b7 all projects',
    ], rows
    assert 'for the steps marked "suggested" below, which you have not set yourself' in \
        ' '.join(row.strip() for row in rows), rows
    send(b'\x1b[B')
    rows = on_screen('\u203a   \u2192 /flow:step ')
    note = ' '.join(row.strip() for row in rows)
    assert 'When /flow:step finishes and recommends /flow:step, the next steps wait' in note, rows
    assert 'flow suggests: continue automatically.' in note, rows
    send(b'\r')
    rows = on_screen('After /flow:step \u2192 /flow:step  \u2191\u2193 move')
    assert '\u2713' not in '\n'.join(rows), rows
    assert 'autonomy.yaml. flow suggests this.' in ' '.join(row.strip() for row in rows), rows
    send(b'\x1b')
    on_screen('\u203a   \u2192 /flow:step ')
    send(b'\x1b[A\r')
    rows = on_screen('Apply 1 suggested setting  \u2191\u2193 move')
    note = ' '.join(row.strip() for row in rows)
    assert 'Saved for all projects in' in note and \
        'autonomy.yaml: /flow:step \u2192 /flow:step: continue automatically.' in note, rows
    send(b'\r')
    rows = on_screen('\u203a   \u2192 /flow:step            continue automatically \u00b7 all projects')
    assert 'Apply' not in '\n'.join(rows), rows
    # Autopilot decides: the project's setting goes, and the one for any other command holds.
    send(b'\x1b[B\r')
    rows = on_screen('\u203a Continue automatically, in this project \u2713')
    send(b'\x1b[F')
    rows = on_screen('\u203a Autopilot decides')
    note = ' '.join(row.strip() for row in rows)
    assert "Takes its setting out of this project's file. The setting for any other command still holds" \
        in note, rows
    send(b'\r')
    on_screen('\u203a   \u2192 /flow:done            ask me \u00b7 as any other command')
    send(b'\x1b')
    on_screen('\u203a ' + setting('Next steps', 'continue automatically: 1 \u00b7 ask me: 2'))
    send(b'\x1b[A\r')
    on_screen('\u203a ' + setting('Autopilot', 'on'))
    send(b'\x1b')
    ending(read, output, ['\u2500' * 99, '>'], columns=100, rows=40)
    # Chained by the setting just made, unasked; then held for the user, autopilot on as it is.
    send(b'/flow:step one\r')
    rows = on_screen('Chained.')
    assert ' \u203a /flow:step two' in rows, rows
    rows = on_screen('Select next step')
    read(.6)
    assert 'auto-selects' not in '\n'.join(rows), rows
    send(b'\x1b')
    on_screen('Cancelled')
    send(b'\x04')


def printed_hides_credentials(read, until, send, output):
    mark = until(b'Peeked.', until(b'ran-42'))
    assert b'FAKE-' not in output, bytes(output)


def printed_with_credentials(read, until, send, output):
    until(b'Peeked.', until(b'FAKE-env-secret', until(b'FAKE-netrc-secret')))


def printed_package_stores(read, until, send, output):
    # Without the package that names them, they are files like any other.
    until(b'Peeked.', until(b'FAKE-package-file', until(b'FAKE-package-store')))


def package_stores_kept_by_reload(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # Broken, the package's file names no stores; those it named before stay hidden.
    with open(os.path.join(package, 'models.json'), 'w') as file:
        file.write('{')
    send(b'/reload\r')
    on_screen('Reloaded settings')
    send(b'peek\r')
    until(b'Peeked.', until(b'ran-42'))
    assert b'FAKE-package' not in output, bytes(output)
    send(b'\x04')


def printed_question(read, until, send, output):
    # Without the full screen, a question's options are numbered and answered by a line, which shows.
    mark = until(b'  2. Beta \xe2\x80\x94 the second [recommended]\r\n', until(b'Choose an option'))
    mark = until(b'  3. Type something.\r\n', mark)
    mark = until(b'Choice [1-3, Enter = 2]: ', mark)
    send(b'1\r')
    until(b'Chose alpha.', until(b'1\r\n', mark))


def printed_typed(read, until, send, output):
    # The last row reads an answer of the user's own from the next line.
    mark = until(b'Choice [1-3, Enter = 2]: ', until(b'  3. Type something.\r\n'))
    send(b'3\r')
    mark = until(b'Answer: ', mark)
    send(b'Gamma, the third\r')
    until(b'Chose gamma.', mark)

greet = os.path.join(project, '.scramjet', 'demo', 'commands')
os.makedirs(greet)
with open(os.path.join(greet, 'demo:greet.md'), 'w') as file:
    file.write('---\ndescription: Greet someone\nargument-hint: "<name>"\n---\n'
               'Greet $1 warmly.\n\n<user-context>\n$ARGUMENTS\n</user-context>\n')
echo = os.path.join(project, '.scramjet', 'tools', 'commands')
os.makedirs(echo)
with open(os.path.join(echo, 'tools:echo.md'), 'w') as file:
    file.write('Echo $@')
known = set(session_files())
run([], command_sets, serve_items([[message('Greeted.')], [report('call_1')], [message('Echoed.')],
                                   [message('Still here.')], [message('Still at it.')],
                                   [message('Nearly there.')]]))
run(['--continue'], command_sets_resumed, rows=40)
(commanded,) = set(session_files()) - known
lines = list(map(json.loads, open(commanded)))
checks = [line['content'] for line in lines if line.get('_scramjet_probe')]
assert all(check.startswith('Status check for `/') for check in checks), checks
assert [check.split('`')[1] for check in checks] == ['/demo:greet'] + ['/tools:echo'] * 3, checks
users = [line for line in lines if line.get('role') == 'user' and not line.get('_scramjet_probe')]
assert users == [
    {'role': 'user', '_scramjet_typed': '/demo:greet Ada "the reader"',
     'content': '<scramjet-command name="demo:greet">\nGreet Ada warmly.\n\n<user-context>\nAda the reader\n'
                '</user-context>\n</scramjet-command>'},
    {'role': 'user', '_scramjet_typed': '/tools:echo a  b',
     'content': '<scramjet-command name="tools:echo">\nEcho a b\n</scramjet-command>'},
], users
pdf = os.path.join(project, '.scramjet', 'skills', 'pdf', 'SKILL.md')
os.makedirs(os.path.dirname(pdf))
with open(pdf, 'w') as file:
    file.write('---\nname: pdf\ndescription: Fills PDF forms.\n---\n\nUse ./fill.sh\n')
bodies = []
known = set(session_files())
run([], skills, serve_items([[message('Filled.')]], bodies=bodies))
(skilled,) = set(session_files()) - known
users = [line for line in map(json.loads, open(skilled)) if line.get('role') == 'user']
assert users == [{'role': 'user', '_scramjet_typed': '/skill:pdf form.pdf',
                  'content': '<skill name="pdf" location="%s">\nReferences are relative to %s.\n\n'
                             'Use ./fill.sh\n</skill>\n\nform.pdf' % (pdf, os.path.dirname(pdf))}], users
assert '<location>%s</location>' % pdf in bodies[0]['instructions'], bodies[0]['instructions']
shutil.rmtree(os.path.join(project, '.scramjet', 'skills'))
fresh_command = os.path.join(project, '.scramjet', 'fresh', 'commands', 'fresh:hi.md')
reloading = config_home('reloading')
reload_gate = threading.Event()
bodies = []
run([], reloads, serve_items([[message('Hi.')], [message('Checked.')]], reload_gate, bodies=bodies),
    variables={'XDG_CONFIG_HOME': reloading}, columns=200)
assert bodies[0]['input'][0] == {'role': 'user', 'content': '<scramjet-command name="fresh:hi">\nSay hi to '
                                 'there.\n</scramjet-command>'}, bodies[0]['input']
assert '\n- /fresh:hi: Say hi\n' in bodies[0]['instructions'], bodies[0]['instructions']
assert [tool['name'] for tool in bodies[0]['tools']][:2] == ['read', 'bash'], bodies[0]['tools']
assert not {'edit', 'write'} & {tool['name'] for tool in bodies[0]['tools']}, bodies[0]['tools']
shutil.rmtree(os.path.join(project, '.scramjet', 'fresh'))
listing = config_home('installed', '{"followUpMode": "each", "skills": ["missing-skill"]}')
greet_file = os.path.join(greet, 'demo:greet.md')
greet_text = open(greet_file).read()
# Checks it is given the command's file, then changes the command's description; given the
# settings file, notes it and leaves it as it is.
greet_edit = os.path.join(work, 'edit-greet.sh')
settings_opened = os.path.join(work, 'settings-opened')
with open(greet_edit, 'w') as script_file:
    script_file.write('#!/bin/sh\n[ "$1" = "%s" ] && touch "%s" && exit 0\n'
                      '[ "$1" = "%s" ] || exit 1\n'
                      'sed -i "s/^description: Greet someone$/description: Greet someone kindly/" "$1"\n'
                      % (settings_path(listing), settings_opened, greet_file))
os.chmod(greet_edit, 0o755)
stale_agent = os.path.join(listing, 'scramjet', 'agents', 'stale.md')
stale_target = os.path.join(work, 'gone', 'stale.md')
os.makedirs(os.path.dirname(stale_agent))
os.symlink(stale_target, stale_agent)
run([], installed_view, variables={'XDG_CONFIG_HOME': listing, 'VISUAL': greet_edit}, columns=120, rows=40)
assert 'description: Greet someone kindly\n' in open(greet_file).read()
with open(greet_file, 'w') as file:
    file.write(greet_text)
approving = os.path.join(work, 'state-approving')
agent_approvals = os.path.join(approving, 'scramjet', 'approved-agents.json')
helper_agent = os.path.join(project, '.scramjet', 'agents', 'helper.md')
other_agent = os.path.join(work, 'other', '.scramjet', 'agents', 'helper.md')
helper_text = '---\nname: helper\ndescription: Helps.\n---\nHelp.\n'
os.makedirs(os.path.dirname(helper_agent))
os.makedirs(os.path.dirname(agent_approvals))
with open(helper_agent, 'w') as file:
    file.write(helper_text)
with open(agent_approvals, 'w') as file:
    json.dump({helper_agent: hashlib.sha256(helper_text.encode()).hexdigest(), other_agent: 'f' * 64}, file)
run([], project_agent_approval, variables={'XDG_STATE_HOME': approving}, columns=120, rows=40)
shutil.rmtree(os.path.dirname(helper_agent))
run([], installed_edited_during_turn, serve_items([
    [tool_call('call_1', 'bash', {'command': 'sleep 2'})],
    [message('Done.')],
]), variables={'VISUAL': greet_edit}, columns=120, rows=40)
with open(greet_file, 'w') as file:
    file.write(greet_text)
question_gate = threading.Event()
asking = serve_items([
    [tool_call('call_1', 'get_scramjet_user_input', {
        'type': 'select', 'message': 'Which **one**?', 'recommended': 1,
        'options': [{'value': 'a', 'label': 'Alpha', 'description': 'the first'},
                    {'value': 'b', 'label': 'Beta', 'description': 'the second'}]})],
    [message('Chose alpha.')],
    [tool_call('call_2', 'get_scramjet_user_input', {'type': 'confirm', 'message': 'Commit now?'})],
], question_gate)
known = set(session_files())
run([], questions, asking)
run(['--continue'], questions_resumed, rows=40)
(asked,) = set(session_files()) - known
outputs = [line['output'] for line in map(json.loads, open(asked)) if line.get('type') == 'function_call_output']
assert outputs == ['{"selected":"a"}', '{"cancelled":true}'], outputs
known = set(session_files())
run([], typed_answer, serve_items([
    [tool_call('call_1', 'get_scramjet_user_input', {'type': 'confirm', 'message': 'Commit now?'})],
    [message('Later then.')],
]))
(typed,) = set(session_files()) - known
outputs = [line['output'] for line in map(json.loads, open(typed)) if line.get('type') == 'function_call_output']
assert outputs == ['{"typed":"after lunch"}'], outputs
flow = os.path.join(project, '.scramjet', 'flow', 'commands')
os.makedirs(flow)
with open(os.path.join(flow, 'flow:step.md'), 'w') as file:
    file.write('---\nnext:\n  mode: closed\n  candidates:\n    - name: flow:step\n    - name: flow:done\n---\nStep $1.\n')
with open(os.path.join(flow, 'flow:done.md'), 'w') as file:
    file.write('Finish.\n')
with open(os.path.join(project, '.scramjet', 'autonomy.yaml'), 'w') as file:
    file.write('edges:\n  flow:step:\n    flow:done: chain\n')
known = set(session_files())
bodies = []
routing = config_home('routing')
route_models = [model(id, levels, name=name)
                for id, name, levels in [('gpt-6-luna', 'GPT-6 Luna', ['low', 'medium', 'high']),
                                         ('gpt-6-sol', 'GPT-6 Sol', ['low', 'medium', 'high', 'xhigh'])]]
run([], next_steps, serve_items([
    [report('call_1', [('/flow:step two', False, 'Do the second.'), ('/flow:done', False, 'Stop here.')], 0)],
    [message('Second done.')],
    [report('call_2', [('/flow:done', False, 'Finish.')], 0)],
    [message('All done.'), report('call_3')],
    [report('call_4', [('/flow:step four', False, 'Again.')], 0)],
], models=route_models, bodies=bodies), variables={'XDG_CONFIG_HOME': routing},
    rows=50)
first, second = sorted(set(session_files()) - known)
# The chosen model and effort take the step's requests and those after it, from the new session.
routes = [(body['model'], body['reasoning']['effort']) for body in bodies]
assert routes == [('gpt-6-luna', 'medium')] + [('gpt-6-sol', 'xhigh')] * 4, routes
switches = lambda path: [line['model'] for line in map(json.loads, open(path)) if line.get('type') == 'model_change']
assert 'test/gpt-6-sol' not in switches(first) and switches(second)[-1] == 'test/gpt-6-sol', (switches(first), switches(second))
assert saved_levels(second)[-1] == 'xhigh' and 'xhigh' not in saved_levels(first), saved_levels(second)
assert saved(routing) == {
    'effortLevel': 'xhigh', 'defaultProvider': 'test', 'defaultModel': 'gpt-6-sol'}
prompts = lambda path: [line.get('_scramjet_typed') for line in map(json.loads, open(path))
                        if line.get('role') == 'user' and not line.get('_scramjet_probe')]
assert prompts(first) == ['/flow:step one'], prompts(first)
assert prompts(second) == ['/flow:step two', '/flow:done', '/flow:step three'], prompts(second)
# Each choice is recorded as Scramjet records it, the one before a new session in the session left.
records = lambda path: [(json.loads(line['arguments'])['outcome'], json.loads(line['arguments'])['selectedIndex'])
                        for line in map(json.loads, open(path)) if line.get('name') == 'scramjet_next_step_selection']
assert records(first) == [('selected', 0)], records(first)
chosen = [json.loads(line['arguments'])['options'][0] for line in map(json.loads, open(first))
          if line.get('name') == 'scramjet_next_step_selection']
assert chosen == [{'message': '/flow:step two', 'reason': 'Do the second.', 'freshSession': True}], chosen
assert records(second) == [('selected', 0), ('dismissed', None)], records(second)
# The two form a chain: the record names the new session, whose header names the one it left.
links = [json.loads(line['arguments']).get('nextSession') for line in map(json.loads, open(first))
         if line.get('name') == 'scramjet_next_step_selection']
assert links == [os.path.abspath(second)], (links, second)
header = json.loads(open(second).readline())
assert header['parentSession'] == os.path.abspath(first) and header['nextStep'] is True, header
assert 'parentSession' not in json.loads(open(first).readline())
# The chained command's model sees the record as a note before the command's prompt, not as a call.
kinds = [item.get('name') or item.get('type') or item.get('role') for item in bodies[3]['input']]
assert kinds[-3:] == ['function_call_output', 'user', 'user'], kinds
assert 'scramjet_next_step_selection' not in kinds, kinds
note = bodies[3]['input'][-2]['content']
assert note.startswith('<system-reminder>') and '→ /flow:done' in note, note
run(['--continue'], next_steps_resumed, rows=50)
suggest = lambda call_id, steps, recommended: tool_call(call_id, 'handoff', {
    'next_steps': [{'message': text, 'fresh_session': False, 'reason': reason} for text, reason in steps],
    'recommended_next_step': recommended})
known = set(session_files())
run([], suggested_steps, serve_items([
    # A handoff ends the turn, after the text of its response.
    [message('Pick one.'), suggest('call_1', [('/flow:step two', 'Go on.')], 0)],
    [report('call_2')],
    [message('Or this.'), suggest('call_3', [('/flow:done', 'Finish.'), ('Explain more', 'Ask.')], 0)],
    [message('Last one.'), suggest('call_4', [('/flow:done', 'Finish.'), ('Explain more', 'Ask.')], 0)],
    [message('Sent at once.'), suggest('call_5', [('/flow:done', 'Finish.')], 0)],
], models=route_models[:1]), rows=50)
(suggested,) = set(session_files()) - known
records = [json.loads(line['arguments']) for line in map(json.loads, open(suggested))
           if line.get('name') == 'scramjet_next_step_selection']
assert [(r['outcome'], r['selectedIndex'], r['source'], r['sourceCommand']) for r in records] == [
    ('selected', 0, 'suggestion', None), ('selected', 1, 'suggestion', None),
    ('selected', 1, 'suggestion', None), ('dismissed', None, 'suggestion', None)], records
run([], dispatched_prompt_shows_escapes, serve_items([
    [report('call_1', [('/flow:done \x1b]0;pwned\x07', False, 'Finish.')], 0)],
    [message('Finished hostile.'), report('call_2')],
]))
known = set(session_files())
run([], parked_question, serve_items([
    [tool_call('call_1', 'get_scramjet_user_input', {'type': 'freetext', 'message': 'Which colour?'})],
]))
run(['--continue'], parked_question_resumed, serve_items([
    [message('Used blue.')],
    [report('call_2', [('/flow:step again', False, 'Ask again.')], 0)],
]))
(parked,) = set(session_files()) - known
known = set(session_files())
abandon = {'summary': 'Half done: the parser is in, its tests are not.', 'status': 'abandoned'}
run([], abandoned_command, serve_items([
    [tool_call('call_1', 'handoff', abandon)],
    [tool_call('call_2', 'handoff', abandon)],
]))
(abandoned,) = set(session_files()) - known
lines = list(map(json.loads, open(abandoned)))
outputs = [line['output'] for line in lines if line.get('type') == 'function_call_output']
assert outputs == ['The user chose to keep /flow:step running: go on with its work.',
                   'The user confirmed: /flow:step is abandoned, and no next step will run.'], outputs
states = [line['command'] for line in lines if line.get('type') == 'command_state']
assert states == ['flow:step', None], states
lines = list(map(json.loads, open(parked)))
checks = [line['content'] for line in lines if line.get('_scramjet_probe')]
assert [check.split('`')[1] for check in checks] == ['/flow:step'], checks
states = [line['command'] for line in lines if line.get('type') == 'command_state']
assert states == ['flow:step', None], states
fake_home = os.path.join(work, 'home')
os.makedirs(fake_home)
with open(os.path.join(fake_home, '.netrc'), 'w') as file:
    file.write('FAKE-netrc-secret\n')
# Nothing is hidden by default; these journeys ask for it when unattended.
unattended = config_home('unattended', '{"hideCredentials": "unattended"}')
in_fake_home = {'HOME': fake_home, 'FAKE_API_TOKEN': 'FAKE-env-secret', 'XDG_CONFIG_HOME': unattended}
peek = lambda call_id: tool_call(call_id, 'bash', {
    'command': 'cat ~/.netrc; printenv FAKE_API_TOKEN; echo ran-$((6*7)) | tee made.txt'})
known = set(session_files())
run([], credentials_hidden_when_unattended, serve_items([
    [peek('call_1')],
    [report('call_2', [('/flow:step two', False, 'Choose.')], 0)],
    [peek('call_3')],
    [report('call_4', [('/flow:done', False, 'Finish.')], 0)],
    [peek('call_5')],
    [message('Finished.'), report('call_6')],
]), variables=in_fake_home, rows=70)
(peeked,) = set(session_files()) - known
outputs = [line['output'] for line in map(json.loads, open(peeked))
           if line.get('type') == 'function_call_output' and line['call_id'] in ('call_1', 'call_3', 'call_5')]
assert outputs == ['FAKE-netrc-secret\nFAKE-env-secret\nran-42\n'] * 2 + ['ran-42\n'], outputs
assert open(os.path.join(project, 'made.txt')).read() == 'ran-42\n'
os.remove(os.path.join(project, 'made.txt'))
known = set(session_files())
run([], autopilot, serve_items([
    [report('call_1', [('/flow:step two', False, 'Go on.'), ('/flow:done', False, 'Stop.')], 0)],
    [peek('call_2')],
    [message('Stepped.'), report('call_3', [('/flow:step three', False, 'Again.'),
                                           ('/flow:step four', False, 'Or this.')], 0)],
]), variables=in_fake_home, rows=70)
run(['--continue'], autopilot_resumed)
(piloted,) = set(session_files()) - known
lines = list(map(json.loads, open(piloted)))
assert [line['on'] for line in lines if line.get('type') == 'autopilot'] == [True, False, True], lines
outputs = [line['output'] for line in lines if line.get('call_id') == 'call_2' and 'output' in line]
assert outputs == ['ran-42\n'], outputs
os.remove(os.path.join(project, 'made.txt'))
stepping = config_home('steps')
os.makedirs(os.path.join(stepping, 'scramjet'), exist_ok=True)
with open(os.path.join(stepping, 'scramjet', 'autonomy.yaml'), 'w') as file:
    file.write("edges:\n  flow:step:\n    '*': pause\n")
suggesting = os.path.join(project, '.scramjet', 'flow', 'autonomy-defaults.yaml')
with open(suggesting, 'w') as file:
    file.write('edges:\n  flow:step:\n    flow:step: chain\n    flow:done: pause\n')
known = set(session_files())
run([], next_step_settings, serve_items([
    [report('call_1', [('/flow:step two', False, 'Go on.')], 0)],
    [message('Chained.'), report('call_2', [('/flow:done', False, 'Finish.')], 0)],
]), variables={'XDG_CONFIG_HOME': stepping}, columns=100, rows=40)
os.remove(suggesting)
assert not os.path.exists(os.path.join(project, '.scramjet', 'autonomy.yaml'))
assert open(os.path.join(stepping, 'scramjet', 'autonomy.yaml')).read() == \
    'edges:\n  flow:step:\n    "*": pause\n    flow:step: chain\n'
(stepped,) = set(session_files()) - known
assert [line['on'] for line in map(json.loads, open(stepped)) if line.get('type') == 'autopilot'] == [True]
# `-p` runs unattended: hidden when the settings say so, and by default not.
run(['-p', 'peek'], printed_hides_credentials, serve_items([[peek('call_1')], [message('Peeked.')]]),
    variables=in_fake_home)
run(['-p', 'peek'], printed_with_credentials, serve_items([[peek('call_1')], [message('Peeked.')]]),
    variables=dict(in_fake_home, XDG_CONFIG_HOME=env['XDG_CONFIG_HOME']))
os.remove(os.path.join(project, 'made.txt'))
# An installed package's credentialFiles are hidden as the common stores are.
package = os.path.join(work, 'fake-provider')
os.makedirs(os.path.join(fake_home, '.config', 'fake-provider'))
os.makedirs(package)
for path, text in [(os.path.join(fake_home, '.config', 'fake-provider', 'token'), 'FAKE-package-store\n'),
                   (os.path.join(package, 'key.txt'), 'FAKE-package-file\n'),
                   (os.path.join(package, 'models.json'),
                    json.dumps({'credentialFiles': ['~/.config/fake-provider', 'key.txt']}))]:
    with open(path, 'w') as file:
        file.write(text)
packaged = config_home('packaged', json.dumps({'commandSets': [package], 'hideCredentials': 'unattended'}))
peek_package = lambda call_id: tool_call(call_id, 'bash', {
    'command': 'cat ~/.config/fake-provider/token %s; echo ran-$((6*7))' % os.path.join(package, 'key.txt')})
run(['-p', 'peek'], printed_hides_credentials, serve_items([[peek_package('call_1')], [message('Peeked.')]]),
    variables=dict(in_fake_home, XDG_CONFIG_HOME=packaged))
run(['-p', 'peek'], printed_package_stores, serve_items([[peek_package('call_1')], [message('Peeked.')]]),
    variables=in_fake_home)
packaged_always = config_home('packaged-always', json.dumps({'commandSets': [package], 'hideCredentials': 'always'}))
run([], package_stores_kept_by_reload, serve_items([[peek_package('call_1')], [message('Peeked.')]]),
    variables=dict(in_fake_home, XDG_CONFIG_HOME=packaged_always))
known = set(session_files())
run(['-p', 'pick'], printed_question, serve_items([
    [tool_call('call_1', 'get_scramjet_user_input', {
        'type': 'select', 'message': 'Pick one.', 'recommended': 1,
        'options': [{'value': 'a', 'label': 'Alpha', 'description': 'the first'},
                    {'value': 'b', 'label': 'Beta', 'description': 'the second'}]})],
    [message('Chose alpha.')],
]))
(printed,) = set(session_files()) - known
outputs = [line['output'] for line in map(json.loads, open(printed)) if line.get('type') == 'function_call_output']
assert outputs == ['{"selected":"a"}'], outputs
known = set(session_files())
run(['-p', 'pick'], printed_typed, serve_items([
    [tool_call('call_1', 'get_scramjet_user_input', {
        'type': 'select', 'message': 'Pick one.', 'recommended': 1,
        'options': [{'value': 'a', 'label': 'Alpha'}, {'value': 'b', 'label': 'Beta'}]})],
    [message('Chose gamma.')],
]))
(printed,) = set(session_files()) - known
outputs = [line['output'] for line in map(json.loads, open(printed)) if line.get('type') == 'function_call_output']
assert outputs == ['{"typed":"Gamma, the third"}'], outputs


def publications(read, until, send, output):
    # Tall enough for the whole preview.
    shown, on_screen = full_screen(rows=40)(read, output)
    on_screen('\u2500' * 20)
    send(b'file it\r')
    # Asked first: the exact payload, then the choice, Approve selected.
    rows = on_screen('\u2192 Approve publication')
    read(.6)
    text = '\n'.join(rows)
    for expected in [' create_issue  Fix the parser', 'Provider: github', 'Repository: o/r',
                     'Consequence: publish a new issue', 'It **breaks** on tabs.', 'Create issue in o/r',
                     '  Cancel']:
        assert expected in text, (expected, text)
    send(b'\r')
    rows = on_screen('Filed.')
    assert ' Create issue publication verified:\n https://github.com/o/r/issues/5' in '\n'.join(rows), rows
    # /settings: each set's tools for all its commands, then a row for each command, whatever its
    # allowed-tools say, with whether each asks and who says so.
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    send(b'\x1b[A' * 9)
    on_screen('\u203a ' + setting('Publishing', 'ask me for all'))
    send(b'\r')
    on_screen('Publishing  \u2191\u2193 move \u00b7 Enter or \u2190\u2192 change \u00b7 Esc back')
    tool = lambda label, value: '  ' + label.ljust(len('comment on a pull request')) + '  ' + value
    command_row = '\u203a ' + tool('/pub:post', 'ask me for all')
    end = time.monotonic() + 10
    while command_row not in shown():
        assert time.monotonic() < end, '\n'.join(shown())
        send(b'\x1b[B')
        read(.1)
    rows = shown()
    at = rows.index(command_row)
    assert rows[at - 5].strip() == 'pub', rows
    assert rows[at - 4] == '  ' + tool('create an issue', 'as pub says for each'), rows
    assert rows[at - 3] == '  ' + tool('create a pull request', 'ask me \u00b7 by default'), rows
    # The set's row: what each command goes by without a setting of the user's.
    send(b'\x1b[A' * 4)
    rows = on_screen('\u203a ' + tool('create an issue', 'as pub says for each'))
    note = ' '.join(row.strip() for row in rows)
    assert "When a pub command creates an issue in the project's own repository, it goes by the command's " \
        'own setting, else what pub says, else asks.' in note, rows
    send(b'\r')
    rows = on_screen('When a pub command creates an issue  \u2191\u2193 move')
    assert '\u203a As each pub command says \u2713' in rows, rows
    send(b'\x1b[A' * 2)
    rows = on_screen('\u203a Publish without asking, in this project')
    note = ' '.join(row.strip() for row in rows)
    assert "in the project's own repository only. Saved for this project in" in note, rows
    send(b'\r')
    # Clipped to the screen's 60 columns; the note says it whole.
    rows = on_screen('\u203a ' + tool('create an issue', 'publish without asking \u00b7 th\u2026'))
    note = ' '.join(row.strip() for row in rows)
    assert 'Your setting for this project, in %s' % project in note, rows
    # The command's own rows: what the set's row says holds, until it has its own.
    send(b'\x1b[B' * 4)
    on_screen('\u203a ' + tool('/pub:post', 'publish without asking: 1'))
    send(b'\r')
    rows = on_screen('Publishing: /pub:post  \u2191\u2193 move')
    assert '\u203a ' + tool('create an issue', 'publish without asking \u00b7 al\u2026') in rows, rows
    note = ' '.join(row.strip() for row in rows)
    assert 'Your setting for all pub commands, for this project, in' in note, rows
    assert '  ' + tool('comment on a pull request', 'ask me \u00b7 by default') in rows, rows
    send(b'\x1b')
    on_screen('\u203a ' + tool('/pub:post', 'publish without asking: 1'))
    send(b'\x1b')
    on_screen('\u203a ' + setting('Publishing', 'publish without asking: 1'))
    send(b'\x1b')
    ending(read, output, EMPTY, rows=40)
    # The command now publishes without asking.
    send(b'/pub:post\r')
    rows = on_screen('Posted.')
    assert 'Approve publication' not in '\n'.join(rows), rows
    # Published without a preview, it shows what it published once Ctrl+O expands it.
    assert 'issues/5\n \u2026 (the issue, 11 lines, Ctrl+O to expand)\n\n\n Posted.' in '\n'.join(rows), rows
    expanded = '   It **breaks** on tabs.\n ```\n\n Create issue publication verified:\n https://github.com/o/r/issues/5\n\n\n Posted.'
    send(b'\x0f')
    rows = on_screen(expanded)
    assert re.search(' create_issue  Fix the parser +\u2713\n\n Title\n\n ```\n   Fix the parser\n ```\n\n Body\n\n ```\n'
                     + re.escape(expanded), '\n'.join(rows)), rows
    send(b'\x0f')
    on_screen(expanded, gone=True)
    # Escape cancels; nothing is written, and the turn goes on.
    send(b'chime in\r')
    rows = on_screen('\u2192 Approve publication')
    read(.6)
    assert 'publish a comment on issue #41' in '\n'.join(rows), rows
    send(b'\x1b')
    rows = on_screen('Left it.')
    assert 'Add issue comment publication cancelled.' in '\n'.join(rows), rows
    send(b'\x04')


forge = os.path.join(work, 'forge')
os.makedirs(forge)
forge_log = os.path.join(work, 'gh.log')
issue = {'number': 5, 'html_url': 'https://github.com/o/r/issues/5'}
replies = {
    'repos/o/r': {'id': 7, 'full_name': 'o/r', 'html_url': 'https://github.com/o/r'},
    'repos/o/r/issues/41': {'number': 41, 'html_url': 'https://github.com/o/r/issues/41'},
    'POST repos/o/r/issues': issue,
    'repos/o/r/issues/5': dict(issue, title='Fix the parser', body='It **breaks** on tabs.'),
}
with open(os.path.join(forge, 'gh'), 'w') as script_file:
    script_file.write('#!%s\nimport json, sys\nargs = sys.argv[1:]\npost = "--method" in args\n'
                      'data = sys.stdin.read() if post else None\n'
                      'open(%r, "a").write(json.dumps([args, data]) + "\\n")\n'
                      'reply = %r.get(("POST " if post else "") + args[-1])\n'
                      'if reply is None:\n    sys.exit("gh: Not Found (HTTP 404)")\n'
                      'print(json.dumps(reply))\n' % (sys.executable, forge_log, replies))
with open(os.path.join(forge, 'git'), 'w') as script_file:
    script_file.write('#!/bin/sh\n[ "$*" = "remote get-url origin" ] && echo git@github.com:o/r.git && exit 0\n'
                      'exec %s "$@"\n' % shutil.which('git'))
for name in ['gh', 'git']:
    os.chmod(os.path.join(forge, name), 0o755)
post = os.path.join(project, '.scramjet', 'pub', 'commands')
os.makedirs(post)
with open(os.path.join(post, 'pub:post.md'), 'w') as file:
    file.write('---\nallowed-tools: [create_issue]\n---\nPost the issue.\n')
with open(os.path.join(project, '.scramjet', 'pub', 'autonomy-defaults.yaml'), 'w') as file:
    file.write('publications:\n  pub:post:\n    create_issue: require-approval\n')
publishing = config_home('publish')
filed = tool_call('call_1', 'create_issue', {'title': 'Fix the parser', 'body': 'It **breaks** on tabs.'})
known = set(session_files())
run([], publications, serve_items([
    [filed], [message('Filed.')],
    [tool_call('call_2', 'create_issue', json.loads(filed['arguments']))], [message('Posted.'), report('call_3')],
    [tool_call('call_4', 'add_issue_comment', {'number': 41, 'body': 'Me too.'})], [message('Left it.')],
]), variables={'PATH': forge + os.pathsep + env['PATH'], 'XDG_CONFIG_HOME': publishing}, rows=40)
(published,) = set(session_files()) - known
outputs = [line['output'] for line in map(json.loads, open(published)) if line.get('type') == 'function_call_output']
verified = 'Create issue publication verified: https://github.com/o/r/issues/5'
assert outputs[:2] == [verified, verified], outputs
assert outputs[3] == 'Add issue comment publication cancelled. No remote write was performed.', outputs
posts = [data for args, data in map(json.loads, open(forge_log)) if data is not None]
assert posts == ['{"body":"It **breaks** on tabs.","title":"Fix the parser"}'] * 2, posts
# Saved for this project, for all of pub's commands; nothing for all projects.
project_publishing = os.path.join(project, '.scramjet', 'autonomy.yaml')
assert open(project_publishing).read() == 'publications:\n  "pub:*":\n    create_issue: auto-approve\n'
assert not os.path.exists(os.path.join(publishing, 'scramjet', 'autonomy.yaml'))
os.remove(project_publishing)
# In piped input the choice is a numbered line, and an empty one cancels: it may only separate prompts.
for piped, outcome in [(b'file it\n\nthanks\n', 'cancelled'), (b'file it\n1\n', 'verified')]:
    logged = len(open(forge_log).readlines())
    ran = subprocess.run(agent(serve_items([[filed], [message('Filed.')], [message('Thanks.')]])),
                         cwd=project, env=dict(env, PATH=forge + os.pathsep + env['PATH']), input=piped,
                         capture_output=True, timeout=30)
    shown = ran.stderr.decode()
    assert 'Choice [1-2, Enter = 2]: ' in shown and 'Create issue publication %s' % outcome in shown, shown
    posts = [data for args, data in map(json.loads, open(forge_log).readlines()[logged:]) if data is not None]
    assert len(posts) == (outcome == 'verified'), posts


# The full screen's own features.
def fullscreen_turn(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    rows = on_screen('\u2500' * 20)
    assert rows[-2].startswith('\u2500' * 20) and rows[-1] == '>', rows
    send(b'go\r')
    rows = on_screen('Done, it says two.')
    text = '\n'.join(rows)
    for expected in ['Changing the file.', ' edit  a.txt', '+1 two', ' bash  echo checked; exit 2',
                     'Command exited with code 2']:
        assert expected in text, (expected, text)
    rows = ended(read, output)
    # Under the conversation, the editor's prompt, ready for the next one.
    assert rows[-1] == '>', rows
    # Ctrl+T hides the reasoning already shown, and shows it again.
    send(b'\x14')
    rows = on_screen('Thinking...')
    assert 'Changing the file.' not in '\n'.join(rows), rows
    send(b'\x14')
    on_screen('Changing the file.')
    send(b'\x1b[5~')
    # Shortened, beside the hand-off.
    rows = on_screen('\u2193')
    assert ' \u203a go' in rows, rows
    send(b'\x1b')
    on_screen('\u2193', gone=True)
    send(b'\x04')


def fullscreen_turn_resumed(read, until, send, output):
    """The turn is shown as it ran: reasoning, the edit's diff, the failed command on the failure's
    background, the reply."""
    shown, on_screen = full_screen(rows=28)(read, output)
    rows = on_screen('Done, it says two.')
    text = '\n'.join(rows)
    for expected in [' bash  echo checked; exit 2', '\n checked\n', 'Command exited with code 2']:
        assert expected in text, (expected, text)
    # scramjet-dark's toolErrorBg behind its toolOutput.
    assert b'\x1b[38;2;204;204;204;48;2;38;20;26m \x1b[38;2;139;149;167mchecked' in output, \
        'the failed command is not on the failure\'s background'
    send(b'\x1b[5~')
    rows = on_screen(' \u203a go')
    text = '\n'.join(rows)
    for expected in ['Changing the file.', ' edit  a.txt', '-1 one', '+1 two']:
        assert expected in text, (expected, text)
    send(b'\x04')


def fullscreen_typed_during_turn(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running 1s')
    # The editor takes keys while the turn runs, and shows them.
    send(b'next one')
    rows = on_screen('> next one')
    assert any(re.match(SPINNING + 'Running', row) for row in rows), rows
    send(b'\x1b')
    rows = on_screen('(cancelled)')
    assert rows[-1] == '> next one', rows
    send(b'\x03\x04')


def fullscreen_lists(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'/model\r')
    rows = on_screen('Select model')
    assert any(row.startswith('\u203a   gpt-6-luna') for row in rows), rows
    send(b'\x1b[B\r')
    on_screen('\u2713 Model set to gpt-6-terra')
    send(b'pick\r')
    on_screen('\u2192 Beta')
    read(.6)
    send(b'\x1b[A\r')
    on_screen('Chose alpha.')
    send(b'\x03')
    on_screen('Ctrl+C again')
    send(b'\x03')


def fullscreen_queue(read, until, send, output):
    shown, on_screen = full_screen(rows=40)(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running 1s')
    send(b'steer this\r')
    on_screen('Steering: steer this')
    # A command set's command is queued too, and starts where it is sent.
    send(b'/demo:greet Ann\r')
    on_screen('Steering: /demo:greet Ann')
    # Alt+Enter, as terminals send it.
    send(b'after that\x1b\r')
    on_screen('Follow-up: after that')
    on_screen('Followed.')
    # The command's status check, as its turn ended without a report; the model reports there.
    on_screen('Checked.')
    rows = ended(read, output, rows=40)
    text = '\n'.join(rows)
    assert (text.index(' \u203a steer this') < text.index(' \u203a /demo:greet Ann\n\n\n [command] demo:greet, sent as 5 lines')
            < text.index('Steered.') < text.index(' \u203a after that') < text.index('Followed.')
            < text.index('Checked.')), text
    assert 'Steering:' not in text and 'Follow-up:' not in text, text
    send(b'again\r')
    on_screen('Running 1s')
    send(b'kept\r')
    on_screen('Steering: kept')
    # Escape interrupts the turn and puts what it did not take back in the editor.
    send(b'\x1b')
    rows = on_screen('Restored 1 queued message to editor')
    assert rows[-1] == '> kept', rows
    on_screen('(cancelled)')
    send(b'\x03\x04')


def escape_before_a_reply(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'hello there\r')
    on_screen('Waiting for reply')
    send(b'queued too\r')
    on_screen('Steering: queued too')
    # Escape before any reply puts the prompt back in the editor, before what was queued, and
    # takes it out of the conversation.
    send(b'\x1b')
    rows = ending(read, output, ['> hello there', '', '  queued too'])
    text = '\n'.join(rows)
    assert '\u203a hello there' not in text and '(cancelled)' not in text, text
    send(b'\x03')
    send(b'hello again\r')
    on_screen('Answered.')
    send(b'\x03\x04')


def fullscreen_commands_during_turn(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running 1s')
    # `/status`, typed as Scramjet's `/session`, and `/model` run at once while the call runs;
    # the turn's next request goes to the model chosen.
    send(b'/session\r/model\r')
    rows = on_screen('Select model')
    text = '\n'.join(rows)
    assert 'Tool Calls: 1' in text and 'Tool Results: 0' in text and 'Switched.' not in text, text
    assert 'Command: ' not in text, text
    send(b'\x1b[B\r')
    on_screen('Switched.')
    rows = ended(read, output)
    text = '\n'.join(rows)
    assert text.index('\u2713 Model set to gpt-6-terra') < text.index('Switched.'), text
    # `/new` stops the turn first; what it did not take goes back in the editor.
    send(b'again\r')
    on_screen('Running 1s')
    send(b'kept\r')
    on_screen('Steering: kept')
    send(b'/new\r')
    on_screen('Restored 1 queued message to editor')
    # A slow machine can draw the stopped turn before `/new` clears it.
    rows = on_screen('Switched.', gone=True)
    assert 'Restored 1 queued message to editor' in '\n'.join(rows), rows
    assert rows[-1] == '> kept', rows
    send(b'\x15more\r')
    on_screen('Running 1s')
    # `/quit` leaves at once.
    send(b'/quit\r')


def prompt_keys(read, until, send, output):
    """Undo, redo and jump to a character in the prompt; Ctrl+L, as /model, keeps the draft;
    Ctrl+Home and Ctrl+End go to the conversation's start and end."""
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'alpha beta gamma')
    ending(read, output, ['> alpha beta gamma'])
    # Ctrl+W twice deletes two words; Ctrl+Z undoes the second and Ctrl+Y redoes it.
    send(b'\x17\x17')
    ending(read, output, ['> alpha'])
    send(b'\x1a')
    ending(read, output, ['> alpha beta'])
    send(b'\x19')
    ending(read, output, ['> alpha'])
    # Ctrl+- and Ctrl+^ do the same; Ctrl+] then p jumps to the p, where X goes in.
    send(b'\x1f')
    ending(read, output, ['> alpha beta'])
    send(b'\x1e')
    ending(read, output, ['> alpha'])
    send(b'\x1b[H\x1dpX')
    ending(read, output, ['> alXpha'])
    # Ctrl+A selects the whole prompt, which typing replaces and undo brings back.
    send(b'\x01Z')
    ending(read, output, ['> Z'])
    send(b'\x1a')
    ending(read, output, ['> alXpha'])
    # Ctrl+L opens the model list in the prompt's place, which is back as it was after it.
    send(b'\x0c')
    on_screen('Select model')
    send(b'\x1b')
    ending(read, output, ['> alXpha'])
    # During a turn, it opens at once, as /model typed then does.
    send(b'\x05\x15go\r')
    on_screen('Running 1s')
    send(b'draft\x0c')
    rows = on_screen('Select model')
    assert 'Command: ' not in '\n'.join(rows), rows
    send(b'\x1b[B\r')
    rows = on_screen('Row 40 of the reply.')
    assert 'Row 1 of the reply.' not in '\n'.join(rows), rows
    assert rows[-1] == '> draft', rows
    # Ctrl+Home shows the conversation's start, Ctrl+End its end again.
    send(b'\x1b[1;5H')
    # Shortened, beside the hand-off.
    rows = on_screen('\u219347')
    name = 'scramjet v' + VERSION
    assert rows[:2] == [name, '\u2501' * len(name) + '\u25b6'] and ' \u203a go' in rows, rows
    send(b'\x1b[1;5F')
    rows = on_screen('Row 40 of the reply.')
    assert 'Row 1 of the reply.' not in '\n'.join(rows), rows
    send(b'\x03\x04')


def fullscreen_shell_and_effort_during_turn(read, until, send, output):
    shown, on_screen = full_screen(rows=50)(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Running 1s')
    # Shift+Tab chooses the effort of the turn's next request; the footer says so at once.
    send(b'\x1b[Z')
    footer_shows(read, output, [project, stats('', 'gpt-6-luna \u2022 high')], rows=50)
    # A `!` command runs at once, at the conversation's end.
    send(b'!echo side$((0+1)); sleep 1; echo side$((1+1))\r')
    rows = on_screen('side2')
    assert 'Replied.' not in '\n'.join(rows), rows
    # Once ended it shows at the conversation's end, where Ctrl+O expands it while the turn runs.
    send(b'!seq 101 125\r')
    rows = on_screen('… 5 earlier lines, Ctrl+O to expand')
    send(b'\x0f')
    rows = on_screen('… 5 earlier lines, Ctrl+O to expand', gone=True)
    assert any(' Running ' in row for row in rows), rows
    send(b'\x0f')
    on_screen('… 5 earlier lines, Ctrl+O to expand')
    ended(read, output, rows=50)
    rows = on_screen(' $ echo side$((0+1))')
    text = '\n'.join(rows)
    assert text.index('Replied.') < text.index(' $ echo side$((0+1))'), text
    assert text.count('side2') == 1, text
    send(b'again\r')
    on_screen('Running 1s')
    # Running, it shows there too, and Ctrl+O expands it.
    send(b'!seq 301 325; sleep 30\r')
    def until_rows(shows):
        end = time.monotonic() + 10
        while not shows(Screen(output, 60, 50).rows()):
            assert time.monotonic() < end, Screen(output, 60, 50).rows()
            read(.05)
        return Screen(output, 60, 50).rows()
    hint = '\u2026 5 earlier lines, Ctrl+O to expand'
    rows = until_rows(lambda rows: sum(hint in row for row in rows) == 2)
    assert ' $ seq 301 325; sleep 30' in rows, rows
    send(b'\x0f')
    rows = until_rows(lambda rows: ' 301' in rows)
    assert not any('earlier lines' in row for row in rows), rows
    send(b'\x0f')
    until_rows(lambda rows: ' 301' not in rows)
    send(b'!echo no\r')
    ending(read, output, ['A bash command is already running. Press Esc to cancel it', 'first.', '\u2500' * 59,
                          '> !echo no'], rows=50)
    send(b'\x15')
    rows = on_screen('Second.')
    # Still running when the turn ends; Escape stops it, and it is added then.
    assert '(cancelled)' not in '\n'.join(rows), rows
    send(b'\x1b')
    rows = on_screen(' (cancelled)')
    text = '\n'.join(rows)
    assert text.index('Second.') < text.index(' $ seq 301 325; sleep 30'), text
    # One the session runs with no turn refuses a second too, as Scramjet's.
    send(b'!sleep 31\r')
    on_screen(' $ sleep 31')
    send(b'!echo no\r')
    ending(read, output, ['A bash command is already running. Press Esc to cancel it', 'first.', '\u2500' * 59,
                          '> !echo no'], rows=50)
    rows = on_screen('> !echo no')
    assert ' $ echo no' not in '\n'.join(rows), rows
    send(b'\x1b')
    end = time.monotonic() + 10
    while '\n'.join(Screen(output, 60, 50).rows()).count('(cancelled)') < 2:
        assert time.monotonic() < end, Screen(output, 60, 50).rows()
        read(.05)
    ending(read, output, ['> !echo no'], rows=50)
    send(b'\x15\x04')


def fullscreen_mouse(read, until, send, output):
    shown, on_screen = full_screen()(read, output)

    def bar():
        return Screen(output, 60).scrollbar()
    on_screen('\u2500' * 20)
    # The scrollbar shows only while the conversation is taller than its rows.
    assert bar().strip() == '', bar()
    send(b'go\r')
    on_screen('Row 40 of the reply.')
    ended(read, output)
    # Typing ends the hand-off, so that the status line has its room.
    send(b'x\x7f')
    on_screen('Waiting for you', gone=True)
    # A notch of the wheel scrolls three lines, wherever the pointer is.
    send(b'\x1b[<64;5;23M')
    on_screen('3 more lines below')
    send(b'\x1b[<65;5;5M')
    on_screen('more lines below', gone=True)
    send(b'\x1b[<64;5;5M\x1b[<64;5;5M')
    rows = on_screen('6 more lines below')
    row = next(index for index, text in enumerate(rows) if text.startswith(' Row 20 ')) + 1
    # A drag selects from the cell pressed to before the cell the pointer is on, shown reversed;
    # Ctrl+C copies it with the clipboard tool and lets it go, the view staying where it is.
    mark = len(output)
    send(b'\x1b[<0;6;%dM\x1b[<32;8;%dM\x1b[<32;10;%dM\x1b[<0;10;%dm' % (row, row + 1, row + 2, row + 2))
    until(b'\x1b[7m20 of the reply.', mark)
    copied = len(output)
    send(b'\x03')
    end = time.monotonic() + 10
    while not os.path.exists(clipboard) or not open(clipboard).read():
        assert time.monotonic() < end, 'nothing copied'
        read(.05)
    assert open(clipboard).read() == '20 of the reply.\nRow 21 of the reply.\nRow 22 o', open(clipboard).read()
    read(.3)
    assert b'\x1b[7m' not in output[copied:], 'still selected'
    rows = shown()
    assert '6 more lines below' in '\n'.join(rows) and 'Ctrl+C again' not in '\n'.join(rows), rows

    def copied_text(text):
        end = time.monotonic() + 10
        while not os.path.exists(clipboard) or open(clipboard).read() != text:
            assert time.monotonic() < end, open(clipboard).read() if os.path.exists(clipboard) else None
            read(.05)
        os.remove(clipboard)
    os.remove(clipboard)
    # Shift+Down and Shift+End move the end of a selection made with the mouse.
    mark = len(output)
    send(b'\x1b[<0;6;%dM\x1b[<32;10;%dM\x1b[<0;10;%dm' % (row, row, row))
    until(b'\x1b[7m20 ', mark)
    send(b'\x1b[1;2B\x1b[1;2F\x03')
    copied_text('20 of the reply.\nRow 21 of the reply.')
    # Shift+Down past a shorter row comes back to the column it left.
    mark = len(output)
    send(b'\x1b[<0;6;%dM\x1b[<32;10;%dM\x1b[<0;10;%dm' % (row + 2, row + 2, row + 2))
    until(b'\x1b[7m22 ', mark)
    send(b'\x1b[1;2F\x1b[1;2B\x1b[1;2B\x03')
    copied_text('22 of the reply.\nRow 23.\nRow 24 of the reply.')
    # With the prompt empty, Shift+Up starts a selection at the end of the last line shown.
    send(b'\x1b[1;2A\x1b[1;2A\x1b[1;2H\x03')
    copied_text('Row 33 of the reply.\nRow 34 of the reply.\nRow 35 of the reply.')
    # Shift+Left and Ctrl+Shift+Left go on from a row's start to the row above.
    send(b'\x1b[1;2H\x1b[1;2D\x1b[1;6D\x03')
    copied_text('.\nRow 35 of the reply.')
    # Shift+Right goes on from a row's end to the next, the line break selected showing as a cell,
    # and Ctrl+Shift+Right on past its first word.
    mark = len(output)
    send(b'\x1b[<0;6;%dM\x1b[<32;10;%dM\x1b[<0;10;%dm' % (row, row, row))
    until(b'\x1b[7m20 ', mark)
    mark = len(output)
    send(b'\x1b[1;2F\x1b[1;2C')
    until(b'\x1b[7m \x1b[0m', mark)
    send(b'\x1b[1;6C\x03')
    copied_text('20 of the reply.\nRow')
    # At the end of the conversation, Ctrl+Shift+Left starts one there, by a word.
    send(b'\x1b[<65;5;5M\x1b[<65;5;5M\x1b[<65;5;5M')
    on_screen('more lines below', gone=True)
    send(b'\x1b[1;6D\x1b[1;6D\x03')
    copied_text('reply.')
    send(b'\x1b[<64;5;5M\x1b[<64;5;5M')
    on_screen('6 more lines below')
    # Shift+PgUp moves it a page up, as PgUp scrolls, from the last line shown to the first;
    # again, it scrolls to keep it shown, and Shift+PgDn comes back a page.
    rows = shown()
    page = next(i for i, text in enumerate(rows) if 'more lines below' in text) - 1
    lines = [text.strip() for text in rows[:page + 1]]
    send(b'\x1b[5;2~\x1b[1;2H\x03')
    copied_text('\n'.join(lines))
    send(b'\x1b[5;2~\x1b[5;2~')
    on_screen('%d more lines below' % (6 + page))
    send(b'\x1b[6;2~\x1b[1;2H\x03')
    copied_text('\n'.join(lines))
    send(b'\x1b')
    on_screen('more lines below', gone=True)
    send(b'\x1b[<64;5;5M\x1b[<64;5;5M')
    on_screen('6 more lines below')
    # The prompt selects with them too, shown reversed; Ctrl+C copies it, which stays.
    mark = len(output)
    send(b'hello world\x1b[1;6D\x1b[1;2D')
    until(b'\x1b[7m ', mark)
    send(b'\x03')
    copied_text(' world')
    rows = on_screen('> hello world')
    assert 'Ctrl+C again' not in '\n'.join(rows), rows
    # Typing replaces it; Escape lets a selection go, the text and the cursor staying.
    send(b'_\x1b[1;2H')
    until(b'\x1b[7mhello_', mark)
    send(b'\x1b')
    read(.3)
    send(b'X')
    on_screen('> Xhello_')
    send(b'\x05\x15')
    on_screen('hello_', gone=True)
    # Ctrl+X cuts it: copied, then deleted, which one undo brings back.
    send(b'cut this\x1b[1;6D\x1b[1;2D\x18')
    copied_text(' this')
    rows = on_screen('> cut this', gone=True)
    assert any(row.rstrip() == '> cut' for row in rows), rows
    send(b'\x1a')
    on_screen('> cut this')
    send(b'\x05\x15')
    on_screen('cut this', gone=True)
    # A click selects nothing; Escape lets a selection go and goes back to the end.
    send(b'\x1b[<0;3;3M\x1b[<0;3;3m\x03')
    rows = on_screen('Ctrl+C again')
    # The note keeps its room, and how far the view is from the end is cut short.
    assert rows[-3] == 'Ctrl+C again or Ctrl+D to exit' + ' ' * 27 + '\u21936', rows
    send(b'\x1b[<0;1;3M\x1b[<32;4;3M\x1b[<0;4;3m\x1b')
    on_screen('\u21936', gone=True)
    # The next key the editor takes lets the note go.
    send(b'\x15')
    on_screen('Ctrl+C again', gone=True)
    # In the last column, beside the conversation's rows and not the dock's: at the end, the thumb
    # at the bottom, sized to the share shown.
    at_end = bar()
    track = len(at_end.rstrip())
    thumb = at_end.count('\u2588')
    assert re.fullmatch('\u2502+\u2588+ +', at_end), at_end
    # A press on the track puts the thumb's middle there, as far as it goes: at the top, the start.
    send(b'\x1b[<0;60;1M\x1b[<0;60;1m')
    rows = on_screen('more lines below')
    assert rows[0].startswith('scramjet v') and rows[1].endswith('\u2501\u25b6'), rows
    below = int(re.search(r'(\d+) more lines below', '\n'.join(rows)).group(1))
    assert thumb == track * track // (track + below), (thumb, track, below)
    assert bar() == '\u2588' * thumb + '\u2502' * (track - thumb) + at_end[track:], bar()
    middle = track // 2
    send(b'\x1b[<0;60;%dM\x1b[<0;60;%dm' % (middle + 1, middle + 1))
    on_screen('Row 1 of', gone=True)
    first = middle - thumb // 2
    assert bar() == '\u2502' * first + '\u2588' * thumb + '\u2502' * (track - first - thumb) + at_end[track:], bar()
    # Dragging the thumb scrolls with it; dragged to the end, the view follows the conversation again.
    send(b'\x1b[<0;60;%dM\x1b[<32;60;2M' % (first + 1))
    on_screen('Row 1 of')
    send(b'\x1b[<32;60;%dM\x1b[<0;60;%dm' % (track + 5, track + 5))
    on_screen('more lines below', gone=True)
    assert bar() == at_end, bar()
    send(b'\x04')


def fullscreen_copy_unwrapped(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('one line.')
    rows = ended(read, output)
    one = next(index for index, text in enumerate(rows) if text == ' one')
    end = next(index for index, text in enumerate(rows) if text.endswith('one line.'))
    assert rows[end - 2].startswith(' The tests'), rows
    # As Scramjet's, a code block's lines two columns in from its fence.
    assert rows[end + 2:end + 6] == [' ```sh', '   cargo test \\', '     --all', ' ```'], rows
    # Dragged from the tool result's gutter to past the end of the reply: the copy leaves the
    # gutter and the code's indent out and joins the reply's wrapped rows.
    send(b'\x1b[<0;1;%dM\x1b[<32;60;%dM\x1b[<0;60;%dm\x03' % (one + 1, end + 6, end + 6))
    copied('one\n  two\n\n' + wrapped_reply + code_reply)
    send(b'\x04')


def fullscreen_copy_into_the_dock(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen(full_width)
    rows = ended(read, output)
    # A row as wide as the conversation, the screen but for the scrollbar's column, keeps its last.
    assert ' ' + full_width in rows, rows
    call = next(at for at, row in enumerate(rows) if row.startswith(' bash  for w in a b; do'))
    assert rows[call + 1:call + 3] == ['         echo $w', '       done'], rows
    # A command's later lines are copied as written, without the columns that put them under the first.
    send(b'\x1b[<0;8;%dM\x1b[<32;60;%dM\x1b[<0;60;%dm\x03' % (call + 1, call + 3, call + 3))
    copied('for w in a b; do\n  echo $w\ndone')
    draft = 'alpha ' * 11 + 'end'
    send(draft.encode())
    rows = on_screen('alpha end')
    assert rows[-2:] == ['> ' + 'alpha ' * 8 + 'alpha', '  alpha alpha end'], rows
    reply = rows.index(' ' + full_width) + 1
    # The prompt's last row, over the footer.
    bottom = len(rows)
    # At the end, a drag goes on into the dock: the blank status line, not the rule, and the
    # prompt's text as typed, shown selected without the columns before it, as copied.
    send(b'\x1b[<0;1;%dM\x1b[<32;30;%dM\x1b[<32;60;%dM\x1b[<0;60;%dm' % (reply, reply + 2, bottom, bottom))
    until(b'\x1b[7malpha alpha end')
    send(b'\x03')
    copied(full_width + '\n\n\n' + draft)
    # A triple click in the prompt selects its line, on both of its rows, which Ctrl+C copies.
    click = b'\x1b[<0;%d;%dM\x1b[<0;%d;%dm'
    send(click % (9, bottom, 9, bottom) * 3 + b'\x03')
    copied(draft)
    # A click puts the cursor before the character there.
    send(click % (3, bottom, 3, bottom) + b'X')
    on_screen('  Xalpha alpha end')
    # A drag selects the prompt's text, shown so, which Backspace deletes and typing replaces.
    mark = len(output)
    send(b'\x1b[<0;3;%dM\x1b[<32;9;%dM\x1b[<32;15;%dM\x1b[<0;15;%dm' % ((bottom,) * 4))
    until(b'  \x1b[7mXalpha \x1b[0m', mark)
    until(b'\x1b[7malpha\x1b[0m', mark)
    send(b'\x7fY')
    on_screen('alpha alpha Y')
    # A right click copies it.
    send(click % (9, bottom, 9, bottom) * 3 + b'\x1b[<2;9;%dM\x1b[<2;9;%dm' % (bottom, bottom))
    copied('alpha ' * 9 + 'Y end')
    send(b'\x05\x15\x04')


def fullscreen_copied_by_the_terminal(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Row 40 of the reply.')
    rows = ended(read, output)
    row = next(index for index, text in enumerate(rows) if text.startswith(' Row 30 ')) + 1
    # Without a clipboard tool, a right click copies with OSC 52.
    send(b'\x1b[<0;1;%dM\x1b[<32;8;%dM\x1b[<0;8;%dm\x1b[<2;1;1M' % (row, row, row))
    until(b'\x1b]52;c;%s\x07' % base64.b64encode(b'Row 30'))
    send(b'\x04')


markdown_reply = '**Done**: it `works`.\n\n- one\n- two'


def copy_command(read, until, send, output):
    shown, on_screen = full_screen(rows=40)(read, output)
    on_screen('\u2500' * 20)
    send(b'/copy\r')
    on_screen('No agent messages to copy yet.')
    send(b'go\r')
    on_screen('Done')
    ended(read, output, rows=40)
    # The reply as the model wrote it, not as shown.
    send(b'/copy\r')
    on_screen('Copied last agent message to clipboard')
    copied(markdown_reply)
    # Typed during a turn, it copies the latest reply at once, while the call runs.
    send(b'again\r')
    on_screen('Running 1s')
    send(b'/copy\r')
    copied('Checking.')
    rows = on_screen('Checked.')
    text = '\n'.join(rows)
    assert text.count('Copied last agent message to clipboard') == 2, text
    assert text.index('Checking.') < text.rindex('Copied last') < text.index('Checked.'), text
    send(b'\x04')


def fullscreen_copy_other_form(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Done')
    rows = ended(read, output)
    top, bottom = rows.index(' Done: it works.') + 1, rows.index(' - two') + 1
    drag = b'\x1b[<0;1;%dM\x1b[<32;60;%dM\x1b[<0;60;%dm' % (top, bottom, bottom)
    # With copyMarkdown on, Ctrl+C copies a reply's markdown, and Alt+C the text shown; each notes
    # which form went.
    send(drag + b'\x03')
    copied(markdown_reply)
    on_screen('Copied as markdown')
    send(drag + b'\x1bc')
    copied('Done: it works.\n\n- one\n- two')
    on_screen('Copied as shown')
    send(b'x\x7f')
    on_screen('Copied as shown', gone=True)
    # Where the forms are the same, as in the prompt's row, neither is noted.
    prompt = rows.index(' \u203a go') + 1
    send(b'\x1b[<0;1;%dM\x1b[<32;60;%dM\x1b[<0;60;%dm\x1bc' % (prompt, prompt, prompt))
    copied('go')
    read(.5)
    assert 'Copied as' not in '\n'.join(shown()), shown()
    send(b'\x04')


def copy_command_by_the_terminal(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Done')
    ended(read, output)
    send(b'/copy\r')
    until(b'\x1b]52;c;%s\x07' % base64.b64encode(markdown_reply.encode()))
    on_screen('Copied last agent message to clipboard')
    send(b'\x04')


def fullscreen_paste_and_clicks(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # Without a selection, a right click pastes the clipboard into the prompt, as the terminal would.
    send(b'x \x1b[<2;5;5M\x1b[<2;5;5m')
    rows = on_screen('second \u2014')
    assert rows[-2:] == ['> x pasted', '  second \u2014'], rows
    send(b'\r')
    on_screen('Row 40 of the reply.')
    rows = ended(read, output)
    row = next(index for index, text in enumerate(rows) if text.startswith(' Row 30 ')) + 1
    # A right click on the scrollbar's column pastes nothing (the stand-in counts its reads).
    send(b'\x1b[<2;60;%dM\x1b[<2;60;%dm' % (row, row))
    # A double click selects the word under it, a triple click the line.
    send(b'\x1b[<0;16;%dM\x1b[<0;16;%dm' % (row, row) * 2)
    until(b'\x1b[7mreply')
    send(b'\x03')
    copied('reply')
    send(b'\x1b[<0;16;%dM\x1b[<0;16;%dm' % (row, row) * 3)
    until(b'\x1b[7mRow 30 of the reply.')
    send(b'\x03')
    copied('Row 30 of the reply.')
    # The selection goes once the screen sees the copy end, after the stand-in has written it;
    # a right click before then does nothing.
    read(.3)
    # The clipboard read takes a second this time: the prompt changes meanwhile, so it is not pasted.
    send(b'\x1b[<2;5;5M\x1b[<2;5;5mz')
    on_screen('> z')
    read(1.5)
    assert shown()[-1] == '> z', shown()
    send(b'\x15\x04')


def fullscreen_copy_on_select(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    on_screen('Row 40 of the reply.')
    rows = ended(read, output)
    row = next(index for index, text in enumerate(rows) if text.startswith(' Row 30 ')) + 1
    copies = clipboard + '.log'
    # With copyOnSelect, a drag's selection is copied as the button is let go.
    send(b'\x1b[<0;1;%dM\x1b[<32;8;%dM\x1b[<0;8;%dm' % (row, row, row))
    copied('Row 30')
    # A click copies nothing, a double click the word; a triple click completed while that copy
    # runs (the stand-in takes 0.4 s), the line, once it ended.
    send(b'\x1b[<0;16;%dM\x1b[<0;16;%dm' % (row, row) * 3)
    copied('Row 30 of the reply.')
    assert open(copies).read() == 'Row 30\nreply\nRow 30 of the reply.\n', open(copies).read()
    # The selection goes once the screen sees the copy end, after the stand-in has written it;
    # a right click before then does nothing.
    read(.3)
    # Then a right click pastes, here from no clipboard: the compositor named is not there. The
    # first failure names the terminal's own paste key, later ones only the cause.
    send(b'\x1b[<2;5;5M\x1b[<2;5;5m')
    rows = on_screen('Ctrl+Shift+V')
    said = ' '.join(row.strip() for row in rows[-7:-2])
    assert said.endswith('Paste failed: Cannot read clipboard text (cannot reach ' + env['XDG_RUNTIME_DIR']
                         + '/wayland-test: No such file or directory (os error 2)); Windows Terminal'
                         ' pastes with Ctrl+Shift+V'), rows
    send(b'\x1b[<2;5;5M\x1b[<2;5;5m')
    rows = on_screen('Ctrl+Shift+V', gone=True)
    said = ' '.join(row.strip() for row in rows[-7:-2])
    assert said.endswith('(os error 2))') and 'Windows Terminal' not in said, rows
    send(b'/settings\r')
    on_screen('Settings  \u2191\u2193 move')
    rows = select_row(read, shown, send, 'Copy on select', b'\x1b[B')
    assert '\u203a ' + setting('Copy on select', 'on') in rows, rows
    assert rows[-3:] == ['  Text selected with the mouse is copied as soon as it is',
                         '  selected, ready to paste anywhere (Command+V on a Mac). A',
                         '  right click or Ctrl+C copies a selection either way.'], rows
    send(b'\r')
    on_screen('\u203a ' + setting('Copy on select', 'off'))
    send(b'\x1b')
    rows = on_screen('Settings  \u2191\u2193 move', gone=True)
    row = next(index for index, text in enumerate(rows) if text.startswith(' Row 30 ')) + 1
    # Switched off, a selection waits for Ctrl+C or a right click.
    mark = len(output)
    send(b'\x1b[<0;1;%dM\x1b[<32;8;%dM\x1b[<0;8;%dm' % (row, row, row))
    until(b'\x1b[7mRow 30', mark)
    read(.8)
    assert open(copies).read().count('\n') == 3, open(copies).read()
    send(b'\x1b[<2;5;5M\x1b[<2;5;5m')
    end = time.monotonic() + 10
    while open(copies).read().count('\n') < 4:
        assert time.monotonic() < end, open(copies).read()
        read(.05)
    copied('Row 30')
    send(b'\x15\x04')


def fullscreen_paste_image(read, until, send, output):
    shown, on_screen = full_screen(columns=160)(read, output)
    on_screen('\u2500' * 20)
    # Ctrl+V pastes the clipboard's image as the path of the file it is saved to, as Scramjet does;
    # so does Alt+V, which Windows Terminal leaves to the program.
    send(b'look at \x16')
    on_screen('> look at %s/scramjet-clipboard-' % images)
    send(b' and \x1bv')
    end = time.monotonic() + 10
    while '\n'.join(shown()).count('%s/scramjet-clipboard-' % images) < 2:
        assert time.monotonic() < end, shown()
        read(.05)
    # Without an image on the clipboard, the prompt stays as it is and says which key pastes text.
    send(b'\x16')
    failed = 'Paste failed: No image on the clipboard; for text, most terminals paste with Ctrl+Shift+V'
    rows = on_screen(failed)
    rule = rows.index('\u2500' * 159)
    assert rows[-1].endswith('.png') and rows[rule - 1] == failed, rows
    send(b'\r')
    on_screen('Seen.')
    send(b'\x04')


def fullscreen_collapsed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    # Enough output for a compaction to have something to summarize.
    send(b'go\r')
    on_screen('Printed.')
    send(b'/compact\r')
    rows = on_screen('Point 1 of')
    assert 'Point 14' not in '\n'.join(rows), rows
    assert re.search(r'\n \u2026 \(\d+ more lines, \d+ total, Ctrl\+O to expand\)\n', '\n'.join(rows)), rows
    send(b'/demo:greet Ada\r')
    rows = on_screen('Greeted.')
    assert ' \u203a /demo:greet Ada\n\n\n [command] demo:greet, sent as 5 lines (Ctrl+O to expand)' in '\n'.join(rows), rows
    # Ctrl+O shows both whole, in place, and again cut.
    send(b'\x0f')
    rows = on_screen('Greet Ada warmly.')
    assert '<user-context>' in '\n'.join(rows), rows
    send(b'\x1b[5~')
    on_screen('Point 14')
    send(b'\x0f')
    on_screen('Greet Ada warmly.', gone=True)
    send(b'\x04')


def fullscreen_collapsed_resumed(read, until, send, output):
    shown, on_screen = full_screen(rows=40)(read, output)
    on_screen('[command] demo:greet, sent as 5 lines (Ctrl+O to expand)')
    send(b'\x1b[5~')
    on_screen('more lines below')
    rows = on_screen('Point 1 of')
    assert re.search(r'\n \u2026 \(\d+ more lines, \d+ total, Ctrl\+O to expand\)\n', '\n'.join(rows)), rows
    send(b'\x1b')
    on_screen('more lines below', gone=True)
    send(b'\x0f')
    on_screen('Greet Ada warmly.')
    send(b'\x04')


def fullscreen_subagent(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    on_screen('\u2500' * 20)
    send(b'go\r')
    # While it runs: the agent with its model and effort, its task, and its calls so far.
    rows = on_screen('\u2713 ls .')
    text = '\n'.join(rows)
    assert re.search(r' scout +gpt-6-luna \u00b7 medium', text) and 'Look around the project.' in text, text
    # The footer counts what the child spent so far after the parent's reply.
    footer_spent(read, output, '$0.045')
    subagent_gate.set()
    rows = on_screen('Scouted.')
    # Once the call's result is in, the session's cost counts the child's once.
    footer_spent(read, output, '$0.100')
    text = '\n'.join(rows)
    assert re.search(r' scout +gpt-6-luna \u00b7 medium', text) and '(user)' not in text, text
    assert text.count('Look around the project.') == 1 and 'subagent' not in text, text
    for expected in ['\u2713 ls .\n\n Found a.txt.',
                     ' Line 6\n \u2026 (2 more lines, Ctrl+O to expand)\n 2 turns \u00b7 ']:
        assert expected in text, (expected, text)
    assert 'Line 7' not in text, text
    # Ctrl+O shows its reply whole; again, cut.
    send(b'\x0f')
    on_screen('Line 8')
    send(b'\x0f')
    on_screen('Line 8', gone=True)
    send(b'\x04')


def fullscreen_subagent_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    rows = on_screen('Scouted.')
    footer_spent(read, output, '$0.100')
    assert ' Line 6\n \u2026 (2 more lines, Ctrl+O to expand)' in '\n'.join(rows), rows
    send(b'\x0f')
    on_screen('Line 8')
    send(b'\x04')


with open(os.path.join(project, 'a.txt'), 'w') as file:
    file.write('one\n')
run([], fullscreen_turn, serve_items([
    [{'type': 'reasoning', 'id': 'rs_1', 'status': 'completed',
      'summary': [{'type': 'summary_text', 'text': 'Changing the file.'}]},
     tool_call('call_1', 'edit', {'path': 'a.txt', 'edits': [{'oldText': 'one', 'newText': 'two'}]})],
    [tool_call('call_2', 'bash', {'command': 'echo checked; exit 2'})],
    [message('**Done**, it says two.')],
]))
# Taller than the default, to fit the banner's built-in skill with the turn on a page.
run(['--continue'], fullscreen_turn_resumed, rows=28)
run([], fullscreen_typed_during_turn, talking)
known = set(session_files())
run([], fullscreen_queue, serve_items([
    [tool_call('call_1', 'bash', {'command': 'echo started; sleep 2'})],
    [message('Steered.')],
    [message('Followed.')],
    [message('Checked.'), report('call_3')],
    [tool_call('call_2', 'bash', {'command': 'sleep 30'})],
]), rows=40)
(queued,) = set(session_files()) - known
known = set(session_files())
taken_back = []
run([], escape_before_a_reply, serve_items([[message('Answered.')]], bodies=taken_back, held=True))
# The request sent after it carries the second prompt alone.
sent = [item for item in taken_back[0]['input'] if item.get('role') == 'user']
assert [item['content'] for item in sent] == ['hello again'], sent
(back,) = set(session_files()) - known
items = list(map(json.loads, open(back)))
assert [item.get('type') for item in items if item.get('type') == 'turn_stopped'] == ['turn_stopped'], items
users = [line for line in map(json.loads, open(queued)) if line.get('role') == 'user' and '_scramjet_probe' not in line]
prompts = [line.get('_scramjet_typed', line['content']) for line in users]
assert prompts == ['go', 'steer this', '/demo:greet Ann', 'after that', 'again'], prompts
assert users[2]['content'].startswith('<scramjet-command name="demo:greet">\nGreet Ann warmly.'), users[2]
bodies = []
known = set(session_files())
run([], fullscreen_commands_during_turn, serve_items([
    [tool_call('call_1', 'bash', {'command': 'sleep 2'})],
    [message('Switched.')],
    [tool_call('call_2', 'bash', {'command': 'sleep 30'})],
    [tool_call('call_3', 'bash', {'command': 'sleep 30'})],
], models=['gpt-6-luna', 'gpt-6-terra'], bodies=bodies), variables={'XDG_CONFIG_HOME': config_home('during-turn')})
assert [body['model'] for body in bodies] == ['gpt-6-luna', 'gpt-6-terra', 'gpt-6-terra', 'gpt-6-terra'], bodies
first, second = sorted(set(session_files()) - known)
prompts = lambda path: [line['content'] for line in map(json.loads, open(path)) if line.get('role') == 'user']
assert prompts(first) == ['go', 'again'], prompts(first)
assert prompts(second) == ['more'], prompts(second)
bodies = []
during = config_home('during')
known = set(session_files())
run([], fullscreen_shell_and_effort_during_turn, rows=50, endpoint=serve_items([
    [tool_call('call_1', 'bash', {'command': 'sleep 5'})],
    [message('Replied.')],
    [tool_call('call_2', 'bash', {'command': 'sleep 2'})],
    [message('Second.')],
], models=effort_models, bodies=bodies), variables={'XDG_CONFIG_HOME': during})
assert [body['reasoning']['effort'] for body in bodies] == ['medium', 'high', 'high', 'high'], bodies
assert saved(during) == {'effortLevel': 'high'}
(during_session,) = set(session_files()) - known
items = list(map(json.loads, open(during_session)))
assert saved_levels(during_session) == ['medium', 'high'], saved_levels(during_session)
said = [item['content'] if item.get('role') == 'user' else item['content'][0]['text']
        for item in items if item.get('role') in ('user', 'assistant') or item.get('type') == 'message']
assert said[:3] == ['go', 'Replied.', 'Ran `echo side$((0+1)); sleep 1; echo side$((1+1))`\n```\nside1\nside2\n```'], said
assert said[3].startswith('Ran `seq 101 125`') and said[4:6] == ['again', 'Second.'], said
assert said[6].startswith('Ran `seq 301 325; sleep 30`'), said
run([], fullscreen_lists, serve_items([
    [tool_call('call_1', 'get_scramjet_user_input', {
        'type': 'select', 'message': 'Which **one**?', 'recommended': 1,
        'options': [{'value': 'a', 'label': 'Alpha', 'description': 'the first'},
                    {'value': 'b', 'label': 'Beta', 'description': 'the second'}]})],
    [message('Chose alpha.')],
], models=['gpt-6-luna', 'gpt-6-terra']), variables={'XDG_CONFIG_HOME': config_home('lists')})
rows_reply = '\n'.join('Row %d of the reply.' % number for number in range(1, 41))
bodies = []
run([], prompt_keys, serve_items([[tool_call('call_1', 'bash', {'command': 'sleep 2'})], [message(rows_reply)]],
                                 models=['gpt-6-luna', 'gpt-6-terra'], bodies=bodies),
    variables={'XDG_CONFIG_HOME': config_home('prompt-keys')})
assert [body['model'] for body in bodies] == ['gpt-6-luna', 'gpt-6-terra'], bodies
clipboard_bin = os.path.join(work, 'clipboard-bin')
os.mkdir(clipboard_bin)
clipboard = os.path.join(work, 'clipboard.txt')
with open(os.path.join(clipboard_bin, 'wl-copy'), 'w') as script_file:
    script_file.write('#!/bin/sh\ncat > "$CLIPBOARD"\n')
os.chmod(os.path.join(clipboard_bin, 'wl-copy'), 0o755)
# Never the desktop's clipboard: a stand-in wl-copy, or no tool at all.
run([], fullscreen_mouse, serve_items([[message(rows_reply.replace('Row 23 of the reply.', 'Row 23.'))]]), variables={
    'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test', 'DISPLAY': '',
    'CLIPBOARD': clipboard})
run([], fullscreen_copied_by_the_terminal, serve_items([[message(rows_reply)]]))
wrapped_reply = ('The tests ran with cargo test --offline --locked --no-fail-fast, and every one of them '
                 'passed; a copy of this sentence comes out as one line.')
code_reply = '\n\n```sh\ncargo test \\\n  --all\n```'
run([], fullscreen_copy_unwrapped, serve_items([
    [tool_call('call_1', 'bash', {'command': "printf 'one\\n  two\\n'"})], [message(wrapped_reply + code_reply)],
]), variables={'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test', 'DISPLAY': '',
               'CLIPBOARD': clipboard})
full_width = 'Copied, and with its pad, this reply fills all 59 columns.'
run([], fullscreen_copy_into_the_dock, serve_items([
    [tool_call('call_1', 'bash', {'command': 'for w in a b; do\n  echo $w\ndone'})], [message(full_width)],
]), variables={'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test', 'DISPLAY': '',
               'CLIPBOARD': clipboard})
run([], copy_command, serve_items([
    [message(markdown_reply)],
    [message('Checking.'), tool_call('call_1', 'bash', {'command': 'sleep 2.5'})],
    [message('Checked.')],
]), rows=40, variables={'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test',
                        'DISPLAY': '', 'CLIPBOARD': clipboard})
run([], copy_command_by_the_terminal, serve_items([[message(markdown_reply)]]))
run([], fullscreen_copy_other_form, serve_items([[message(markdown_reply)]]),
    variables={'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test', 'DISPLAY': '',
               'CLIPBOARD': clipboard})
# With piped input the clipboard tool copies; without one there is no terminal for OSC 52.
for variables, said in [({'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test',
                          'CLIPBOARD': clipboard}, 'Copied last agent message to clipboard'),
                        ({}, 'Error: Failed to copy to clipboard')]:
    if os.path.exists(clipboard):
        os.remove(clipboard)
    ran = subprocess.run(agent(serve_items([[message('Piped **reply**.')]]), variables.get('XDG_CONFIG_HOME')),
                         cwd=project,
                         env=dict(env, **variables), input=b'go\n/copy\n', capture_output=True, timeout=30)
    assert said in ran.stderr.decode() and b'\x1b]52' not in ran.stderr, ran.stderr
    if variables:
        copied('Piped **reply**.')
    else:
        assert not os.path.exists(clipboard)
slow_bin = os.path.join(work, 'slow-clipboard-bin')
os.mkdir(slow_bin)
# A wl-copy that takes 0.4 s and logs each copy, a line each.
with open(os.path.join(slow_bin, 'wl-copy'), 'w') as script_file:
    script_file.write('#!/bin/sh\ncat > "$CLIPBOARD.new"\nsleep .4\n{ cat "$CLIPBOARD.new"; echo; } >> "$CLIPBOARD.log"\n'
                      'mv "$CLIPBOARD.new" "$CLIPBOARD"\n')
os.chmod(os.path.join(slow_bin, 'wl-copy'), 0o755)
for stale in [clipboard, clipboard + '.log']:
    if os.path.exists(stale):
        os.remove(stale)
selecting = config_home('copy-on-select', '{"copyOnSelect": true}')
run([], fullscreen_copy_on_select, serve_items([[message(rows_reply)]]), variables={
    'PATH': slow_bin + os.pathsep + env['PATH'], 'WAYLAND_DISPLAY': 'wayland-test', 'DISPLAY': '',
    'CLIPBOARD': clipboard, 'XDG_CONFIG_HOME': selecting, 'WT_SESSION': 'test'})
assert saved(selecting) == {'copyOnSelect': False}, open(settings_path(selecting)).read()
pastes = os.path.join(work, 'pastes')
# Stands in for the PowerShell kept for pastes and copies: checks it reads and writes the clipboard's
# text through Windows Forms, answers each `text` line with the text's length and bytes, and counts
# its starts and reads; the second read takes a second. A `copy` line's text goes to the stand-in
# clipboard file.
with open(os.path.join(clipboard_bin, 'powershell.exe'), 'w') as script_file:
    script_file.write('#!/bin/sh\n[ "$4" = -STA ] && [ "$5" = -Command ] || exit 1\n'
                      'case "$6" in *"Forms.Clipboard]::GetText()"*"Forms.Clipboard]::SetText("*) ;; *) exit 1;; esac\n'
                      'echo started >> "$PASTES.starts"\nprintf \'0\\n\'\n'
                      'while read -r request; do case $request in\n'
                      '"copy "*) printf %s "${request#copy }" | base64 -d > "$CLIPBOARD" || exit 1\n'
                      'printf \'0\\n\'; continue;;\ntext) ;; *) exit 1;; esac\n'
                      'count=$(cat "$PASTES" 2>/dev/null || echo 0)\necho $((count + 1)) > "$PASTES"\n'
                      '[ "$count" -ge 1 ] && sleep 1\nprintf \'18\\npasted\\r\\nsecond \\342\\200\\224\'\ndone\n')
os.chmod(os.path.join(clipboard_bin, 'powershell.exe'), 0o755)
known = set(session_files())
# Without WAYLAND_DISPLAY, wl-copy is not tried: the copies come through the stand-in PowerShell.
run([], fullscreen_paste_and_clicks, serve_items([[message(rows_reply)]]), variables={
    'PATH': clipboard_bin + os.pathsep + env['PATH'], 'WSL_DISTRO_NAME': 'Test', 'CLIPBOARD': clipboard,
    'PASTES': pastes})
(pasted,) = set(session_files()) - known
prompts = [line['content'] for line in map(json.loads, open(pasted)) if line.get('role') == 'user']
assert prompts == ['x pasted\nsecond \u2014'], prompts
assert open(pastes).read() == '2\n', open(pastes).read()
assert open(pastes + '.starts').read() == 'started\n', open(pastes + '.starts').read()
image_bin = os.path.join(work, 'image-bin')
os.mkdir(image_bin)
images = os.path.join(work, 'images')
os.mkdir(images)
image_reads = os.path.join(work, 'image-reads')
png = b'\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR'
# Checks the PowerShell kept for pastes is asked for the clipboard's image as PNG on standard output;
# it holds one twice, then none.
with open(os.path.join(image_bin, 'powershell.exe'), 'w') as script_file:
    script_file.write('#!/bin/sh\n[ "$4" = -STA ] && [ "$5" = -Command ] || exit 1\n'
                      'case "$6" in *"OpenStandardOutput()"*"Clipboard]::GetImage()"*"ImageFormat]::Png"*) ;;'
                      ' *) exit 1;; esac\nprintf \'0\\n\'\n'
                      'while read -r request; do [ "$request" = image ] || exit 1\n'
                      'count=$(cat "$READS" 2>/dev/null || echo 0)\necho $((count + 1)) > "$READS"\n'
                      'if [ "$count" -ge 2 ]; then printf \'0\\n\'; else '
                      'printf \'16\\n\\211PNG\\r\\n\\032\\n\\000\\000\\000\\rIHDR\'; fi; done\n')
os.chmod(os.path.join(image_bin, 'powershell.exe'), 0o755)
known = set(session_files())
run([], fullscreen_paste_image, serve_items([[message('Seen.')]]), columns=160, variables={
    'PATH': image_bin + os.pathsep + env['PATH'], 'WSL_DISTRO_NAME': 'Test', 'TMPDIR': images,
    'READS': image_reads})
(pasted,) = set(session_files()) - known
prompts = [line['content'] for line in map(json.loads, open(pasted)) if line.get('role') == 'user']
saved = sorted(os.listdir(images))
assert len(saved) == 2 and all(re.fullmatch(r'scramjet-clipboard-\d+-[0-9a-f]+\.png', name) for name in saved), saved
assert sorted(re.findall(r'\S+\.png', prompts[0])) == [os.path.join(images, name) for name in saved], prompts
assert re.fullmatch(r'look at \S+\.png and \S+\.png', prompts[0]), prompts
for name in saved:
    path = os.path.join(images, name)
    assert open(path, 'rb').read() == png and os.stat(path).st_mode & 0o777 == 0o600, path
assert open(image_reads).read() == '3\n', open(image_reads).read()
summary = '\n'.join('Point %d of the summary.' % number for number in range(1, 15))
long_line = "head -c 49000 /dev/zero | tr '\\0' a"
run([], fullscreen_collapsed, serve_items([
    [tool_call('call_1', 'bash', {'command': long_line})], [tool_call('call_2', 'bash', {'command': long_line})],
    [message('Printed.')], [message(summary)], [message('Greeted.')], [report('call_3')],
]))
run(['--continue'], fullscreen_collapsed_resumed, rows=40)
os.makedirs(os.path.join(env['XDG_CONFIG_HOME'], 'scramjet', 'agents'), exist_ok=True)
with open(os.path.join(env['XDG_CONFIG_HOME'], 'scramjet', 'agents', 'scout.md'), 'w') as file:
    file.write('---\nname: scout\ndescription: Looks around\ntools: ls\n---\n\nYou look around.\n')
subagent_gate = threading.Event()


def priced(input_tokens, output_tokens):
    return {'input_tokens': input_tokens, 'output_tokens': output_tokens,
            'total_tokens': input_tokens + output_tokens,
            'input_tokens_details': {'cached_tokens': 0, 'cache_write_tokens': 0}}


# At the model's prices: $1 a million input tokens and $5 output: $0.015, the child's $0.03 and
# $0.04, then $0.015.
run(['--model', 'gpt-6-luna'], fullscreen_subagent, serve_items([
    [tool_call('call_1', 'subagent', {'agent': 'scout', 'task': 'Look around the project.'})],
    [tool_call('call_2', 'ls', {'path': '.'})],
    [message('Found a.txt.\nLine 2\nLine 3\nLine 4\nLine 5\nLine 6\nLine 7\nLine 8')],
    [message('Scouted.')],
], gate=subagent_gate, gated=2, models=luna,
    usages=[priced(10_000, 1_000), priced(20_000, 2_000), priced(30_000, 2_000), priced(10_000, 1_000)]))
run(['--continue'], fullscreen_subagent_resumed)


def tiny_png(width, height):
    rows = b''.join(b'\x00' + b'\xff\x00\x00' * width for _ in range(height))

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))


ATTACHED = ' \u203a @notes.md @shots/dot.png What are these?\n\n\n \u2026 (sent as 5 lines, Ctrl+O to expand)'


def attached_files(read, until, send, output):
    # The command line's files go with its first message, which runs at once and shows as typed.
    shown, on_screen = full_screen()(read, output)
    rows = on_screen('A note and a dot.')
    assert ATTACHED in '\n'.join(rows), rows
    # Ctrl+O shows what was sent in the same box.
    send(b'\x0f')
    rows = on_screen('first note')
    assert ' first note' in rows, rows
    send(b'\x04')


def attached_files_resumed(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    rows = on_screen('A note and a dot.')
    assert ATTACHED in '\n'.join(rows), rows
    send(b'\x04')


def attached_alone(read, until, send, output):
    shown, on_screen = full_screen()(read, output)
    rows = on_screen('A note.')
    assert ' \u203a @notes.md\n\n\n \u2026 (sent as 3 lines, Ctrl+O to expand)' in '\n'.join(rows), rows
    send(b'\x04')


def printed_attached(read, until, send, output):
    until(b'Second.', until(b'First.'))


os.makedirs(os.path.join(project, 'shots'))
dot = tiny_png(2, 1)
with open(os.path.join(project, 'shots', 'dot.png'), 'wb') as file:
    file.write(dot)
with open(os.path.join(project, 'notes.md'), 'w') as file:
    file.write('first note')
real = os.path.realpath(project)
notes_element = '<file name="%s/notes.md">\nfirst note\n</file>\n' % real
sent_bodies = []
run(['@notes.md', '@shots/dot.png', 'What are these?'], attached_files,
    serve_items([[message('A note and a dot.')]], bodies=sent_bodies))
assert sent_bodies[0]['input'] == [{'role': 'user', 'content': [
    {'type': 'input_text', 'text': notes_element + '<file name="%s/shots/dot.png"></file>\nWhat are these?' % real},
    {'type': 'input_image', 'detail': 'auto', 'image_url': 'data:image/png;base64,' + base64.b64encode(dot).decode()},
]}], sent_bodies
run(['--continue'], attached_files_resumed)
# Files alone are the first message.
sent_bodies = []
run(['@notes.md'], attached_alone, serve_items([[message('A note.')]], bodies=sent_bodies))
assert sent_bodies[0]['input'] == [{'role': 'user', 'content': notes_element}], sent_bodies
# With -p, the messages run one after another, the first with the files.
sent_bodies = []
run(['-p', '@notes.md', 'one', 'two'], printed_attached,
    serve_items([[message('First.')], [message('Second.')]], bodies=sent_bodies))
assert [body['input'][-1] for body in sent_bodies] == [
    {'role': 'user', 'content': notes_element + 'one'}, {'role': 'user', 'content': 'two'}], sent_bodies
assert sent_bodies[1]['input'][0] == sent_bodies[0]['input'][0], sent_bodies
shutil.rmtree(os.path.join(project, 'shots'))
os.remove(os.path.join(project, 'notes.md'))
# As Scramjet's, the project's .scramjet/SYSTEM.md replaces the instructions' opening, and
# --system-prompt (a text, or a file's contents) replaces both; --append-system-prompt follows it;
# -nc leaves out the context files.
context_file = os.path.join(project, 'AGENTS.md')
with open(context_file, 'w') as file:
    file.write('Context here.\n')
system_md = os.path.join(project, '.scramjet', 'SYSTEM.md')
os.makedirs(os.path.dirname(system_md), exist_ok=True)
with open(system_md, 'w') as file:
    file.write('From SYSTEM.md.\n')
appended = os.path.join(work, 'appended.md')
with open(appended, 'w') as file:
    file.write('From a file.\n')
sent_bodies = []
for arguments in [[], ['--system-prompt', 'Given.', '--append-system-prompt', appended,
                       '--append-system-prompt', 'Inline.', '-nc']]:
    ran = subprocess.run([*agent(serve_items([[message('Done.')]], bodies=sent_bodies)), *arguments,
                          '-p', 'go'], cwd=project, env=env, capture_output=True, timeout=30)
    assert ran.returncode == 0, ran
found, given = (body['instructions'] for body in sent_bodies)
assert found.startswith('From SYSTEM.md.\n\n# Project Context\n'), found
assert '\n## %s\n\nContext here.\n' % os.path.realpath(context_file) in found, found
# Then the skills, here the built-in set's, then the harness's own section.
assert given.startswith('Given.\n\nFrom a file.\n\nInline.\n\nThe following skills provide'), given
assert '</available_skills>\n\n# Scramjet\n' in given, given
os.remove(context_file)
os.remove(system_md)
print('agent editor journeys passed')
