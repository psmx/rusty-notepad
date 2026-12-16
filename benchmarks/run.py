"""Phase 0 synthetic-only Windows engine runs. Execute with py -X utf8 benchmarks/run.py."""
import csv
import gzip
import hashlib
import io
import math
import os
import statistics
import subprocess
import uuid
from collections import defaultdict
from contextlib import ExitStack
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BIN = ROOT / 'proto_editor/target/release'
WORK = Path(os.environ['TEMP']) / 'neon-notepad-bench-work'
RESULT = ROOT / 'results'


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest().upper()


def rows(name):
    with (ROOT / name).open(encoding='utf-8-sig', newline='') as stream:
        return list(csv.DictReader(stream))


def run():
    WORK.mkdir(exist_ok=True)
    RESULT.mkdir(exist_ok=True)
    seeds = {r['case_id']: r for r in rows('fixtures.csv')}
    stats = defaultdict(list)
    with ExitStack() as stack:
        def writer(name, header):
            stream = stack.enter_context(gzip.open(RESULT / name, 'wt', newline='', encoding='utf-8'))
            output = csv.writer(stream)
            output.writerow(header.split(','))
            return output

        metrics = 'preview_ns,read_ns,search_ns,write_sync_ns,index_ns,before_bytes,indexed_private_bytes'
        files = writer('files.csv.gz', 'case,bytes,trial,' + metrics + ',utf16,hits,lines,sha256')
        views = writer('slices.csv.gz', 'case,bytes,trial,sample,ns')
        edits = writer('edits.csv.gz', 'case,store,bytes,mode,op,trial,ns')
        for row in rows('matrix.csv'):
            case = row['case_id']
            size = int(row['bytes'])
            print(case, size, flush=True)
            seed = ROOT / 'fixtures' / (case + '.txt')
            if size and sha(seed) != seeds[case]['sha256']:
                raise ValueError(seed)
            block = seed.read_bytes()[:256]
            chunk = block * 4096
            tmp = WORK / uuid.uuid4().hex
            tmp.mkdir()
            try:
                source = Path(tmp) / 'input.txt'
                target = Path(tmp) / 'save.txt'
                with source.open('xb') as f:
                    for pos in range(0, size, 1 << 20):
                        f.write(chunk[:size-pos])
                if source.stat().st_size != size:
                    raise ValueError(size)
                digest = sha(source)
                if case in ('mixed', 'single') and size >= 100 << 20:
                    data = subprocess.check_output([BIN / 'compare.exe', source], text=True)
                    for item in csv.DictReader(io.StringIO(data)):
                        edits.writerow([case, *item.values()])
                        stats[case, size, item['store'], item['mode'], item['op'] + '_ns'].append(int(item['ns']))
                for trial in range(1 if row['suite'] == 'stress' else 10):
                    data = subprocess.check_output([BIN / 'measure.exe', source, target, row['needle']], text=True)
                    first, *samples = data.splitlines()
                    values = list(map(int, first.split(',')))
                    expected = [int(row['utf16_units']), int(row['matches']), 1 + int(row['crlf_count'])]
                    if values[-3:] != expected or len(samples) != 200 or sha(target) != digest:
                        raise ValueError((row, values))
                    target.unlink()
                    files.writerow([case, size, trial, *values, digest])
                    for metric, value in zip(metrics.split(','), values):
                        stats[case, size, 'engine', 'file', metric].append(value)
                    for i, sample in enumerate(samples):
                        views.writerow([case, size, trial, i, sample])
                        stats[case, size, 'engine', 'viewport', 'slice_ns'].append(int(sample))
            finally:
                source.unlink(missing_ok=True)
                target.unlink(missing_ok=True)
                tmp.rmdir()
    with (RESULT / 'summary.csv').open('w', newline='') as stream:
        output = csv.writer(stream)
        output.writerow(['case', 'bytes', 'store', 'mode', 'metric', 'n', 'median', 'p95'])
        for key, series in stats.items():
            series.sort()
            output.writerow([*key, len(series), statistics.median(series), series[math.ceil(.95*len(series))-1]])


if __name__ == '__main__':
    run()
