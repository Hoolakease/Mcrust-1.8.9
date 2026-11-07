"""Extract original model constructors into data. Development-only Java tooling.

The game runtime is Rust. No source render/AI code is executed here: a tiny
ModelRenderer recorder records the original constructors' boxes, pivots and UVs.
"""
import pathlib
import re
import subprocess
import json

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "reference/GradleMCPBase-main/src/main/java/net/minecraft/client/model"
WORK = ROOT / ".tools/model-extractor"
WORK.mkdir(exist_ok=True)


def matching(text, start):
    depth = 1
    quoted = False
    escaped = False
    for i in range(start + 1, len(text)):
        ch = text[i]
        if quoted:
            if escaped:
                escaped = False
            elif ch == "\\":
                escaped = True
            elif ch == '"':
                quoted = False
        elif ch == '"':
            quoted = True
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return i
    raise ValueError("unbalanced Java")


names = []
for path in SOURCE.glob("Model*.java"):
    name = path.stem
    if name in {"ModelBase", "ModelRenderer", "ModelBox"}:
        continue
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", path.read_text(), flags=re.S)
    header = re.search(r"public (?:abstract )?class \w+[^\{]*", text)
    if not header:
        continue
    body = text[text.index("{", header.start()) + 1 : text.rfind("}")]
    kept = []
    cursor = 0
    while cursor < len(body):
        brace = body.find("{", cursor)
        semi = body.find(";", cursor)
        if semi < 0 and brace < 0:
            break
        if semi >= 0 and (brace < 0 or semi < brace):
            kept.append(body[cursor : semi + 1])
            cursor = semi + 1
            continue
        end = matching(body, brace)
        signature = body[cursor:brace]
        if re.search(r"\b" + name + r"\s*\(", signature) or any(s in signature for s in ["setBoxRotation(","setRotationOffset("]):
            kept.append(body[cursor : end + 1])
        elif "=" in signature:
            # Array and object field initializers.
            end = body.index(";", end)
            kept.append(body[cursor : end + 1])
        cursor = end + 1
    output = "import java.util.*;\n" + header.group() + "{\n" + "\n".join(kept) + "\n}"
    (WORK / path.name).write_text(output)
    names.append(name)

(WORK / "ModelBase.java").write_text((ROOT / "scripts/model-extractor/ModelBase.java").read_text())
(WORK / "ModelRenderer.java").write_text((ROOT / "scripts/model-extractor/ModelRenderer.java").read_text())
(WORK / "Extract.java").write_text((ROOT / "scripts/model-extractor/Extract.java").read_text())
subprocess.run(["javac", "-encoding", "UTF-8", *map(str, WORK.glob("*.java"))], check=True)
result = subprocess.run(["java", "-cp", str(WORK), "Extract", *sorted(names),"ModelPlayerSlim"], check=True, text=True, capture_output=True)
data = json.loads(result.stdout)
(ROOT / "data/entity-models.json").write_text(json.dumps(data, separators=(",", ":")) + "\n")
print(f"Recorded {len(data)} original model constructors")
if result.stderr:
    print(result.stderr)
