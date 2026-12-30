import csv, re
from pathlib import Path
rows=list(csv.DictReader(Path("docs/build/status.tsv").open(), delimiter="\t"))
ids=[r["id"] for r in rows]; assert len(ids)==len(set(ids)), "duplicate ids"
assert set(ids)==set(re.findall(r"^\| ([A-Z]\d\d) \|", Path("docs/build/work.md").read_text(), re.M)), "work.md/status mismatch"
deps={r["id"]: set(r["prerequisites"].split(",")) - {"-"} for r in rows}
assert all(d <= set(ids) for d in deps.values()), "unknown prerequisite"
seen=set()
while len(seen)<len(ids):
    nxt=seen|{k for k,v in deps.items() if v<=seen}; assert nxt!=seen, "cycle"; seen=nxt
for r in rows:
    assert r["status"] in {"ready","queued","doing","done","blocked"}, r
    if r["status"]=="done": assert r["evidence"] not in ("","-"), f"{r['id']} done without evidence"
print(f"build registry ok: {len(rows)} packets")
