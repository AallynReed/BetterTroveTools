"""Writes the open source licenses the Android app shows in About.

Run it after changing a dependency of btt-core or the app, from anywhere:
    python android-native/licenses.py <file with Gradle's releaseRuntimeClasspath>
where the file comes from
    gradlew -p android-native :app:dependencies --configuration releaseRuntimeClasspath
"""
import json
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "app/src/main/assets/licenses.json"
APACHE = ("androidx.", "org.jetbrains", "com.google.guava", "org.jspecify")


def crates():
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "aarch64-linux-android"]
    data = json.loads(subprocess.run(command, cwd=HERE.parent, check=True, capture_output=True).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] == "btt-android"]
    seen = set()
    while todo:
        at = todo.pop()
        if at in seen:
            continue
        seen.add(at)
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return [packages[i] for i in seen if packages[i]["source"]]


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    named = [folder / package["license_file"]] if package["license_file"] else []
    found = named + sorted(p for p in folder.iterdir() if p.is_file() and re.match(r"(?i)(un)?licen[cs]e|copying|notice|copyright", p.name))
    return ["\n".join(line.rstrip() for line in p.read_text("utf-8").strip().splitlines()) for p in dict.fromkeys(p.resolve() for p in found)]


def libraries(listing):
    found = {}
    for line in listing.splitlines():
        match = re.match(r"^[| +\\-]+([\w.-]+):([\w.-]+)(?::([\w.-]+))?(?: -> (?:[\w.-]+:[\w.-]+:)?([\w.-]+))?", line)
        if match and "(c)" not in line:
            group, name, asked, used = match.groups()
            if not group.startswith(APACHE):
                sys.exit(f"{group}:{name}: look up its license and add it")
            found.setdefault(group, set()).add(used or asked)
    return found


def main():
    shared, items, missing = [], [], []

    def number(text):
        if text not in shared:
            shared.append(text)
        return shared.index(text)

    apache = None
    for p in sorted(crates(), key=lambda p: (p["name"], p["version"])):
        own = texts(p)
        if not own:
            missing.append((len(items), p))
        if apache is None:
            apache = next((t for t in own if "Apache License" in t and "APPENDIX" in t), None)
        items.append({"name": p["name"], "version": p["version"], "license": p["license"] or "", "url": p["repository"] or "", "texts": [number(t) for t in own]})
    for at, p in missing:
        if "Apache-2.0" in p["license"]:
            items[at]["texts"] = [number(apache)]
        else:
            print("no license text:", p["name"], p["version"], p["license"], p["repository"])
    for group, versions in sorted(libraries(pathlib.Path(sys.argv[1]).read_text("utf-8")).items()):
        items.append({"name": group, "version": ", ".join(sorted(versions)), "license": "Apache-2.0", "url": "", "texts": [number(apache)]})
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_bytes(json.dumps({"items": items, "texts": shared}, ensure_ascii=False, separators=(",", ":")).encode())
    print(len(items), "items,", len(shared), "texts,", OUT.stat().st_size, "bytes")


main()
