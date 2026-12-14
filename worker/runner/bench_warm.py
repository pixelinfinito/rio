"""Compare warm runner sizes locally. Requires Docker with cgroup v2 and a built runner image."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import io
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tarfile
import tempfile
import time


FILES = 30000
FILE_BYTES = 15658
SNAPSHOT = 'e' * 64
EXECUTOR = '/opt/rio/execute.py'


def archive(output, version):
    header = dict(protocol=1, snapshot_id=SNAPSHOT, version=version)
    output.write(json.dumps(header).encode() + b'\n')
    with tarfile.open(fileobj=output, mode='w|', bufsize=1024 * 1024) as tar:
        for i in range(FILES):
            text = f'export const tag_{i:05d} = "{version}";\n'.encode()
            content = (text + b'// synthetic input\n' * 900)[:FILE_BYTES]
            info = tarfile.TarInfo(f'{version}/pkg{i // 100:04d}/sample{i:05d}.ts')
            info.size = len(content)
            tar.addfile(info, io.BytesIO(content))


def bounded_argv(command):
    """Use the Worker's actual small-tier argv for a synthetic data inspection."""
    script = """import { smallWarmArgv } from './src/warm-routing.ts';
console.log(JSON.stringify(smallWarmArgv(JSON.parse(process.argv[1]))));"""
    bounded = json.loads(subprocess.check_output(
        ['node', '--input-type=module', '-e', script, json.dumps(command)],
        cwd=Path(__file__).resolve().parents[1],
    ))
    assert bounded[0] == '/usr/bin/prlimit' and bounded[-3:] == command
    return bounded


def operation(index, reader):
    version = 'head' if index % 2 else 'base'
    req = dict(protocol=1, snapshot_id=SNAPSHOT, version=version)
    if index < 4:
        mode = 'search-cached'
        pattern = ['tag_29999', 'not-present', 'tag_28500', 'tag_29000'][index]
        req.update(pattern=pattern, scoped=False, scope='**')
    else:
        mode = 'run-cached'
        req.update(kind='run', network=False, job_id=str(index), attempt=1,
                   command=reader or ['wc', '-c', 'pkg0299/sample29999.ts'],
                   limits={'wall_ms': 120000, 'output_bytes': 32768})
    raw = subprocess.check_output(['/usr/bin/python3', EXECUTOR, mode],
                                  input=json.dumps(req).encode() + b'\n', timeout=90)
    data = json.loads(raw)
    if index < 4:
        assert data['outcome'] == 'ok' and not data['truncated']
        assert len(data['results']) == (0 if index == 1 else 1)
        data.pop('search_ms', None)
    else:
        assert data['exit_code'] == 0 and data['cache_hit'] and not data['truncated']
        expected = [version] if reader else [str(FILE_BYTES), 'pkg0299/sample29999.ts']
        assert data['stdout'].split() == expected
        data.pop('timing', None)
    return data


def in_container(gib, reader):
    cgroup = Path('/sys/fs/cgroup')
    assert int((cgroup / 'memory.max').read_text()) == gib * 2**30
    quota, period = map(int, (cgroup / 'cpu.max').read_text().split())
    assert quota == 4 * period
    batches = []
    with ThreadPoolExecutor(max_workers=6) as pool:
        for size in (4, 4, 4, 4, 4, 6, 6):
            start = time.monotonic()
            results = list(pool.map(lambda index: operation(index, reader), range(size)))
            elapsed = round(1000 * (time.monotonic() - start))
            digest = hashlib.sha256(json.dumps(results, sort_keys=True).encode()).hexdigest()
            batches.append((size, elapsed, digest))
    events = (cgroup / 'memory.events').read_text().splitlines()
    assert all(int(row.split()[1]) == 0 for row in events), events
    print(json.dumps(dict(batches=batches, peak=int((cgroup / 'memory.peak').read_text()))))


def trial(image, root, gib, reader):
    memory = f'{gib}g'
    name = subprocess.check_output([
        'docker', 'run', '-d', '--rm', '--cpus', '4', '--memory', memory, '--memory-swap', memory,
        '--network', 'none', '--cap-drop', 'ALL', '--entrypoint', '/bin/sleep', image, '600',
    ], text=True).strip()
    try:
        execute = ['docker', 'exec', '-i', name, '/usr/bin/python3']
        extract = []
        for version in ('head', 'base'):
            with (root / version).open('rb') as stream:
                raw = subprocess.check_output([*execute, EXECUTOR, 'hydrate'], stdin=stream, timeout=140)
            result = json.loads(raw)
            assert result['hydrated'] and result['files'] == FILES
            extract.append(result['extract_ms'])
        raw = subprocess.check_output([*execute, '-', str(gib), json.dumps(reader)],
                                      input=Path(__file__).read_bytes(), timeout=240)
        row = dict(gib=gib, extract=extract, **json.loads(raw))
        print(f'{gib} GiB, peak {row["peak"] / 2**30:.3f} GiB, extract {extract} ms', flush=True)
        return row
    finally:
        subprocess.run(['docker', 'rm', '-f', name], check=True, stdout=subprocess.DEVNULL)


def compare():
    image = os.getenv('RIO_RUNNER_IMAGE', 'rio-runner:0.3.0')
    full = small = None
    if '--python' in sys.argv:
        full = ['python3', '-c', '''import json
line = open("pkg0299/sample29999.ts").readline()
print(json.loads(line.split(" = ")[1].strip().rstrip(";")))''']
        small = bounded_argv(full)
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        for version in ('head', 'base'):
            with (root / version).open('wb') as stream:
                archive(stream, version)
        trials = [trial(image, root, gib, small if gib == 6 else full) for gib in (12, 6, 6, 12)]
    for size in (4, 6):
        assert len({h for row in trials for n, _, h in row['batches'] if n == size}) == 1
    print('Normalized results match. No memory limit events.')
    for gib in (12, 6):
        group = [row for row in trials if row['gib'] == gib]
        extract = [ms for row in group for ms in row['extract']]
        searches, mixed = ([ms for row in group for n, ms, _ in row['batches'] if n == size]
                           for size in (4, 6))
        print(f'{gib} GiB medians in ms, extract {median(extract)}, '
              f'four searches {median(searches)}, four searches and two readers {median(mixed)}')


if __name__ == '__main__':
    if sys.argv[0] == '-':
        in_container(int(sys.argv[1]), json.loads(sys.argv[2]))
    else:
        compare()
