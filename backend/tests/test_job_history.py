"""Job history: only the most recent records are read at start; an older one is still found when asked for."""
import json
import os
import time

from firevoice.jobs import Job, JobManager


def _write(root, jid, when):
    d = root / jid
    d.mkdir(parents=True)
    j = Job(id=jid, kind="tts", title=jid, payload={}, status="done", created=when, finished=when)
    f = d / "job.json"
    f.write_text(json.dumps(j.view()), encoding="utf-8")
    os.utime(f, (when, when))


def test_recent_jobs_loaded_older_found_on_demand(tmp_path, monkeypatch):
    monkeypatch.setattr(JobManager, "KEEP_LOADED", 3)
    now = time.time()
    for i in range(5):
        _write(tmp_path, f"job{i}", now - 100 + i)          # job0 oldest, job4 newest
    m = JobManager(service=None, root=tmp_path, concurrency=1)
    try:
        assert set(m.jobs) == {"job2", "job3", "job4"}
        assert m.get("job0")["status"] == "done"            # read from disk when asked for
        assert "job0" in m.jobs
        for bad in ("../job1", "nope"):
            try:
                m.get(bad)
                raise AssertionError(f"{bad} should be unknown")
            except Exception as e:
                assert getattr(e, "code", "") == "not_found", e
    finally:
        m.close()
