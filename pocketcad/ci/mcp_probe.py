# Drive `solidcraft-cli mcp [--connect HOST:PORT]` over stdio: initialize, list tools, run one modeling command.
import json, subprocess, sys
cli, *extra = sys.argv[1:]
p = subprocess.Popen([cli, "mcp", *extra], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
def send(msg):
    p.stdin.write(json.dumps(msg) + "\n"); p.stdin.flush()
def call(i, method, params):
    send({"jsonrpc": "2.0", "id": i, "method": method, "params": params})
    while True:
        line = p.stdout.readline()
        if not line: raise SystemExit("server closed")
        m = json.loads(line)
        if m.get("id") == i: return m
init = call(1, "initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "probe", "version": "0"}})
print("server:", init["result"]["serverInfo"])
send({"jsonrpc": "2.0", "method": "notifications/initialized"})
tools = call(2, "tools/list", {})["result"]["tools"]
print("tools:", len(tools), [t["name"] for t in tools][:12])
steps = [
  ("sketch.create", {"plane": "XY", "name": "Base"}),
  ("sketch.line", {"points": [[0, 0], [40, 0], [40, 30], [0, 30]], "closed": True}),
  ("sketch.finish", {}),
  ("solid.extrude", {"distance": 12, "body_name": "McpBlock"}),
]
failed = 0
for i, (cmd, params) in enumerate(steps, start=3):
    r = call(i, "tools/call", {"name": "execute", "arguments": {"command": cmd, "params": params}})
    res = r.get("result", r.get("error"))
    text = json.dumps(res)[:300]
    bad = bool(r.get("error") or (res or {}).get("isError"))
    failed += bad
    print(cmd, "->", "ERROR" if bad else "ok", text)
p.stdin.close(); p.terminate()
sys.exit(1 if failed else 0)
