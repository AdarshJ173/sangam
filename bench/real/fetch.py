#!/usr/bin/env python3
"""Fetches the real inputs into bench/data/real and checks them. About 5 GB of downloads and disk.

    python3 bench/real/fetch.py [covid weblog crates linux]

The data isn't in this repository. Sources, versions and licences are in bench/real/README.md.
"""
import hashlib, os, subprocess, sys, urllib.request

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "data", "real")
FILES = {
    "covid": ("covid.csv", "https://raw.githubusercontent.com/owid/covid-19-data/dc00e7296b17ab5548092c9e388b6fac6751f095/public/data/owid-covid-data.csv",
              "8473d0f0fdf962e1ffbd5b85b18726fc96a49bab109e271186c339725a12b10c"),
    "weblog": ("weblog.log", "https://raw.githubusercontent.com/elastic/examples/6d86454ebb7a850bcd7e80abe86fe683370018a6/Common%20Data%20Formats/apache_logs/apache_logs",
               "f15c31e905f86c7b4b6ab44aee74d0a2086dce89f010187d983edea7ef0364ef"),
}
CRATES = ("https://github.com/rust-lang/crates.io-index", "e53b016d028a12916d44c61a243dfae033e1c6f9", "be8d72f5e4590feaef378d37117e05eb7254a3b68841df65f451f17e5b443628")
LINUX = ("https://github.com/torvalds/linux", "a79543c10b2022bbe6bc557a4c2f945f3b959e9e")


def git(d, *a, **k):
    return subprocess.run(["git", "-C", d, *a], check=True, **k)


def clone(d, url, commit):
    if not os.path.exists(f"{d}/.git"):
        os.makedirs(d, exist_ok=True)
        git(d, "init", "-q")
        git(d, "remote", "add", "origin", url)
    if subprocess.run(["git", "-C", d, "cat-file", "-e", commit], stderr=subprocess.DEVNULL).returncode:
        git(d, "fetch", "-q", "--depth", "1", "origin", commit)


def check(path, want):
    h = hashlib.file_digest(open(path, "rb"), "sha256").hexdigest()
    if h != want:
        sys.exit(f"{path} has checksum {h}, expected {want}")
    print("ok", os.path.basename(path), os.path.getsize(path) // 1000000, "MB")


def crates(path):
    """Every eighth crate of the index, with all its versions, in path order: one JSON object per line."""
    url, commit, want = CRATES
    if not os.path.exists(path):
        d = f"{OUT}/crates.io-index"
        clone(d, url, commit)
        ls = git(d, "ls-tree", "-r", commit, stdout=subprocess.PIPE).stdout.decode().splitlines()
        ids = [l.split()[2] for l in ls if "/" in l.split("\t")[1] and not l.split("\t")[1].startswith(".")]
        p = subprocess.Popen(["git", "-C", d, "cat-file", "--batch=%(objectsize)", "--buffer"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        import threading
        threading.Thread(target=lambda: (p.stdin.write("\n".join(ids[::8]).encode() + b"\n"), p.stdin.close())).start()
        with open(path + ".part", "wb") as o:
            while h := p.stdout.readline():
                b = p.stdout.read(int(h))
                p.stdout.read(1)
                o.write(b if b.endswith(b"\n") else b + b"\n")
        os.rename(path + ".part", path)
    check(path, want)


def main():
    os.makedirs(OUT, exist_ok=True)
    for n in sys.argv[1:] or ["covid", "weblog", "crates", "linux"]:
        if n in FILES:
            name, url, want = FILES[n]
            if not os.path.exists(f"{OUT}/{name}"):
                urllib.request.urlretrieve(url, f"{OUT}/{name}")
            check(f"{OUT}/{name}", want)
        elif n == "crates":
            crates(f"{OUT}/crates.jsonl")
        elif n == "linux":
            clone(f"{OUT}/linux", *LINUX)
            git(f"{OUT}/linux", "checkout", "-q", "--detach", LINUX[1])
            print("ok linux", LINUX[1][:12])
        else:
            sys.exit(f"there is no input called {n}")


main()
