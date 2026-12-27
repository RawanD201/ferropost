#!/usr/bin/env python3
"""Writes crates/api/src/docs/openapi.json from the routes' source.

    python3 core-rs/api-docs.py           write it
    python3 core-rs/api-docs.py --check   fail if it is out of date, if no API
                                          test calls a route, if nobody is known
                                          to use one, or if the console calls
                                          one that is not there (CI)

Reads every `.route("/api/...", method(handler))`, the handler's doc comment
and the struct it takes as query (`ApiQuery`, `Query`) or body (`ApiBody`,
`Input`), whose fields give the parameters.
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent
OUT = ROOT / "crates/api/src/docs/openapi.json"
ROUTES = ROOT.parent / "docs/core/ROUTES.md"
CONSOLE = [ROOT.parent / "core/frontend/src", ROOT.parent / "core/public"]
CRATES = ["audience", "campaigns", "mailserver", "askai", "api"]
# Routes that take no login (crates/api/src/routes/mod.rs): file, function.
PUBLIC = {("tracking", "routes"), ("subscriptions", "routes"), ("subscription_form", "routes")}
API_KEY = {("send_api_calls", "public_routes")}

HELPERS = {
    "opt_i64": {"type": "integer"}, "opt_bool": {"type": "boolean"},
    "opt_string": {"type": "string"}, "opt_text": {"type": "string"},
    "i64_list": {"type": "array", "items": {"type": "integer"}},
    "some_i64_list": {"type": "array", "items": {"type": "integer"}},
}


def balanced(text, start):
    """The text inside the bracket at `start`."""
    pairs = {"(": ")", "{": "}"}
    close, depth, quoted, i = pairs[text[start]], 0, False, start
    while i < len(text):
        c = text[i]
        if quoted:
            if c == "\\":
                i += 1
            elif c == '"':
                quoted = False
        elif c == '"':
            quoted = True
        elif c == text[start]:
            depth += 1
        elif c == close:
            depth -= 1
            if depth == 0:
                return text[start + 1:i]
        i += 1
    raise ValueError("unbalanced: " + text[start:start + 60])


def doc_before(text, pos):
    lines = []
    for line in reversed(text[:pos].rstrip().split("\n")):
        line = line.strip()
        if line.startswith("///"):
            lines.insert(0, line[3:].strip())
        elif not line.startswith("#["):
            break
    return " ".join(lines).strip()


def structs(text):
    found = {}
    for m in re.finditer(r"^(?:pub(?:\(\w+\))? )?struct (\w+)(?:<[^>]*>)? \{", text, re.M):
        head = text[:m.start()].rstrip().split("\n")
        attrs = []
        while head and head[-1].strip().startswith(("#[", "///")):
            attrs.append(head.pop())
        rename_all = re.search(r'rename_all = "(\w+)"', "\n".join(attrs))
        found[m[1]] = (balanced(text, m.end() - 1), rename_all and rename_all[1])
    return found


def schema(rust, known, seen):
    rust = rust.strip()
    m = re.fullmatch(r"(?:Option|Box)<(.+)>", rust)
    if m:
        return schema(m[1], known, seen)
    m = re.fullmatch(r"Vec<(.+)>", rust)
    if m:
        return {"type": "array", "items": schema(m[1], known, seen)}
    if rust in ("String", "&str"):
        return {"type": "string"}
    if rust == "bool":
        return {"type": "boolean"}
    if re.fullmatch(r"[iu](8|16|32|64|size)|usize|isize", rust):
        return {"type": "integer"}
    if rust in ("f32", "f64"):
        return {"type": "number"}
    if "Map<" in rust:
        return {"type": "object"}
    name = rust.split("::")[-1]
    if name in known and name not in seen:
        return {"type": "object", "properties": properties(name, known, seen | {name})}
    return {}


def properties(name, known, seen):
    body, rename_all = known[name]
    out, attrs, docs = {}, "", []
    # One attribute or field per line, after joining what rustfmt split.
    body = re.sub(r"#\[([^\]]*)\]", lambda m: "#[" + " ".join(m[1].split()) + "]", body)
    for line in body.split("\n"):
        line = line.strip()
        if line.startswith("///"):
            docs.append(line[3:].strip())
        elif line.startswith("#["):
            attrs += line
        else:
            m = re.match(r"(?:pub(?:\(\w+\))? )?(?:r#)?(\w+): (.+?),?$", line)
            if not m:
                continue
            field, rust = m[1], m[2]
            if "flatten" in attrs:
                inner = schema(rust, known, seen)
                out.update(inner.get("properties", {}))
            elif not re.search(r"\bskip(_deserializing)?\b", attrs):
                rename = re.search(r'\brename = "([^"]+)"', attrs)
                if rename:
                    field = rename[1]
                elif rename_all == "camelCase":
                    field = re.sub(r"_(\w)", lambda x: x[1].upper(), field)
                helper = re.search(r'deserialize_with = "(?:\w+::)*(\w+)"', attrs)
                value = dict(HELPERS.get(helper[1], {}) if helper and helper[1] in HELPERS
                             else schema(rust, known, seen))
                if docs:
                    value["description"] = " ".join(docs)
                out[field] = value
            attrs, docs = "", []
    return out


def generate():
    files = {}
    everywhere = {}
    for crate in CRATES + ["app", "domain", "store"]:
        for path in sorted((ROOT / "crates" / crate / "src").rglob("*.rs")):
            text = path.read_text().split("#[cfg(test)]\nmod tests")[0]
            files[path] = text
            for name, body in structs(text).items():
                everywhere.setdefault(name, body)
    paths, problems = {}, []
    for path, text in files.items():
        if "/routes/" not in str(path):
            continue
        known = {**everywhere, **structs(text)}
        stem = path.stem if path.stem != "mod" else path.parent.name
        for m in re.finditer(r"\.route\(", text):
            args = balanced(text, m.end() - 1)
            url = re.match(r'\s*"([^"]+)"\s*,', args)
            looped = re.match(r'\s*&format!\("([^"{]+)\{path\}"\)', args)
            if url:
                routes = [(url[1], args[url.end():])]
            elif looped:
                # `for (path, handler) in [("name", post(handler)), ...]`
                before = text[text.rindex(" in [", 0, m.start()):m.start()]
                routes = [(looped[1] + name, rest) for name, rest in
                          re.findall(r'\("(\w+)", (\w+\(\w+\))\)', before)]
            else:
                problems.append(f"{path.name}: cannot read the route {args[:60]!r}")
                continue
            router = re.findall(r"fn (\w+)\(", text[:m.start()])[-1]
            public = router == "public_routes" or (stem, router) in PUBLIC
            key = (stem, router) in API_KEY
            for url, rest in routes:
                if not url.startswith("/api/"):
                    continue
                for method, handler in re.findall(r"\b(get|post|put|delete|patch)\(\s*((?:\w+::)*\w+)", rest):
                    entry = operation(text, handler, method, known)
                    if entry is None:
                        problems.append(f"{path.name}: handler {handler} of {url} not found")
                        continue
                    entry["tags"] = [url.split("/")[2]]
                    entry["security"] = [{"apiKey": []}] if key else [] if public else [{"token": []}]
                    names = re.findall(r"\{\*?(\w+)\}", url)
                    if names:
                        entry["parameters"] = [{"name": n, "in": "path", "required": True,
                                                "schema": {"type": "string"}} for n in names] \
                            + entry.get("parameters", [])
                    paths.setdefault(url, {})[method] = entry
    if problems:
        sys.exit("\n".join(problems))
    return {
        "openapi": "3.1.0",
        "info": {
            "title": "Ferropost API", "version": "1",
            "description": "Every answer is {success, code, msg, data} with HTTP status 200; "
                           "code is 0 on success, else 400, 401, 403, 404, 409, 412 or 500.",
        },
        "components": {"securitySchemes": {
            "token": {"type": "http", "scheme": "bearer",
                      "description": "A login's token, or the API token from Settings."},
            "apiKey": {"type": "apiKey", "in": "header", "name": "X-API-Key",
                       "description": "The key of a send API."},
        }},
        "paths": dict(sorted(paths.items())),
    }


def operation(text, handler, method, known):
    m = re.search(r"async fn " + handler.split("::")[-1] + r"\(", text)
    if not m:
        return None
    line = text.rfind("\n", 0, m.start()) + 1
    params = balanced(text, m.end() - 1)
    name = handler.split("::")[-1]
    entry = {"summary": name.replace("_", " ").capitalize()}
    docs = doc_before(text, line)
    if docs:
        entry["description"] = docs
    for kind, rust in re.findall(r"\b(ApiQuery|Query|ApiBody|Input|Json|Form)<([\w:]+(?:<[^\n]*>)?)>", params):
        value = schema(rust, known, set())
        if kind in ("ApiQuery", "Query") or (kind == "Input" and method == "get"):
            entry["parameters"] = []
            for field, of in value.get("properties", {}).items():
                of = dict(of)
                param = {"name": field, "in": "query"}
                if "description" in of:
                    param["description"] = of.pop("description")
                entry["parameters"].append({**param, "schema": of})
        else:
            entry["requestBody"] = {"content": {"application/json": {"schema": value or {"type": "object"}}}}
    if "Multipart" in params:
        entry["requestBody"] = {"content": {"multipart/form-data": {"schema": {"type": "object"}}}}
    entry["responses"] = {"200": {"description": "The envelope"}}
    return entry


def named(url, sources, joined, quotes):
    """Whether a source names the route: in full, or its folder with `joined`
    and `name` in quotes where a helper puts the address together."""
    # What comes before `{token}` and the like
    fixed = url.split("{")[0]
    full = re.compile(re.escape(fixed) + (r"" if fixed != url else r"(?![\w/-])"))
    folder, _, name = fixed.rpartition("/")
    return any(full.search(text) or name and folder + joined in text and any(q + name in text for q in quotes)
               for text in sources)


def untested(urls):
    tests = [path.read_text() for path in (ROOT / "crates/api/tests").glob("*.rs")]
    return [url for url in urls if not named(url, tests, "/{", '"')]


def console():
    """The console's source and that of the public pages, one text per file."""
    return [path.read_text() for folder in CONSOLE for path in folder.rglob("*")
            if path.suffix in (".ts", ".vue", ".js", ".html") and ".test." not in path.name]


