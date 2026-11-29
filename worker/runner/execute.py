#!/usr/bin/env python3
"""Trusted container entry point. Never run this on the host for untrusted jobs."""
import json
import base64
import os
from pathlib import Path
import re
import urllib.request
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import tarfile
import tempfile
import time


HEADER_LIMIT = 16 * 1024 * 1024
# One `same/<version>` member: the Worker ends one at 256 KiB of paths.
SHARED_LIMIT = 4 * 1024 * 1024
# Rio's own analysis artifact (stdout of `rio-runner inside`) has its own bound; command
# output keeps `output_bytes`.
ARTIFACT_LIMIT = 12 * 1024 * 1024
RUNNER = '/usr/local/bin/rio-runner'
RIO = '/usr/local/bin/rio'
VERSIONS = ('base', 'head')
# A prepare job clones, snapshots and builds the graph within ten minutes.
PREPARE_WALL_MS = 600000
# Analysis jobs (checks, graph, static) and run commands; jobs.ts holds the same values.
ANALYSIS_WALL_MS = 480000
RUN_WALL_MS = 120000
CLONE_URL = re.compile(r'^https://[A-Za-z0-9.-]+(:[0-9]{1,5})?/[A-Za-z0-9._-]+/[A-Za-z0-9._-]+?(\.git)?$')
SHA = re.compile(r'^[0-9a-f]{40}$')
SNAPSHOT_ID = re.compile(r'^[0-9a-f]{64}$')
WORK = Path('/work')
CACHE_ROOT = Path('/tmp/rio-cache')
_REFLINK_SUPPORTED = None


def safe_path(name):
    parts = name.split('/')
    return bool(name) and not name.startswith('/') and '\\' not in name and '\0' not in name and all(p not in ('', '.', '..') and p.lower() != '.git' for p in parts)


