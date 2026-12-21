#!/bin/sh
# Offline SQLite witness, not an export or restore utility for real databases.
set -eu
[ "$#" -le 1 ] || exit 2
mode=${1-ok}
case "$mode" in
    ok|missing|schema|content|changed|corrupt|alias|occupied) ;;
    *) exit 2 ;;
esac
cd -P -- "$(dirname "$0")/.."
exec python3 -I -S -B -c '
import hashlib, json, pathlib, sqlite3, sys
ddl = [pathlib.Path("apps/telemetry", name + ".sql").read_text() for name in
       ("schema", "history", "audit", "audit-index", "retention-meta")]
mode = sys.argv[1]
clock = 1800000000
nodes = ("mac", "thinkpad-e480", "vps")
tables = ("machine_status", "machine_metrics", "agent_audit", "telemetry_meta")
def fresh():
    db = sqlite3.connect(":memory:")
    db.execute("PRAGMA temp_store=MEMORY")
    db.execute("PRAGMA page_size=4096")
    db.execute("PRAGMA auto_vacuum=NONE")
    db.execute("VACUUM")
    return db

def schema(db):
    return db.execute("SELECT type,name,tbl_name,sql FROM sqlite_schema ORDER BY type,name").fetchall()

def contents(db):
    # Fixed table names, all columns and rows; deterministic ordering, no public row output.
    return [sorted(db.execute("SELECT * FROM " + name).fetchall(), key=repr) for name in tables]

def isolated_empty(db):
    return db.execute("PRAGMA database_list").fetchall() == [(0, "main", "")] and not schema(db)

def drill():
    src, copy, dst = fresh(), fresh(), fresh()
    flags = dict.fromkeys(("empty_target", "artifact", "integrity", "schema", "content", "query"))
    receipt = dict(version=1, source="synthetic_sqlite_v2", scope="infrastructure/telemetry",
                   observed_at=clock, backup_at=clock-50, start=clock-30, end=clock-25,
                   intake=None, recovered=None, image_bytes=None,
                   simulated_free_bytes=1048576, sqlite_error=False, checks=flags)
    try:
        for sql in ddl:
            src.executescript(sql)
        for i, node in enumerate(nodes):
            if mode == "missing" and i == 1:
                continue
            t = clock - 90 + i
            payload = json.dumps(dict(node=node, observed=t))
            src.execute("INSERT INTO machine_status VALUES(?,?,?)", (node, t, payload))
            for when in (t-300, t):
                src.execute("INSERT INTO machine_metrics(node,observed,cpu_bp) VALUES(?,?,?)",
                            (node, when, 102+i))
            trace = "%032x" % i
            src.execute("INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)",
                        (node, trace, t, json.dumps(dict(node=node, trace=trace))))
        src.execute("INSERT INTO telemetry_meta VALUES(?,?)", ("last_prune", clock-300))
        src.commit()
        sql = """SELECT s.node,s.observed,max(m.observed),count(m.observed),max(m.cpu_bp),
                 (SELECT count(*) FROM agent_audit a WHERE a.node=s.node)
                 FROM machine_status s JOIN machine_metrics m USING(node)
                 GROUP BY s.node,s.observed ORDER BY s.node"""
        def watermark(rows):
            return min(min(r[1], r[2]) for r in rows) if tuple(r[0] for r in rows) == nodes else None
        expected = [(n, clock-90+i, clock-90+i, 2, 102+i, 1) for i,n in enumerate(nodes)]
        receipt["intake"] = watermark(src.execute(sql).fetchall())
        orig_schema, orig_content = schema(src), contents(src)
        if not isolated_empty(copy):
            return receipt
        src.backup(copy)
        src.close()
        if mode == "occupied":
            dst.execute("CREATE TABLE sentinel(x)")
        elif mode == "alias":
            dst.close()
            dst = copy
        flags["empty_target"] = dst is not copy and isolated_empty(dst)
        if not flags["empty_target"]:
            return receipt
        if mode == "content":
            copy.execute("UPDATE machine_metrics SET cpu_bp=101 WHERE cpu_bp=102")
        if mode == "schema":
            copy.execute("DROP INDEX audit_by_node_time")
        copy.commit()
        image = copy.serialize()
        copy.close()
        if mode == "corrupt":
            image = b"not-a-database!!" + image[16:]
        expected_digest = hashlib.sha256(image).digest()
        receipt["image_bytes"] = len(image)
        if mode == "changed":
            image = image[:-1] + bytes([image[-1] ^ 1])
        flags["artifact"] = hashlib.sha256(image).digest() == expected_digest
        if not flags["artifact"]:
            return receipt
        dst.deserialize(image)
        dst.execute("PRAGMA query_only=ON")
        flags["integrity"] = (dst.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
                              and not dst.execute("PRAGMA foreign_key_check").fetchall())
        objects = {(kind, name) for kind, name, _, _ in schema(dst)
                   if not name.startswith("sqlite_")}
        wanted = {("table", t) for t in tables} | {("index", "audit_by_node_time")}
        flags["schema"] = schema(dst) == orig_schema and objects == wanted
        flags["content"] = contents(dst) == orig_content
        restored = dst.execute(sql).fetchall()
        flags["query"] = restored == expected
        receipt["recovered"] = watermark(restored)
    except sqlite3.Error:
        receipt["sqlite_error"] = True  # No raw messages, identifiers or rows leave the harness.
    finally:
        for db in (src, copy, dst):
            db.close()
    return receipt

print(json.dumps(drill(), separators=(",", ":")))
' "$mode"