def not_served(urls):
    """The addresses the console calls though no route answers them."""
    called = set()
    for text in console():
        called |= set(re.findall(r"\binstance\s*\.(?:get|post)\(\s*['\"`](/[^'\"`$?]+)['\"`?]", text))
        # A helper that puts them together: post(`/askai/supplier/${path}`)
        for folder in re.findall(r"\binstance\s*\.(?:get|post)\(\s*`(/[\w/]+/)\$\{path\}`", text):
            called |= {folder + name for name in re.findall(r"(?<![.\w])(?:get|post)\(\s*'(\w+)'", text)}
    return sorted("/api" + path for path in called if "/api" + path not in urls)


def without_user(urls):
    """The routes the console does not call and ROUTES.md does not explain,
    and those it explains though the console calls them or they are gone."""
    sources = console()
    foreign = {url for url in urls if not named(url.removeprefix("/api"), sources, "/${", "'\"")}
    listed = set(re.findall(r"`(/api/[^`]+)`", ROUTES.read_text().split("## Routes the console does not call")[1]))
    return sorted(foreign - listed), sorted(listed - foreign)


if __name__ == "__main__":
    docs = generate()
    text = json.dumps(docs, indent=1, ensure_ascii=False) + "\n"
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text() != text:
            sys.exit("openapi.json is out of date: run python3 core-rs/api-docs.py")
        missing = untested(docs["paths"])
        if missing:
            sys.exit("no test in crates/api/tests calls:\n  " + "\n  ".join(missing))
        gone = not_served(docs["paths"])
        if gone:
            sys.exit("the console calls these, and no route answers:\n  " + "\n  ".join(gone))
        unknown, wrong = without_user(docs["paths"])
        if unknown:
            sys.exit("the console does not call these, and docs/core/ROUTES.md does not say who does:\n  "
                     + "\n  ".join(unknown))
        if wrong:
            sys.exit("docs/core/ROUTES.md says the console does not call these, but it does or they are gone:\n  "
                     + "\n  ".join(wrong))
    else:
        OUT.parent.mkdir(parents=True, exist_ok=True)
        OUT.write_text(text)
