"""Run actual CLI subprocesses and assert stdout, stderr and exit codes."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

with tempfile.TemporaryDirectory() as tmp:
    target = Path(tmp)
    for flags in ([], ["--no-default-features"]):
        mode = "text-only" if flags else "json-feature"
        subprocess.run(["cargo", "build", "--locked", "--quiet", "--target-dir", tmp, *flags], check=True)
        exe = target / "debug" / ("coconsole-poc-output.exe" if os.name == "nt" else "coconsole-poc-output")

        def run(*args):
            p = subprocess.run([str(exe), *args], capture_output=True, text=True, timeout=10)
            triple = p.returncode, p.stdout, p.stderr
            print(mode, args, repr(triple))
            return triple

        assert run("unit") == (0, "", "")
        assert run("exit") == (23, "", "")
        assert run("string") == (0, "hello\nthere\n", "")
        assert run("count") == (0, "count: 3\n", "context\ncontinues\n")
        assert run("fail") == (1, "", "context\ncontinues\nhandler failed\n")
        assert run("bad") == (2, "", "invalid command\n")
        if flags:
            assert run("--json", "count") == (2, "", "JSON not compiled in\n")
            continue
        code, out, err = run("--json", "count")
        assert code == 0 and json.loads(out) == {"count": 3} and not err
        assert run("--json", "unit") == (0, "", "")
        assert run("--json", "exit") == (23, "", "")
        code, out, err = run("--json", "bad")
        assert code == 2 and not out and json.loads(err)["status"] == 2
        code, out, err = run("--json", "fail")
        assert code == 1 and not out and json.loads(err)["kind"] == "error"
        code, out, err = run("--json", "--lines", "fail")
        frames = [json.loads(line) for line in err.splitlines()]
        assert code == 1 and not out and [f["kind"] for f in frames] == ["diagnostic", "error"]
        code, out, err = run("--json", "--mixed", "fail")
        assert code == 1 and not out
        try:
            json.loads(err)
        except json.JSONDecodeError:
            pass
        else:
            raise AssertionError("mixed stderr unexpectedly parseable")
        with subprocess.Popen([str(exe), "--json", "write-fail"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as p:
            p.stdout.close()  # Large payload cannot fully fit before the pipe closes.
            p.stdout = None
            _, error = p.communicate(timeout=10)
            code = p.returncode
            print(mode, "closed pipe:", code, repr(error))
            assert code == 1 and json.loads(error)["message"] == "primary output failed"
