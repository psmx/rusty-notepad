"""Independently audit raw row counts, task matrix values and published quantiles."""
import csv
import gzip
import math
import statistics
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
RESULT = HERE / 'results'


def read(path):
    opener = gzip.open if path.suffix == '.gz' else open
    with opener(path, 'rt', encoding='utf-8-sig', newline='') as stream:
        yield from csv.DictReader(stream)


def verify():
    matrix = {(r['case_id'], r['bytes']): r for r in read(HERE / 'matrix.csv')}
    series = defaultdict(list)
    digests = {}
    trials = set()
    for table in ('files', 'slices', 'edits'):
        seen = set()
        for r in read(RESULT / (table + '.csv.gz')):
            key = r['case'], r['bytes']
            case = matrix[key]
            trial = int(r['trial'])
            index = (*key, trial)
            if table == 'files':
                assert 0 <= trial < (1 if case['suite'] == 'stress' else 10)
                assert r['utf16'] == case['utf16_units'] and r['hits'] == case['matches']
                assert int(r['lines']) == int(case['crlf_count']) + 1
                assert digests.setdefault(key, r['sha256']) == r['sha256']
                trials.add(index)
                for metric in r:
                    if metric.endswith(('_ns', '_bytes')):
                        series[*key, 'engine', 'file', metric].append(int(r[metric]))
            elif table == 'slices':
                assert index in trials and 0 <= int(r['sample']) < 200
                index += (r['sample'],)
                series[*key, 'engine', 'viewport', 'slice_ns'].append(int(r['ns']))
            else:
                assert key[0] in ('mixed', 'single') and int(key[1]) in (100 << 20, 1 << 30)
                assert 0 <= trial < 4096
                assert r['store'] in ('rope', 'flat') and r['mode'] in ('local', 'random')
                assert r['op'] in ('insert', 'reverse_delete')
                index += (r['store'], r['mode'], r['op'])
                series[*key, *index[3:5], r['op'] + '_ns'].append(int(r['ns']))
            assert index not in seen
            seen.add(index)
        print(table, len(seen))
        assert len(seen) == {'files': 174, 'slices': 34800, 'edits': 131072}[table]
    assert len(digests) == len(matrix) == 21
    for row in read(RESULT / 'summary.csv'):
        group = tuple(row[k] for k in ('case', 'bytes', 'store', 'mode', 'metric'))
        values = sorted(series.pop(group))
        assert len(values) == int(row['n'])
        assert statistics.median(values) == float(row['median'])
        assert values[math.ceil(len(values) * 95 / 100) - 1] == int(row['p95'])
    assert not series
    print('Verified 21 cases, all samples and quantiles')


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Run without -O')
    verify()
