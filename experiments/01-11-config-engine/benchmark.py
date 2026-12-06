"""Compare optimized, stripped binaries with the exact same deterministic input."""
import pathlib
import shutil
import statistics
import subprocess
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent


def execute(binary, count):
    start = time.perf_counter_ns()
    stdout = subprocess.check_output([binary, str(count)], text=True)
    assert stdout.strip() == f"iterations={count}"
    return (time.perf_counter_ns() - start) / 1_000_000


def main():
    with tempfile.TemporaryDirectory(prefix="coco-config-bench-") as tmp:
        tmp = pathlib.Path(tmp)
        variants = {}
        for name, extra in [("lightweight", []), ("figment", ["--features", "with-figment"])]:
            target = tmp / (name + "-target")
            subprocess.run(
                ["cargo", "build", "--locked", "--release", "--target-dir", str(target), *extra],
                cwd=ROOT, check=True,
            )
            binary = shutil.copy2(target / "release" / "coconsole-poc-config-engine", tmp / name)
            subprocess.run(["strip", "--strip-all", binary], check=True)
            variants[name] = binary

        print("name stripped_B one_load_median_ms thirty_runs loop_2000_median_ms five_runs peak_rss_kib_max_of_five")
        for binary in variants.values():
            execute(binary, 1)
        cold = {name: [] for name in variants}
        warm = {name: [] for name in variants}
        for index in range(30):
            order = list(variants) if index % 2 == 0 else list(reversed(variants))
            for name in order:
                cold[name].append(execute(variants[name], 1))
                if index < 5:
                    warm[name].append(execute(variants[name], 2000))
        for name, binary in variants.items():
            rss = [
                int(subprocess.check_output([binary, "2000", "--rss"], text=True)
                    .splitlines()[-1].removeprefix("peak_kib="))
                for _ in range(5)
            ]
            print(f"{name} {pathlib.Path(binary).stat().st_size} {statistics.median(cold[name]):.3f} "
                  f"{statistics.median(warm[name]):.3f} {max(rss)}")


if __name__ == "__main__":
    main()
