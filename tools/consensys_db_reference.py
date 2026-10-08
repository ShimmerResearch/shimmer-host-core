"""Writes a test reference for an SD data file from the database Consensys imports it into.

Consensys (ConsensysPRO) imports an SD data file into a SQLite database under
Shimmer_Workspace/Database/<trial>/<trial>.db, one Calibrated_SD_<mac> and one Uncalibrated_SD_<mac>
table, a row per record, every value a double as the Java decoder produced it. Each import appends
its rows; the File_System table says which rows came from which import, by its backup folder. A
whole recording is too large to commit as text, so this writes two files from it:

  <name>.consensys.csv  a sample of the rows, both tables side by side, every value exact
                        (Python's repr round-trips a double): the start, about 1,500 rows evenly
                        spread (every 32nd row or sparser), the rows around each timestamp wrap
                        and each gap the firmware left, and the end;
  <name>.consensys.fnv  an FNV-1a 64 hash of every block of 64 rows, so that the tests check
                        every value of every row while the sample keeps a failure readable.

The hash covers each row's values in the CSV's column order, each as its 8 little-endian IEEE
bytes. Columns that are null in every row (OFFSET, without SD sync) are left out.

    python tools/consensys_db_reference.py <db> <mac> <backup folder> <sd data file> <out dir>/<name>
"""

import sqlite3
import struct
import sys

SAMPLE_EVERY_AT_LEAST = 32
SAMPLE_ROWS = 1500
HASH_BLOCK = 64
FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3


def fnv1a(h, data):
    for b in data:
        h = ((h ^ b) * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF
    return h


def main(db, mac, backup_folder, sd_file, out):
    c = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    imports = c.execute(
        "select Id_Data_Start, Id_Data_End from File_System where Mac_Address = ? and Backup_Folder = ?",
        (mac, backup_folder),
    ).fetchall()
    assert len(imports) == 1, f"one file imported from {backup_folder}: {imports}"
    first_id, last_id = imports[0]
    cal_table, uncal_table = f"Calibrated_SD_{mac}", f"Uncalibrated_SD_{mac}"
    columns = [r[1] for r in c.execute(f'pragma table_info("{cal_table}")')][1:]
    columns = [
        col
        for col in columns
        if c.execute(
            f'select count(*) from "{cal_table}" where "{col}" is not null and Id between ? and ?',
            (first_id, last_id),
        ).fetchone()[0]
    ]
    select = ",".join(f'"{col}"' for col in columns)
    rows_of = f"where Id between {first_id} and {last_id} order by Id"
    cal = c.execute(f'select {select} from "{cal_table}" {rows_of}').fetchall()
    uncal = c.execute(f'select {select} from "{uncal_table}" {rows_of}').fetchall()
    assert len(cal) == len(uncal)
    rows = [[float(v) for v in a + b] for a, b in zip(cal, uncal)]

    # The rows around each wrap of the records' own 24-bit timestamps, and around each gap: a
    # step longer than the usual one, where the firmware dropped samples.
    clock = columns.index("Clock_3_LSB") + len(columns)  # its raw value
    wraps = [i for i in range(1, len(rows)) if rows[i][clock] < rows[i - 1][clock]]
    steps = [(rows[i][clock] - rows[i - 1][clock]) % (1 << 24) for i in range(1, len(rows))]
    usual = max(set(steps), key=steps.count)
    gaps = [i + 1 for i, step in enumerate(steps) if step != usual]
    every = max(SAMPLE_EVERY_AT_LEAST, len(rows) // SAMPLE_ROWS)
    sampled = set(range(0, min(300, len(rows))))
    sampled |= set(range(0, len(rows), every))
    for w in wraps:
        sampled |= set(range(max(0, w - 50), min(len(rows), w + 50)))
    for g in gaps:
        sampled |= set(range(max(0, g - 10), min(len(rows), g + 10)))
    sampled |= set(range(max(0, len(rows) - 100), len(rows)))

    header = [f"{col}|CAL" for col in columns] + [f"{col}|UNCAL" for col in columns]
    with open(out + ".consensys.csv", "w", newline="\n") as f:
        f.write("row," + ",".join(header) + "\n")
        for i in sorted(sampled):
            f.write(f"{i}," + ",".join(repr(v) for v in rows[i]) + "\n")
    with open(out + ".consensys.fnv", "w", newline="\n") as f:
        f.write(f"rows {len(rows)}, blocks of {HASH_BLOCK}, columns " + ",".join(header) + "\n")
        for start in range(0, len(rows), HASH_BLOCK):
            h = FNV_OFFSET
            for row in rows[start : start + HASH_BLOCK]:
                for v in row:
                    h = fnv1a(h, struct.pack("<d", v))
            f.write(f"{start},{h:016x}\n")
    with open(sd_file, "rb") as src, open(out + ".bin", "wb") as dst:
        dst.write(src.read())
    print(
        f"{len(rows)} rows, {len(columns)} columns, {len(sampled)} sampled (every {every}), "
        f"wraps at {wraps}, gaps at {gaps}"
    )


if __name__ == "__main__":
    main(*sys.argv[1:6])
