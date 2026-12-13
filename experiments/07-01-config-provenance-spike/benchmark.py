"""Median benchmark over real fixture files, method adapted from 01-11.

Builds per-engine stripped release binaries, generates deterministic
layer files at a stated size, then reports per variant: stripped size,
one-load median including process launch (30 runs, alternating order),
loop median (500 loads per run, 5 runs), and peak RSS (max of 5).
"""

import os
import pathlib
import shutil
import statistics
import subprocess
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent
LOOP = 500


def generate_fixtures(directory):
    defaults = ["tags=['t0','t1','t2','t3','t4','t5','t6','t7']\n"]
    defaults.append(
        "[server]\nhost='127.0.0.1'\nport=8000\nworkers=1\ntoken='fixture'\n"
    )
    defaults.append("[limits]\nrate=10\nburst=20\n")
    defaults.append("[features]\n")
    defaults += [f"feat_{i:03d} = true\n" for i in range(400)]
    defaults.append("[ranges]\n")
    defaults += [f"r{i:03d} = {i}\n" for i in range(200)]
    for i in range(400):
        defaults.append(f"[[items]]\nname='item-{i}'\nweight={i % 7 + 1}\n")
    for i in range(200):
        defaults.append(f"[[endpoints]]\nurl='http://bench-{i}.example'\nport={9000 + i}\n")
    files = {
        "defaults.toml": "".join(defaults),
        "user.toml": "tags=['user']\n[server]\nhost='user.example'\nworkers=2\n",
        "project.toml": (
            "tags=['project']\n[server]\nport=8100\nworkers=4\n"
            "[limits]\nburst=99\n[[items]]\nname='only'\nweight=3\n"
        ),
        "environment.toml": "[server]\nhost='env.example'\ntoken='env-secret'\n",
        "overrides.toml": "[server]\nport=9000\n",
    }
    for name, content in files.items():
        (directory / name).write_text(content)
    return {name: len(content) for name, content in files.items()}


def execute(binary, mode, count, env):
    start = time.perf_counter_ns()
    stdout = subprocess.check_output(
        [binary, mode, str(count)], text=True, env=env
    )
    assert stdout.strip() == f"iterations={count}"
    return (time.perf_counter_ns() - start) / 1_000_000


def main():
    with tempfile.TemporaryDirectory(prefix="coco-0701-bench-") as tmp:
        tmp = pathlib.Path(tmp)
        fixtures = tmp / "fixtures"
        fixtures.mkdir()
        sizes = generate_fixtures(fixtures)
        print(f"fixture_bytes={sizes}")
        env = {**os.environ, "COCO_BENCH_DIR": str(fixtures)}

        binaries = {}
        for name, extra in [
            ("lightweight", ["--features", "bench-lightweight"]),
            ("config", ["--features", "bench-config"]),
        ]:
            target = tmp / (name + "-target")
            subprocess.run(
                ["cargo", "build", "--locked", "--release",
                 "--bin", "bench", "--target-dir", str(target), *extra],
                cwd=ROOT, check=True,
            )
            binary = shutil.copy2(target / "release" / "bench", tmp / name)
            subprocess.run(["strip", "--strip-all", binary], check=True)
            binaries[name] = binary

        variants = [
            ("lightweight", binaries["lightweight"], "lightweight"),
            ("config-stamped", binaries["config"], "config-stamped"),
            ("config-builtin", binaries["config"], "config-builtin"),
        ]
        print("name stripped_B one_load_median_ms loop_median_ms peak_rss_kib_max_of_five")
        for _, binary, mode in variants:
            execute(binary, mode, 1, env)
        cold = {name: [] for name, _, _ in variants}
        warm = {name: [] for name, _, _ in variants}
        for index in range(30):
            order = variants if index % 2 == 0 else list(reversed(variants))
            for name, binary, mode in order:
                cold[name].append(execute(binary, mode, 1, env))
                if index < 5:
                    warm[name].append(execute(binary, mode, LOOP, env))
        for name, binary, mode in variants:
            rss = [
                int(subprocess.check_output(
                    [binary, mode, str(LOOP), "--rss"], text=True, env=env
                ).splitlines()[-1].removeprefix("peak_kib="))
                for _ in range(5)
            ]
            print(f"{name} {pathlib.Path(binary).stat().st_size} "
                  f"{statistics.median(cold[name]):.3f} "
                  f"{statistics.median(warm[name]):.3f} {max(rss)}")


if __name__ == "__main__":
    main()