def write_member(tree, path, source, mode):
    # Nothing but directories and regular files is ever created, but check every component
    # without following links so a duplicate or file/directory overlap cannot escape.
    directory = tree
    for part in path.split('/')[:-1]:
        directory = directory / part
        if os.path.lexists(directory):
            assert stat.S_ISDIR(os.lstat(directory).st_mode), 'archive member overlaps a file'
        else:
            directory.mkdir()
    descriptor = os.open(tree / path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(descriptor, 'wb') as target:
        shutil.copyfileobj(source, target, 1 << 20)
        os.fchmod(target.fileno(), mode)


def link_shared(root, version, paths):
    """Gives `version` the files that equal the other tree's file of the same path, which the
    archive carries once, as hard links: an unchanged file is stored once, so two trees of a
    large repository take the room of one. The source is a regular file this executor wrote.
    Only analysis jobs get both trees, and they run Rio's own checks, which read sources; a tool
    that rewrote an unchanged file in place would change it in both trees."""
    other = VERSIONS[1 - VERSIONS.index(version)]
    assert isinstance(paths, list), 'invalid shared member'
    for path in paths:
        assert isinstance(path, str) and safe_path(path), 'unsafe archive member'
        source = root / other / path
        status = os.lstat(source)
        if stat.S_ISDIR(status.st_mode):
            raise IsADirectoryError(path)
        assert stat.S_ISREG(status.st_mode), 'shared member is not a regular file'
        # Check every component without following links, as `write_member` does.
        directory = root / version
        for part in path.split('/')[:-1]:
            directory = directory / part
            if os.path.lexists(directory):
                assert stat.S_ISDIR(os.lstat(directory).st_mode), 'archive member overlaps a file'
            else:
                directory.mkdir()
        os.link(source, root / version / path, follow_symlinks=False)


def extract(stream, root, needs):
    """Stream-extract the job archive: only regular `base/<path>` or `head/<path>` members of
    needed versions with mode 0644 or 0755, and `same/<version>` members: a JSON array of the
    paths whose file equals the other tree's, sent after that tree. Directory entries, links and
    every other member type abort the job; never use extractall on repository-controlled
    archives."""
    with tarfile.open(fileobj=stream, mode='r|', encoding='utf-8', errors='strict') as archive:
        for member in archive:
            assert member.isreg(), 'archive member is not a regular file'
            version, _, path = member.name.partition('/')
            if version == 'same':
                assert path in needs and set(needs) == set(VERSIONS) and member.size <= SHARED_LIMIT, 'unsafe archive member'
                link_shared(root, path, json.loads(archive.extractfile(member).read()))
                continue
            assert version in needs and safe_path(path), 'unsafe archive member'
            assert member.mode in (0o644, 0o755), 'unsupported archive member mode'
            write_member(root / version, path, archive.extractfile(member), member.mode)


def run_command(job, command, cwd, analysis=False, timing=None):
    timing = dict(timing or {})
    limits = job['limits']
    artifact_bytes = limits.get('artifact_bytes', 0)
    # Only a fixed environment reaches repository code; provider and API secrets stay outside.
    # RUSTUP_HOME names the image's toolchains: without it rustup looks under HOME, finds
    # none, and reports a project's pinned toolchain as not installed.
    env_root = str(cwd.parent)
    env = {'PATH': '/usr/local/cargo/bin:/usr/local/bin:/usr/bin:/bin', 'HOME': env_root, 'TMPDIR': env_root, 'CI': 'true', 'RIO_CONTAINER': '1', 'RUSTUP_HOME': '/usr/local/rustup', 'CARGO_NET_OFFLINE': 'true', 'PIP_NO_INDEX': '1', 'npm_config_offline': 'true'}
    try:
        process = subprocess.Popen(command, cwd=cwd, env=env, stdin=subprocess.PIPE if analysis else subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    except OSError:
        return dict(job_id=job['job_id'], attempt=job['attempt'], version=job['version'], exit_code=127, stdout='', stderr='command could not be started', timed_out=False, truncated=False, outcome='spawn_failed', timing=timing)
    if analysis:
        process.stdin.write(json.dumps(job, separators=(',', ':')).encode() + b'\n')
        process.stdin.close()
    selector = selectors.DefaultSelector()
    selector.register(process.stdout, selectors.EVENT_READ, 'stdout')
    selector.register(process.stderr, selectors.EVENT_READ, 'stderr')
    output = {'stdout': bytearray(), 'stderr': bytearray()}
    started = time.monotonic()
    deadline = started + limits['wall_ms'] / 1000
    timed_out = truncated = False
    while selector.get_map():
        if time.monotonic() >= deadline:
            timed_out = True
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        for key, _ in selector.select(timeout=0.05):
            chunk = os.read(key.fileobj.fileno(), 8192)
            if not chunk:
                selector.unregister(key.fileobj)
                continue
            if analysis and key.data == 'stdout':
                room = artifact_bytes - len(output['stdout'])
            else:
                room = limits['output_bytes'] - len(output['stderr']) - (0 if analysis else len(output['stdout']))
            output[key.data].extend(chunk[:max(0, room)])
            if len(chunk) > room:
                truncated = True
                os.killpg(process.pid, signal.SIGKILL)
        if timed_out or truncated:
            # Kill the whole group, including descendants that hold pipes open.
            break
    process.wait(timeout=5)
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    selector.close()
    process.stdout.close()
    process.stderr.close()
    streams = {k: v.decode('utf-8', errors='replace') for k, v in output.items()}
    if analysis:
        # The artifact is returned once, parsed, never echoed as command output.
        artifact = streams['stdout']
        streams['stdout'] = ''
    timing['command_ms'] = round((time.monotonic() - started) * 1000)
    result = dict(outcome='exited', job_id=job['job_id'], attempt=job['attempt'], version=job['version'], exit_code=process.returncode, timed_out=timed_out, truncated=truncated, timing=timing, **streams)
    if timed_out:
        result['phase'] = 'command'
    if analysis and process.returncode == 0 and not truncated:
        result['artifact'] = json.loads(artifact)
    return result


def execute(stream):
    header = stream.readline(HEADER_LIMIT + 1)
    assert header.endswith(b'\n'), 'missing or oversized job header'
    job = json.loads(header)
    assert job['protocol'] == 1 and job['network'] is False
    limits = job['limits']
    wall = PREPARE_WALL_MS if job['kind'] == 'prepare' else ANALYSIS_WALL_MS if job['kind'] in ('checks', 'graph', 'static') else RUN_WALL_MS
    assert 0 < limits['wall_ms'] <= wall and 0 < limits['output_bytes'] <= 1048576
    analysis = job['kind'] != 'run'
    artifact_bytes = limits.get('artifact_bytes', 0)
    assert (0 < artifact_bytes <= ARTIFACT_LIMIT) if analysis else not artifact_bytes, 'invalid artifact limit'
    needs = job['needs']
    assert isinstance(needs, list) and len(set(needs)) == len(needs) and set(needs) <= set(VERSIONS)
    if job['kind'] == 'run':
        assert job['version'] in needs
    else:
        # Analysis compares both trees; an absent one would silently look empty.
        assert set(needs) == set(VERSIONS)
    assert isinstance(job.get('links', {}), dict) and set(job.get('links', {})) <= set(needs)
    with tempfile.TemporaryDirectory(prefix='rio-') as directory:
        root = Path(directory)
        for version in VERSIONS:
            (root / version).mkdir()
        # Symbolic links stay in the header's `links`; they are never materialized.
        started = time.monotonic()
        extract(stream, root, needs)
        # Reading the archive and writing the trees, then the command: a deadline or a slow job
        # is reported with where its time went.
        timing = {'extract_ms': round((time.monotonic() - started) * 1000)}
        command = job['command']
        assert isinstance(command, list) and 0 < len(command) <= 128 and all(isinstance(x, str) and len(x) <= 16000 for x in command)
        if job['kind'] in ('checks', 'graph', 'static', 'prepare'):
            command = [RUNNER, 'inside', job['kind'], '--base', str(root / 'base'), '--head', str(root / 'head')]
            cwd = root / 'head'
        else:
            assert job['kind'] == 'run'
            cwd = root / job['version']
        return run_command(job, command, cwd, analysis=analysis, timing=timing)


def _freeze_tree(tree_dir):
    count = 0
    max_ctime = 0
    max_mtime = 0
    for dirpath, _, filenames in os.walk(tree_dir):
        for name in filenames:
            path = os.path.join(dirpath, name)
            st = os.lstat(path)
            assert stat.S_ISREG(st.st_mode)
            mode = 0o555 if (stat.S_IMODE(st.st_mode) & 0o100) else 0o444
            os.chmod(path, mode)
            after = os.lstat(path)
            count += 1
            if after.st_ctime_ns > max_ctime:
                max_ctime = after.st_ctime_ns
            if after.st_mtime_ns > max_mtime:
                max_mtime = after.st_mtime_ns
    return count, max_ctime, max_mtime


def _verify_cache_clean(tree_dir, ready):
    expected_count = ready['files']
    max_mtime = ready['max_mtime_ns']
    count = 0
    try:
        for dirpath, _, filenames in os.walk(tree_dir):
            for name in filenames:
                path = os.path.join(dirpath, name)
                st = os.lstat(path)
                if not stat.S_ISREG(st.st_mode):
                    return False
                # Hardlink creation/removal updates inode ctime, so verify mode, mtime, and file count.
                if (st.st_mode & 0o222) != 0 or st.st_mtime_ns > max_mtime:
                    return False
                count += 1
    except OSError:
        return False
    return count == expected_count


def _hardlink_tree(src, dst):
    os.makedirs(dst, mode=0o755, exist_ok=True)
    with os.scandir(src) as entries:
        for entry in entries:
            target = os.path.join(dst, entry.name)
            if entry.is_dir(follow_symlinks=False):
                _hardlink_tree(entry.path, target)
            elif entry.is_file(follow_symlinks=False):
                os.link(entry.path, target)


def _mirror_tree(src_tree, dst_tree):
    global _REFLINK_SUPPORTED
    if _REFLINK_SUPPORTED is not False:
        try:
            res = subprocess.run(['/bin/cp', '-a', '--reflink=always', str(src_tree), str(dst_tree)], capture_output=True)
            if res.returncode == 0:
                _REFLINK_SUPPORTED = True
                return False
        except OSError:
            pass
        _REFLINK_SUPPORTED = False
        shutil.rmtree(dst_tree, ignore_errors=True)
    _hardlink_tree(str(src_tree), str(dst_tree))
    return True


def hydrate(stream, cache_root=CACHE_ROOT):
    header = stream.readline(HEADER_LIMIT + 1)
    assert header.endswith(b'\n'), 'missing or oversized job header'
    job = json.loads(header)
    assert job['protocol'] == 1
    snapshot_id = job['snapshot_id']
    version = job['version']
    assert isinstance(snapshot_id, str) and SNAPSHOT_ID.match(snapshot_id), 'invalid snapshot_id'
    assert version in VERSIONS, 'invalid version'
    needs = job.get('needs', [version])
    assert isinstance(needs, list) and needs == [version], 'hydrate expects single needed version'
    assert isinstance(job.get('links', {}), dict) and set(job.get('links', {})) <= set(needs)
    parent = Path(cache_root) / snapshot_id
    parent.mkdir(parents=True, exist_ok=True)
    staging = parent / f'.{version}.tmp-{os.getpid()}-{time.monotonic_ns()}'
    staging.mkdir()
    try:
        (staging / version).mkdir()
        started = time.monotonic()
        extract(stream, staging, [version])
        extract_ms = round((time.monotonic() - started) * 1000)
        tree_dir = staging / 'tree'
        (staging / version).rename(tree_dir)
        files, max_ctime_ns, max_mtime_ns = _freeze_tree(str(tree_dir))
        (staging / '.ready').write_text(json.dumps({'files': files, 'max_ctime_ns': max_ctime_ns, 'max_mtime_ns': max_mtime_ns}))
        target = parent / version
        old = parent / f'.{version}.old-{os.getpid()}-{time.monotonic_ns()}' if target.exists() else None
        if old is not None:
            target.rename(old)
        staging.rename(target)
        if old is not None:
            shutil.rmtree(old, ignore_errors=True)
        return {'hydrated': True, 'extract_ms': extract_ms, 'files': files}
    except Exception:
        shutil.rmtree(staging, ignore_errors=True)
        raise


def run_cached(stream, cache_root=CACHE_ROOT):
    header = stream.readline(HEADER_LIMIT + 1)
    assert header.endswith(b'\n'), 'missing or oversized job header'
    job = json.loads(header)
    assert job['protocol'] == 1 and job['network'] is False and job['kind'] == 'run'
    limits = job['limits']
    assert 0 < limits['wall_ms'] <= RUN_WALL_MS and 0 < limits['output_bytes'] <= 1048576
    assert not limits.get('artifact_bytes', 0), 'invalid artifact limit'
    snapshot_id = job['snapshot_id']
    version = job['version']
    assert isinstance(snapshot_id, str) and SNAPSHOT_ID.match(snapshot_id), 'invalid snapshot_id'
    assert version in VERSIONS, 'invalid version'
    command = job['command']
    assert isinstance(command, list) and 0 < len(command) <= 128 and all(isinstance(x, str) and len(x) <= 16000 for x in command)
    entry_dir = Path(cache_root) / snapshot_id / version
    ready_path = entry_dir / '.ready'
    tree_dir = entry_dir / 'tree'
    if not ready_path.is_file() or not tree_dir.is_dir():
        return {'outcome': 'cache_miss', 'job_id': job['job_id'], 'attempt': job['attempt'], 'version': version}
    try:
        ready = json.loads(ready_path.read_text())
    except Exception:
        ready_path.unlink(missing_ok=True)
        return {'outcome': 'cache_miss', 'job_id': job['job_id'], 'attempt': job['attempt'], 'version': version}
    if not _verify_cache_clean(str(tree_dir), ready):
        ready_path.unlink(missing_ok=True)
        return {'outcome': 'cache_miss', 'cache_tainted': True, 'job_id': job['job_id'], 'attempt': job['attempt'], 'version': version}
    with tempfile.TemporaryDirectory(prefix='rio-run-') as directory:
        cwd = Path(directory) / version
        started = time.monotonic()
        used_hardlinks = _mirror_tree(tree_dir, cwd)
        setup_ms = round((time.monotonic() - started) * 1000)
        result = run_command(job, command, cwd, analysis=False, timing={'setup_ms': setup_ms, 'transfer_ms': 0, 'archive_bytes': 0, 'storage_ms': 0})
        result['cache_hit'] = True
        if used_hardlinks and not _verify_cache_clean(str(tree_dir), ready):
            ready_path.unlink(missing_ok=True)
            result['cache_tainted'] = True
        return result


SEARCH_OUTPUT_LIMIT = 24000
SEARCH_MAX_FILE_BYTES = 2 * 1024 * 1024


def _glob_to_regex(pattern):
    parts = []
    i = 0
    n = len(pattern)
    while i < n:
        if pattern[i:i + 3] == '**/':
            parts.append('(?:.*/)?')
            i += 3
        elif pattern[i:i + 2] == '**':
            parts.append('.*')
            i += 2
        elif pattern[i] == '*':
            parts.append('[^/]*')
            i += 1
        elif pattern[i] == '?':
            parts.append('[^/]')
            i += 1
        else:
            parts.append(re.escape(pattern[i]))
            i += 1
    return re.compile('^' + ''.join(parts) + '$')


def _scope_globs(scope):
    plain = re.sub(r'^(?:\./)+', '', scope).rstrip('/')
    if plain in ('', '.', '*', '**', '**/*'):
        return None, plain
    if '/' in plain:
        return [plain, f'{plain}/**'], plain
    return [f'**/{plain}', f'**/{plain}/**'], plain


def _match_scope_python(rel_path, plain):
    if plain in ('', '.', '*', '**', '**/*'):
        return True
    if rel_path == plain or rel_path.startswith(f'{plain}/'):
        return True
    if '/' in plain:
        return bool(_glob_to_regex(plain).match(rel_path) or _glob_to_regex(f'{plain}/**').match(rel_path))
    return bool(_glob_to_regex(f'**/{plain}').match(rel_path) or _glob_to_regex(f'**/{plain}/**').match(rel_path))


def search_cached(stream, cache_root=CACHE_ROOT):
    header = stream.readline(HEADER_LIMIT + 1)
    assert header.endswith(b'\n'), 'missing or oversized search header'
    req = json.loads(header)
    assert req.get('protocol') == 1, 'invalid protocol'
    snapshot_id = req['snapshot_id']
    version = req['version']
    pattern = req['pattern']
    scoped = bool(req.get('scoped', False))
    scope = req.get('scope', '**')
    if not scoped and scope == '':
        scope = '**'
    assert isinstance(snapshot_id, str) and SNAPSHOT_ID.match(snapshot_id), 'invalid snapshot_id'
    assert version in VERSIONS, 'invalid version'
    assert isinstance(pattern, str) and 0 < len(pattern) <= 500, 'invalid pattern'
    assert isinstance(scope, str) and 0 < len(scope) <= 500 and '..' not in scope and not scope.startswith('/'), 'invalid scope'
    entry_dir = Path(cache_root) / snapshot_id / version
    ready_path = entry_dir / '.ready'
    tree_dir = entry_dir / 'tree'
    if not ready_path.is_file() or not tree_dir.is_dir():
        return {'outcome': 'cache_miss', 'version': version}
    started = time.monotonic()
    globs, plain = _scope_globs(scope)
    exact_file = bool(plain) and not any(ch in plain for ch in '*?[]{}') and (tree_dir / plain).is_file()
    results = []
    size = 0
    truncated = False
    rg_bin = shutil.which('rg')
    if rg_bin:
        cmd = [
            rg_bin, '--fixed-strings', '--line-number', '--no-heading',
            '--with-filename', '--color=never', '--no-ignore', '--hidden',
            '--sort=path',
        ]
        if not exact_file:
            cmd.extend(['--max-filesize', str(SEARCH_MAX_FILE_BYTES)])
        if exact_file:
            cmd.extend(['--', pattern, plain])
        else:
            if globs:
                for g in globs:
                    cmd.extend(['--glob', g])
            cmd.extend(['--', pattern, '.'])
        proc = subprocess.Popen(
            cmd, cwd=tree_dir, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        try:
            for raw_line in proc.stdout:
                line = raw_line.decode('utf-8', errors='replace').rstrip('\r\n')
                # Format: path:lineno:text (with leading ./ stripped)
                p1 = line.find(':')
                if p1 <= 0:
                    continue
                p2 = line.find(':', p1 + 1)
                if p2 <= p1 + 1:
                    continue
                rel = line[:p1]
                if rel.startswith('./'):
                    rel = rel[2:]
                try:
                    lineno = int(line[p1 + 1:p2])
                except ValueError:
                    continue
                text = line[p2 + 1:][:1000]
                item = {'path': rel, 'line': lineno, 'text': text}
                cost = len(json.dumps(item, separators=(',', ':')))
                if size + cost > SEARCH_OUTPUT_LIMIT:
                    truncated = True
                    break
                size += cost
                results.append(item)
        finally:
            if truncated:
                proc.kill()
            proc.stdout.close()
            proc.stderr.close()
            proc.wait(timeout=5)
    else:
        needle = pattern.encode('utf-8')
        all_files = []
        if exact_file:
            all_files.append(plain)
        else:
            for dirpath, dirnames, filenames in os.walk(tree_dir):
                dirnames.sort()
                filenames.sort()
                for fname in filenames:
                    full = os.path.join(dirpath, fname)
                    rel = os.path.relpath(full, tree_dir).replace(os.sep, '/')
                    if scoped and not _match_scope_python(rel, plain):
                        continue
                    all_files.append(rel)
            all_files.sort()
        for rel in all_files:
            full = tree_dir / rel
            try:
                st = os.lstat(full)
                if not stat.S_ISREG(st.st_mode):
                    continue
                if not exact_file and st.st_size > SEARCH_MAX_FILE_BYTES:
                    continue
                data = full.read_bytes()
            except OSError:
                continue
            if needle not in data:
                continue
            try:
                decoded = data.decode('utf-8')
            except UnicodeDecodeError:
                continue
            for i, text_line in enumerate(decoded.split('\n'), 1):
                if pattern in text_line:
                    item = {'path': rel, 'line': i, 'text': text_line[:1000]}
                    cost = len(json.dumps(item, separators=(',', ':')))
                    if size + cost > SEARCH_OUTPUT_LIMIT:
                        truncated = True
                        break
                    size += cost
                    results.append(item)
            if truncated:
                break
    out = {
        'outcome': 'ok',
        'results': results,
        'truncated': truncated,
        'version': version,
        'search_ms': round((time.monotonic() - started) * 1000),
    }
    if scoped:
        out['scope'] = scope
    return out


def git(args, env, timeout):
    """Runs git without a shell; output that could echo a credential is never returned."""
    result = subprocess.run(['/usr/bin/git', *args], cwd=WORK / 'repo', env=env, stdin=subprocess.DEVNULL,
                            capture_output=True, timeout=timeout)
    if result.returncode != 0:
        first = next((line.strip() for line in result.stderr.decode('utf-8', 'replace').splitlines()
                      if line.strip().startswith(('fatal:', 'error:', 'remote:'))), 'git failed')
        raise RuntimeError(first[:200])
    return result.stdout


def clone(spec):
    """Clone phase of a self-hosted prepare job: the only phase with network and the
    installation token. Fetches exactly the two commits, then revokes the token."""
    token = os.environ.pop('RIO_GITHUB_TOKEN', '')
    api = os.environ.pop('RIO_GITHUB_API_URL', 'https://api.github.com').rstrip('/')
    assert token, 'missing installation token'
    assert CLONE_URL.match(spec['clone_url']), 'invalid clone URL'
    assert SHA.match(spec['base_sha']) and SHA.match(spec['head_sha']), 'invalid commit'
    (WORK / 'repo').mkdir()
    header = base64.b64encode(f'x-access-token:{token}'.encode()).decode()
    # The credential reaches git through its environment only, never argv or a file.
    env = {'PATH': '/usr/bin:/bin', 'HOME': '/tmp', 'GIT_TERMINAL_PROMPT': '0', 'GIT_CONFIG_NOSYSTEM': '1',
           'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_CONFIG_COUNT': '1', 'GIT_CONFIG_KEY_0': 'http.extraHeader',
           'GIT_CONFIG_VALUE_0': f'Authorization: Basic {header}'}
    if spec.get('ca'):
        env['GIT_SSL_CAINFO'] = '/etc/rio/ca.pem'
    try:
        git(['init', '-q', '.'], env, 30)
        git(['remote', 'add', 'origin', spec['clone_url']], env, 30)
        git(['fetch', '-q', '--no-tags', '--depth=1', 'origin', spec['base_sha'], spec['head_sha']], env, 240)
        for sha in (spec['base_sha'], spec['head_sha']):
            git(['cat-file', '-e', f'{sha}^{{commit}}'], env, 30)
    finally:
        request = urllib.request.Request(f'{api}/installation/token', method='DELETE',
                                         headers={'Authorization': f'Bearer {token}', 'Accept': 'application/vnd.github+json', 'User-Agent': 'rio-runner'})
        try:
            context = None
            if spec.get('ca'):
                import ssl
                context = ssl.create_default_context(cafile='/etc/rio/ca.pem')
            urllib.request.urlopen(request, timeout=10, context=context).close()
        except Exception:
            pass  # The host revokes it again; an expired token needs nothing.
    return {'cloned': True}


def isolated():
    """The analysis phase runs only without a route and without the token."""
    routes = [line.split()[0] for line in open('/proc/net/route').read().splitlines()[1:] if line.strip()]
    ipv6 = [line.split()[-1] for line in open('/proc/net/ipv6_route').read().splitlines() if line.split()[-1] != 'lo'] if os.path.exists('/proc/net/ipv6_route') else []
    return {'routes': [r for r in routes if r != 'lo'] + ipv6, 'token': any(k.startswith('RIO_GITHUB') for k in os.environ)}


def prepare(spec):
    """Analysis phase of a self-hosted prepare job: `rio prepare --output` over the clone."""
    isolation = isolated()
    assert not isolation['routes'] and not isolation['token'], 'analysis phase has a network route or the token'
    assert SHA.match(spec['base_sha']) and SHA.match(spec['head_sha']), 'invalid commit'
    env = {'PATH': '/usr/local/bin:/usr/bin:/bin', 'HOME': '/tmp', 'TMPDIR': '/tmp', 'RIO_CONTAINER': '1'}
    result = subprocess.run([RIO, 'prepare', '--base', spec['base_sha'], '--head', spec['head_sha'], '--output', str(WORK / 'out')],
                            cwd=WORK / 'repo', env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=PREPARE_WALL_MS / 1000)
    if result.returncode != 0:
        raise RuntimeError(result.stderr.decode('utf-8', 'replace').strip().splitlines()[-1][:300] if result.stderr.strip() else 'rio prepare failed')
    return {'isolation': {'network': False, 'token': False}}


if __name__ == '__main__':
    try:
        mode = sys.argv[1] if len(sys.argv) > 1 else 'execute'
        if mode == 'clone':
            print(json.dumps(clone(json.loads(sys.stdin.buffer.read(65536)))))
            sys.exit(0)
        if mode == 'prepare':
            print(json.dumps(prepare(json.loads(sys.stdin.buffer.read(65536)))))
            sys.exit(0)
        if mode == 'hydrate':
            print(json.dumps(hydrate(sys.stdin.buffer), separators=(',', ':')))
            sys.exit(0)
        if mode == 'run-cached':
            print(json.dumps(run_cached(sys.stdin.buffer), separators=(',', ':')))
            sys.exit(0)
        if mode == 'search-cached':
            print(json.dumps(search_cached(sys.stdin.buffer), separators=(',', ':')))
            sys.exit(0)
        print(json.dumps(execute(sys.stdin.buffer), separators=(',', ':')))
    except Exception as error:
        print(type(error).__name__ + ': ' + str(error), file=sys.stderr)
        sys.exit(1)
